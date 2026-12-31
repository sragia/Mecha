//! rilua-side script dispatch helpers for Phase 3 migration.
//!
//! Mirrors `script_helpers.rs` but operates on `rilua::Lua` / `LuaState`
//! instead of `mlua::Lua`. Script handlers are stored in registry tables
//! using the same key format (`{widget_id}_{handler_name}`).

use rilua::vm::closure::{Closure, RustClosure};
use rilua::vm::gc::arena::GcRef;
use rilua::vm::state::LuaState;
use rilua::vm::string::LuaString;
use rilua::vm::table::Table;
use rilua::{LuaApiMut, LuaResult, Val, runtime_error};

use crate::lua_api::methods::{
    borrow_state_mut, call_function_state, call_passing_errors, table_get,
};

mod error_delivery;
mod event_dispatch;
mod on_update_cache;
#[cfg(feature = "client-wrath")]
mod script_globals;
mod script_taint;
mod source_metadata;
#[cfg(test)]
mod tests;

pub(crate) use error_delivery::{
    SCRIPT_RUNNER_NAME, ScriptError, call_script_state, new_script_runner,
    protected_call_with_handler, registered_error_handler, report_contained_error,
    run_script_state,
};
pub use error_delivery::{
    call_error_handler_raw_state, call_error_handler_state, protected_call_state,
    protected_lua_pcall_state,
};
#[cfg(any(feature = "retail-12-1-5", feature = "client-wowforever"))]
pub(crate) use event_dispatch::registered_frame_ids;
pub(crate) use event_dispatch::{
    dispatch_named_event_handlers, dispatch_script_state, event_matches_unit_filter,
    run_as_frame_owner,
};
pub use event_dispatch::{dispatch_on_update, fire_named_event_state, get_event_listeners};
pub use on_update_cache::{frames_with_on_post_update, reconcile_on_update_runtime_cache_if_dirty};
pub(crate) use script_taint::get_script_taint;
use script_taint::store_script_taint;
pub use source_metadata::get_script_source_binding;
use source_metadata::{remove_script_source_binding, set_script_source_binding};

/// Reuse only a constant factory's prepared prototype within this VM.
/// The rooted anchor is never executed or returned: each use gets a fresh
/// closure bound to the current global table and fresh nil top-level upvalues,
/// as with `load_bytes`.
pub(crate) fn load_constant_factory(
    state: &mut LuaState,
    source: &'static str,
    chunk_name: &str,
) -> rilua::LuaResult<rilua::Function> {
    use crate::lua_api::methods::{table_get_static, table_set_static};

    let sources = find_or_create_factory_sources(state, chunk_name);
    let anchor = match table_get_static(state, sources, source) {
        Val::Function(function) => function,
        _ => {
            let function = state.load_bytes(source.as_bytes(), chunk_name)?;
            table_set_static(state, sources, source, Val::Function(function.gc_ref()));
            function.gc_ref()
        }
    };
    instantiate_anchor(state, anchor)
}

/// The same for a chunk that is generated while the program runs. `chunk_name` holds the
/// hash of its text. A load uses each of its generated chunks about five times.
pub(crate) fn load_generated_prototype<E>(
    state: &mut LuaState,
    chunk_name: &str,
    load: impl FnOnce(&mut LuaState) -> Result<rilua::Function, E>,
) -> Result<rilua::LuaResult<rilua::Function>, E> {
    use crate::lua_api::methods::{registry_table_or_create, table_get, table_set};

    let cache = registry_table_or_create(state, "__wow_generated_prototypes");
    let anchor = match table_get(state, cache, chunk_name) {
        Val::Function(function) => function,
        _ => {
            let function = load(state)?;
            table_set(state, cache, chunk_name, Val::Function(function.gc_ref()));
            function.gc_ref()
        }
    };
    Ok(instantiate_anchor(state, anchor))
}

fn instantiate_anchor(
    state: &mut LuaState,
    anchor: rilua::vm::gc::arena::GcRef<rilua::vm::closure::Closure>,
) -> rilua::LuaResult<rilua::Function> {
    use rilua::vm::closure::{Closure, LuaClosure, Upvalue};

    let proto = match state.gc.closures.get(anchor) {
        Some(Closure::Lua(closure)) => closure.proto.clone(),
        _ => {
            return Err(rilua::runtime_error(
                "constant factory prototype anchor is invalid",
            ));
        }
    };
    let mut closure = LuaClosure::new(proto, state.global);
    for _ in 0..closure.proto.num_upvalues {
        let upvalue = state.gc.alloc_upvalue(Upvalue::new_closed(Val::Nil));
        closure.upvalues.push(upvalue);
    }
    let function = state.gc.alloc_closure(Closure::Lua(closure));
    Ok(rilua::Function::from_gc_ref(function))
}

fn find_or_create_factory_sources(state: &mut LuaState, chunk_name: &str) -> Val {
    use crate::lua_api::methods::{create_table, registry_table_or_create, table_get, table_set};

    let cache = registry_table_or_create(state, "__wow_constant_factory_prototypes");
    let sources = table_get(state, cache, chunk_name);
    if matches!(sources, Val::Table(_)) {
        return sources;
    }
    let sources = create_table(state);
    table_set(state, cache, chunk_name, sources);
    sources
}

// ── Registry helpers ────────────────────────────────────────────────

const SCRIPTS_PRECALL_KEY: &str = "__scripts_pre";
const SCRIPTS_KEY: &str = "__scripts";
const SCRIPTS_POSTCALL_KEY: &str = "__scripts_post";
pub(super) const ON_UPDATE_SCRIPTS_KEY: &str = "__on_update_scripts";
pub(super) const ON_POST_UPDATE_SCRIPTS_KEY: &str = "__on_post_update_scripts";
pub(crate) const ERROR_HANDLER_KEY: &str = "__error_handler";
const LUA_MULTRET: i32 = -1;
const SCRIPT_HANDLER_TABLE_HASH_SLOTS: usize = 16;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScriptBinding {
    Precall,
    Normal,
    Postcall,
}

impl ScriptBinding {
    pub fn from_index(index: i32) -> Option<Self> {
        match index {
            0 => Some(Self::Precall),
            1 => Some(Self::Normal),
            2 => Some(Self::Postcall),
            _ => None,
        }
    }

    fn registry_key(self) -> &'static str {
        match self {
            Self::Precall => SCRIPTS_PRECALL_KEY,
            Self::Normal => SCRIPTS_KEY,
            Self::Postcall => SCRIPTS_POSTCALL_KEY,
        }
    }
}

/// One script entry as dispatch sees it. Call it through [`run_script_entry`].
#[derive(Clone, Debug)]
pub struct ScriptDispatchHandler {
    pub binding: ScriptBinding,
    pub handler: Val,
    /// Source stored at installation. `None` for a secure installation and for
    /// a tagged Lua closure, which installs its own source when it is called.
    source: Option<String>,
    /// `OnEvent`: the event name follows the frame.
    #[cfg(feature = "client-wrath")]
    is_event: bool,
}

impl ScriptDispatchHandler {
    fn read(
        state: &mut LuaState,
        widget_id: u64,
        handler_key: GcRef<LuaString>,
        binding: ScriptBinding,
        handler: Val,
    ) -> Self {
        let source = script_taint::get_script_taint_ref(state, widget_id, handler_key, binding)
            .filter(|_| crate::lua_api::taint::tagged_lua_closure_taint(state, handler).is_none());
        Self {
            binding,
            handler,
            source,
            #[cfg(feature = "client-wrath")]
            is_event: handler_key == state.gc.intern_string_static(b"OnEvent"),
        }
    }
}

/// Run a script entry under its stored source instead of the caller's, then
/// restore the caller. VERIFIED (requests 78 and 80): the dispatcher installs
/// the stored source, NULL included, for every frame and script it serves.
/// Closure taint of the handler does not outlive it: INFERRED on Retail and
/// Mists, UNKNOWN on PTR and Forever (request 81).
/// `args` are the script values from the frame on; `call` gets them back.
pub(crate) fn run_script_entry<R>(
    state: &mut LuaState,
    entry: &ScriptDispatchHandler,
    args: &[Val],
    call: impl FnOnce(&mut LuaState, Val, &[Val]) -> R,
) -> R {
    use crate::lua_api::taint;
    let caller =
        taint::is_active_stack_tainted(state).then(|| taint::clear_active_stack_taint(state));
    let depth = state.ci;
    if entry.source.is_some() {
        state.call_stack[depth].taint.clone_from(&entry.source);
    }
    let result = call_as_running_script(state, entry, args, call);
    if entry.source.is_some() {
        state.call_stack[depth].taint = None;
    }
    if let Some(caller) = caller {
        taint::restore_active_stack_taint(state, caller);
    }
    result
}

/// Which source an untagged script runs under.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum ScriptSource {
    /// The source stored at the installation of the script.
    Stored,
    /// The source of a tainted caller, with the client order of
    /// `installer_wins_over_caller`; a secure caller gets the stored source.
    /// VERIFIED instructions (request 81) on Retail for `Button:Click`,
    /// `EditBox:SetText` and `Slider:SetValue`, on Mists for the first two.
    CallerOrStored,
}

/// The order after the closure's own taint, which the VM installs on its frame.
/// INFERRED (request 81): a function that addon B installed and addon A fires
/// runs under B on Retail (value tag before caller), under A on Mists. `Click` on
/// Forever: native UNKNOWN (request 82), the simulator uses the Retail rule.
fn installer_wins_over_caller(entry: &ScriptDispatchHandler) -> bool {
    entry.source.is_some() && crate::client_profile::ACTIVE.shares_retail_12_api()
}

/// Run a script entry under the source that `source` selects.
pub(crate) fn run_script_entry_from<R>(
    state: &mut LuaState,
    source: ScriptSource,
    entry: &ScriptDispatchHandler,
    args: &[Val],
    call: impl FnOnce(&mut LuaState, Val, &[Val]) -> R,
) -> R {
    if source == ScriptSource::CallerOrStored
        && !installer_wins_over_caller(entry)
        && crate::lua_api::taint::is_active_stack_tainted(state)
    {
        return call_as_running_script(state, entry, args, call);
    }
    run_script_entry(state, entry, args, call)
}

/// Count the handler as a running script: attribute permissions end when the
/// outermost one returns. A bare `LuaState` has no simulator state to count in.
fn call_as_running_script<R>(
    state: &mut LuaState,
    entry: &ScriptDispatchHandler,
    args: &[Val],
    call: impl FnOnce(&mut LuaState, Val, &[Val]) -> R,
) -> R {
    if let Ok(mut sim) = borrow_state_mut(state) {
        sim.attribute_permissions.enter_script();
    }
    #[cfg(feature = "client-wrath")]
    let result = script_globals::with_script_globals(state, entry.is_event, args, |state| {
        call(state, entry.handler, args)
    });
    #[cfg(not(feature = "client-wrath"))]
    let result = call(state, entry.handler, args);
    if let Ok(mut sim) = borrow_state_mut(state) {
        sim.attribute_permissions.leave_script();
    }
    result
}

/// Get a named table from rilua's registry, returning None if absent.
///
pub fn registry_table(state: &mut LuaState, key: &'static str) -> Option<GcRef<Table>> {
    let key_ref = registry_key_ref(state, key);
    let registry = state.gc.tables.get(state.registry)?;
    match registry.get_str(key_ref, &state.gc.string_arena) {
        Val::Table(t) => Some(t),
        _ => None,
    }
}

/// Get or create a named table in rilua's registry.
pub fn registry_table_or_create(state: &mut LuaState, key: &'static str) -> GcRef<Table> {
    if let Some(existing) = registry_table(state, key) {
        return existing;
    }
    let new_table = state.gc.alloc_table(Table::new());
    let key_ref = registry_key_ref(state, key);
    let registry = state.registry;
    if let Some(reg) = state.gc.tables.get_mut(registry) {
        let _ = reg.raw_set(
            Val::Str(key_ref),
            Val::Table(new_table),
            &state.gc.string_arena,
        );
    }
    state.gc.barrier_back(registry);
    new_table
}

fn registry_key_ref(state: &mut LuaState, key: &'static str) -> GcRef<LuaString> {
    state.gc.intern_string_static(key.as_bytes())
}

/// Set a string-keyed value in a table.
pub fn table_set_str(state: &mut LuaState, table: GcRef<Table>, key: &str, value: Val) {
    let key_ref = state.gc.intern_string(key.as_bytes());
    table_set_str_ref(state, table, key_ref, value);
}

fn table_set_str_ref(
    state: &mut LuaState,
    table: GcRef<Table>,
    key_ref: GcRef<LuaString>,
    value: Val,
) {
    if let Some(t) = state.gc.tables.get_mut(table) {
        let _ = t.raw_set(Val::Str(key_ref), value, &state.gc.string_arena);
    }
    state.gc.barrier_back(table);
}

/// Get a string-keyed value from a table.
pub fn table_get_str(state: &mut LuaState, table: GcRef<Table>, key: &str) -> Val {
    let key_ref = state.gc.intern_string(key.as_bytes());
    table_get_str_ref(state, table, key_ref)
}

fn table_get_str_ref(state: &LuaState, table: GcRef<Table>, key_ref: GcRef<LuaString>) -> Val {
    state
        .gc
        .tables
        .get(table)
        .map(|t| t.get_str(key_ref, &state.gc.string_arena))
        .unwrap_or(Val::Nil)
}

// ── Script storage ──────────────────────────────────────────────────

/// Get a script handler for a given frame + handler name.
pub fn get_script(state: &mut LuaState, widget_id: u64, handler_name: &str) -> Option<Val> {
    get_script_binding(state, widget_id, handler_name, ScriptBinding::Normal)
}

pub fn get_script_binding(
    state: &mut LuaState,
    widget_id: u64,
    handler_name: &str,
    binding: ScriptBinding,
) -> Option<Val> {
    let handler_key = script_handler_key_ref(state, handler_name);
    get_script_binding_ref(state, widget_id, handler_key, binding)
}

fn get_script_binding_ref(
    state: &mut LuaState,
    widget_id: u64,
    handler_key: GcRef<LuaString>,
    binding: ScriptBinding,
) -> Option<Val> {
    let scripts = registry_table(state, binding.registry_key())?;
    let handlers = script_frame_table(state, scripts, widget_id, false)?;
    match table_get_str_ref(state, handlers, handler_key) {
        Val::Nil => None,
        val => Some(val),
    }
}

/// Set a script handler for a given frame + handler name.
pub fn set_script(state: &mut LuaState, widget_id: u64, handler_name: &str, func: Val) {
    set_script_binding(state, widget_id, handler_name, ScriptBinding::Normal, func);
}

/// Install a script under the source that is current now.
pub fn set_script_binding(
    state: &mut LuaState,
    widget_id: u64,
    handler_name: &str,
    binding: ScriptBinding,
    func: Val,
) {
    let taint = crate::lua_api::taint::current_stack_taint(state);
    set_script_binding_with_taint(
        state,
        widget_id,
        handler_name,
        binding,
        func,
        taint.as_deref(),
    );
}

/// Replace the function of an entry whose source is already known.
pub(crate) fn set_script_binding_with_taint(
    state: &mut LuaState,
    widget_id: u64,
    handler_name: &str,
    binding: ScriptBinding,
    func: Val,
    taint: Option<&str>,
) {
    // Fast-installed script handlers are often freshly-allocated closures.
    // Root them on the Lua stack before any key interning/allocation below,
    // otherwise a GC step in that gap can invalidate the closure ref before
    // it ever reaches the __scripts registry table.
    let stack_slot = state.top;
    state.ensure_stack(stack_slot + 1);
    state.stack_set(stack_slot, func);
    state.top = stack_slot + 1;

    let scripts = registry_table_or_create(state, binding.registry_key());
    let handlers =
        script_frame_table(state, scripts, widget_id, true).expect("created handler table");
    let handler_key = script_handler_key_ref(state, handler_name);
    table_set_str_ref(state, handlers, handler_key, func);
    set_script_source_binding(state, widget_id, handler_name, binding, func);
    store_script_taint(state, widget_id, handler_name, binding, taint);
    sync_on_update_cache(state, widget_id, handler_name);

    state.top = stack_slot;
}

/// Remove a script handler.
pub fn remove_script(state: &mut LuaState, widget_id: u64, handler_name: &str) {
    remove_script_binding(state, widget_id, handler_name, ScriptBinding::Normal);
}

#[cfg(feature = "retail-12-1-0")]
pub fn remove_all_scripts(state: &mut LuaState, widget_id: u64) {
    for binding in [
        ScriptBinding::Precall,
        ScriptBinding::Normal,
        ScriptBinding::Postcall,
    ] {
        for key in [binding.registry_key(), binding.taint_registry_key()] {
            if let Some(entries) = registry_table(state, key)
                && let Some(table) = state.gc.tables.get_mut(entries)
            {
                let _ = table.raw_set(Val::Num(widget_id as f64), Val::Nil, &state.gc.string_arena);
                state.gc.barrier_back(entries);
            }
        }
    }
    sync_on_update_cache(state, widget_id, "OnUpdate");
    sync_on_update_cache(state, widget_id, "OnPostUpdate");
}

pub fn remove_script_binding(
    state: &mut LuaState,
    widget_id: u64,
    handler_name: &str,
    binding: ScriptBinding,
) {
    if let Some(scripts) = registry_table(state, binding.registry_key()) {
        if let Some(handlers) = script_frame_table(state, scripts, widget_id, false) {
            let handler_key = script_handler_key_ref(state, handler_name);
            table_set_str_ref(state, handlers, handler_key, Val::Nil);
        }
    }
    remove_script_source_binding(state, widget_id, handler_name, binding);
    store_script_taint(state, widget_id, handler_name, binding, None);
    sync_on_update_cache(state, widget_id, handler_name);
}

fn script_frame_table(
    state: &mut LuaState,
    scripts: GcRef<Table>,
    widget_id: u64,
    create: bool,
) -> Option<GcRef<Table>> {
    let key = widget_id as i64;
    if let Some(table) = state.gc.tables.get(scripts)
        && let Val::Table(existing) = table.get_int(key)
    {
        return Some(existing);
    }

    if !create {
        return None;
    }

    let handlers = state
        .gc
        .alloc_table(Table::with_sizes(0, SCRIPT_HANDLER_TABLE_HASH_SLOTS));
    if let Some(table) = state.gc.tables.get_mut(scripts) {
        let _ = table.raw_set(
            Val::Num(widget_id as f64),
            Val::Table(handlers),
            &state.gc.string_arena,
        );
    }
    state.gc.barrier_back(scripts);
    Some(handlers)
}

const DISPATCH_BINDINGS: [ScriptBinding; 3] = [
    ScriptBinding::Precall,
    ScriptBinding::Normal,
    ScriptBinding::Postcall,
];

/// Looks up one handler name for many frames in a dispatch pass, reusing the
/// interned handler key and the per-binding registry tables. A binding table
/// that does not exist yet is looked up again on the next call, so a hook
/// installed mid-pass still applies to later frames.
pub(super) struct ScriptHandlerLookup {
    handler_key: GcRef<LuaString>,
    layout_handler: bool,
    binding_tables: [Option<GcRef<Table>>; 3],
}

impl ScriptHandlerLookup {
    pub(super) fn new(state: &mut LuaState, handler_name: &str) -> Self {
        Self {
            handler_key: script_handler_key_ref(state, handler_name),
            layout_handler: is_layout_script_handler(handler_name),
            binding_tables: [None; 3],
        }
    }

    /// Handlers bound for `widget_id`, in precall, normal, postcall order.
    pub(super) fn handlers(
        &mut self,
        state: &mut LuaState,
        widget_id: u64,
    ) -> Vec<ScriptDispatchHandler> {
        let mut found = Vec::new();
        for (slot, binding) in DISPATCH_BINDINGS.into_iter().enumerate() {
            let Some(scripts) = self.binding_table(state, slot, binding) else {
                continue;
            };
            let Some(handlers) = script_frame_table(state, scripts, widget_id, false) else {
                continue;
            };
            match table_get_str_ref(state, handlers, self.handler_key) {
                Val::Nil => {}
                handler => found.push(ScriptDispatchHandler::read(
                    state,
                    widget_id,
                    self.handler_key,
                    binding,
                    handler,
                )),
            }
        }
        retain_trusted_dispatch_handlers(state, widget_id, self.layout_handler, &mut found);
        found
    }

    fn binding_table(
        &mut self,
        state: &mut LuaState,
        slot: usize,
        binding: ScriptBinding,
    ) -> Option<GcRef<Table>> {
        if self.binding_tables[slot].is_none() {
            self.binding_tables[slot] = registry_table(state, binding.registry_key());
        }
        self.binding_tables[slot]
    }
}

pub fn get_scripts_for_dispatch(
    state: &mut LuaState,
    widget_id: u64,
    handler_name: &str,
) -> Vec<ScriptDispatchHandler> {
    let handler_key = script_handler_key_ref(state, handler_name);
    let mut scripts = Vec::with_capacity(3);
    for binding in [
        ScriptBinding::Precall,
        ScriptBinding::Normal,
        ScriptBinding::Postcall,
    ] {
        if let Some(script) = get_script_binding_ref(state, widget_id, handler_key, binding) {
            scripts.push(ScriptDispatchHandler::read(
                state,
                widget_id,
                handler_key,
                binding,
                script,
            ));
        }
    }
    let layout_handler = is_layout_script_handler(handler_name);
    retain_trusted_dispatch_handlers(state, widget_id, layout_handler, &mut scripts);
    scripts
}

/// Put the scripts and arguments of one dispatch on the Lua stack and give the old top, which the
/// caller restores after the last script. A script can replace a later one and collect garbage;
/// the stack keeps the values that only Rust holds alive.
pub(crate) fn root_dispatch_values(
    state: &mut LuaState,
    handlers: &[ScriptDispatchHandler],
    args: &[Val],
) -> usize {
    let saved_top = state.top;
    let functions = handlers.iter().map(|entry| entry.handler);
    for value in functions.chain(args.iter().copied()) {
        state.push(value);
    }
    saved_top
}

/// Call `run` for each script of one dispatch, with [`root_dispatch_values`] around the loop.
/// The first error of `run` ends the loop.
pub(crate) fn for_each_dispatch_script(
    state: &mut LuaState,
    handlers: &[ScriptDispatchHandler],
    args: &[Val],
    mut run: impl FnMut(&mut LuaState, &ScriptDispatchHandler) -> rilua::LuaResult<()>,
) -> rilua::LuaResult<()> {
    let saved_top = root_dispatch_values(state, handlers, args);
    let result = handlers.iter().try_for_each(|handler| run(state, handler));
    state.top = saved_top;
    result
}

/// The normal-binding handler that engine dispatch would run, after forbidden-aspect
/// filtering. `get_script` stays unfiltered for script-binding queries.
pub fn get_dispatch_script(
    state: &mut LuaState,
    widget_id: u64,
    handler_name: &str,
) -> Option<ScriptDispatchHandler> {
    let entry = get_script_entry(state, widget_id, handler_name, ScriptBinding::Normal)?;
    let mut handlers = vec![entry];
    let layout_handler = is_layout_script_handler(handler_name);
    retain_trusted_dispatch_handlers(state, widget_id, layout_handler, &mut handlers);
    handlers.pop()
}

/// One entry without the forbidden-aspect filter.
pub(crate) fn get_script_entry(
    state: &mut LuaState,
    widget_id: u64,
    handler_name: &str,
    binding: ScriptBinding,
) -> Option<ScriptDispatchHandler> {
    let handler_key = script_handler_key_ref(state, handler_name);
    let handler = get_script_binding_ref(state, widget_id, handler_key, binding)?;
    Some(ScriptDispatchHandler::read(
        state,
        widget_id,
        handler_key,
        binding,
        handler,
    ))
}

pub(crate) fn is_layout_script_handler(handler_name: &str) -> bool {
    handler_name == "OnSizeChanged"
}

fn retain_trusted_dispatch_handlers(
    state: &mut LuaState,
    widget_id: u64,
    layout_handler: bool,
    handlers: &mut Vec<ScriptDispatchHandler>,
) {
    use crate::lua_api::frame::methods::forbidden_aspects;
    if handlers.is_empty() {
        return;
    }
    match forbidden_aspects::suppresses_untrusted_handler(state, widget_id, layout_handler) {
        Ok(false) => {}
        Ok(true) => handlers.retain(|handler| {
            !forbidden_aspects::is_addon_installed_handler(state, handler.handler)
        }),
        Err(error) => call_error_handler_state(state, &error.to_string()),
    }
}

fn sync_on_update_cache(state: &mut LuaState, widget_id: u64, handler_name: &str) {
    let cache_key = match handler_name {
        "OnUpdate" => ON_UPDATE_SCRIPTS_KEY,
        "OnPostUpdate" => ON_POST_UPDATE_SCRIPTS_KEY,
        _ => return,
    };
    let handler_key = script_handler_key_ref(state, handler_name);
    let failed = crate::lua_api::methods::frame_ref(state, widget_id)
        .ok()
        .is_some_and(|frame| {
            let key = format!("__wow_failed_{handler_name}");
            matches!(table_get(state, frame, &key), Val::Bool(true))
        });
    let value = if failed || any_script_binding_present_ref(state, widget_id, handler_key) {
        Val::Bool(true)
    } else {
        Val::Nil
    };
    let table_ref = registry_table_or_create(state, cache_key);
    if let Some(table) = state.gc.tables.get_mut(table_ref) {
        let _ = table.raw_set(Val::Num(widget_id as f64), value, &state.gc.string_arena);
    }
    state.gc.barrier_back(table_ref);
    on_update_cache::sync_on_update_runtime_cache(state, widget_id);
}

fn any_script_binding_present_ref(
    state: &mut LuaState,
    widget_id: u64,
    handler_key: GcRef<LuaString>,
) -> bool {
    [
        ScriptBinding::Precall,
        ScriptBinding::Normal,
        ScriptBinding::Postcall,
    ]
    .into_iter()
    .any(|binding| get_script_binding_ref(state, widget_id, handler_key, binding).is_some())
}

fn script_handler_key_ref(state: &mut LuaState, handler_name: &str) -> GcRef<LuaString> {
    match static_script_handler_name(handler_name) {
        Some(static_name) => state.gc.intern_string_static(static_name),
        None => state.gc.intern_string(handler_name.as_bytes()),
    }
}

fn static_script_handler_name(handler_name: &str) -> Option<&'static [u8]> {
    static_mouse_script_handler_name(handler_name)
        .or_else(|| static_input_script_handler_name(handler_name))
        .or_else(|| static_animation_script_handler_name(handler_name))
        .or_else(|| static_lifecycle_script_handler_name(handler_name))
}

fn static_mouse_script_handler_name(handler_name: &str) -> Option<&'static [u8]> {
    match handler_name {
        "OnClick" => Some(b"OnClick"),
        "OnDoubleClick" => Some(b"OnDoubleClick"),
        "PreClick" => Some(b"PreClick"),
        "PostClick" => Some(b"PostClick"),
        "OnEnter" => Some(b"OnEnter"),
        "OnLeave" => Some(b"OnLeave"),
        "OnMouseDown" => Some(b"OnMouseDown"),
        "OnMouseUp" => Some(b"OnMouseUp"),
        "OnMouseWheel" => Some(b"OnMouseWheel"),
        "OnDragStart" => Some(b"OnDragStart"),
        "OnDragStop" => Some(b"OnDragStop"),
        "OnReceiveDrag" => Some(b"OnReceiveDrag"),
        _ => None,
    }
}

fn static_input_script_handler_name(handler_name: &str) -> Option<&'static [u8]> {
    match handler_name {
        "OnEnterPressed" => Some(b"OnEnterPressed"),
        "OnEscapePressed" => Some(b"OnEscapePressed"),
        "OnTabPressed" => Some(b"OnTabPressed"),
        "OnSpacePressed" => Some(b"OnSpacePressed"),
        "OnArrowPressed" => Some(b"OnArrowPressed"),
        "OnTextChanged" => Some(b"OnTextChanged"),
        "OnTextSet" => Some(b"OnTextSet"),
        "OnChar" => Some(b"OnChar"),
        "OnEditFocusGained" => Some(b"OnEditFocusGained"),
        "OnEditFocusLost" => Some(b"OnEditFocusLost"),
        "OnInputLanguageChanged" => Some(b"OnInputLanguageChanged"),
        "OnKeyDown" => Some(b"OnKeyDown"),
        "OnKeyUp" => Some(b"OnKeyUp"),
        "OnGamePadButtonDown" => Some(b"OnGamePadButtonDown"),
        "OnGamePadButtonUp" => Some(b"OnGamePadButtonUp"),
        "OnGamePadStick" | "OnGamepadStick" => Some(b"OnGamePadStick"),
        "OnValueChanged" => Some(b"OnValueChanged"),
        "OnHyperlinkClick" => Some(b"OnHyperlinkClick"),
        "OnHyperlinkEnter" => Some(b"OnHyperlinkEnter"),
        "OnHyperlinkLeave" => Some(b"OnHyperlinkLeave"),
        _ => None,
    }
}

fn static_animation_script_handler_name(handler_name: &str) -> Option<&'static [u8]> {
    match handler_name {
        "OnPlay" => Some(b"OnPlay"),
        "OnFinished" => Some(b"OnFinished"),
        "OnStop" => Some(b"OnStop"),
        "OnLoop" => Some(b"OnLoop"),
        "OnPause" => Some(b"OnPause"),
        _ => None,
    }
}

fn static_lifecycle_script_handler_name(handler_name: &str) -> Option<&'static [u8]> {
    match handler_name {
        "OnLoad" => Some(b"OnLoad"),
        "OnEvent" => Some(b"OnEvent"),
        "OnUpdate" => Some(b"OnUpdate"),
        "OnPostUpdate" => Some(b"OnPostUpdate"),
        "OnShow" => Some(b"OnShow"),
        "OnHide" => Some(b"OnHide"),
        "OnEnable" => Some(b"OnEnable"),
        "OnDisable" => Some(b"OnDisable"),
        "OnSizeChanged" => Some(b"OnSizeChanged"),
        "OnAttributeChanged" => Some(b"OnAttributeChanged"),
        _ => None,
    }
}

// ── Error handler ───────────────────────────────────────────────────

/// Call the WoW error handler and log to stderr.
pub fn call_error_handler(lua: &mut rilua::Lua, error_msg: &str) {
    call_error_handler_state(lua.state_mut(), error_msg);
}

/// Report the client's nil-handler error for an XML script that failed to compile.
pub fn report_failed_handler_if_marked(state: &mut LuaState, frame_id: u64, event: &str) -> bool {
    let Ok(frame) = crate::lua_api::methods::frame_ref(state, frame_id) else {
        return false;
    };
    let key = format!("__wow_failed_{event}");
    if !matches!(table_get(state, frame, &key), Val::Bool(true)) {
        return false;
    }
    let name = crate::lua_api::methods::borrow_state(state)
        .ok()
        .and_then(|sim| {
            sim.widgets
                .get(frame_id)
                .and_then(|frame| frame.name.clone())
        })
        .unwrap_or_else(|| "?".to_string());
    ScriptError::of_host("attempt to call a nil value")
        .report_as(state, |text| format!("[{event}] {name}: {text}"));
    true
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum LuaErrorEmitPolicy {
    /// Do not record or mirror the error.
    Never,
    /// Mirror to stderr + GUI console only for the first normalized occurrence.
    FirstOccurrenceOnly,
    /// Mirror every occurrence to stderr + GUI console.
    Always,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct LuaErrorSinkResult {
    is_first: bool,
}

/// Canonical Lua error sink.
///
/// This is the single entry point that records a Lua error into simulator state
/// (raw message + addon attribution + normalized counts) and optionally mirrors
/// it to stderr/GUI console using a single normalized-occurrence policy.
fn sink_lua_error(
    state: &LuaState,
    error_msg: &str,
    emit_policy: LuaErrorEmitPolicy,
) -> LuaErrorSinkResult {
    use super::env::WowLuaAppData;

    let Some(app) = state.app_data::<WowLuaAppData>() else {
        return LuaErrorSinkResult { is_first: false };
    };
    let Ok(mut sim) = app.sim_state.try_borrow_mut() else {
        return LuaErrorSinkResult { is_first: false };
    };

    sim.lua_errors.push(error_msg.to_string());
    let addon_name = sim
        .executing_addon_index
        .or(sim.loading_addon_index)
        .and_then(|idx| sim.addons.get(idx as usize))
        .map(|addon| addon.folder_name.clone());
    sim.lua_error_records
        .push(crate::lua_api::state::LuaErrorRecord {
            message: error_msg.to_string(),
            addon_name,
        });

    let normalized = crate::lua_errors::extract_error_message(error_msg);
    let entry = sim.lua_error_counts.entry(normalized).or_insert(0);
    let is_first = *entry == 0;
    *entry += 1;

    let should_emit = match emit_policy {
        LuaErrorEmitPolicy::Never => false,
        LuaErrorEmitPolicy::FirstOccurrenceOnly => is_first,
        LuaErrorEmitPolicy::Always => true,
    };
    if should_emit {
        eprintln!("Lua error: {error_msg}");
        sim.console_output.push(format!("Lua error: {error_msg}"));
    }

    LuaErrorSinkResult { is_first }
}

/// Record an error that Lua code adds to the client's error queue. The error handler adds the
/// errors it handles, and those are recorded where they happen.
#[cfg(feature = "retail-12-2-0")]
pub(crate) fn report_script_error(state: &LuaState, message: &str) {
    /// A handler may add the error later. It also reports it through `addframetext`.
    const RECENT_ERRORS: usize = 3;
    let reported = crate::lua_api::methods::borrow_state(state).is_ok_and(|sim| {
        let recent = sim.lua_errors.iter().rev().take(RECENT_ERRORS);
        let mut known = recent.chain(&sim.handled_script_error);
        known.any(|error| error.contains(message))
    });
    if !reported {
        let _ = sink_lua_error(state, message, LuaErrorEmitPolicy::Always);
    }
}

/// Route `addframetext(...)` output through the canonical Lua error sink.
///
/// This mirrors every emitted message to stderr and GUI console while also
/// recording raw messages, normalized counts, and addon-attributed records.
pub fn report_addframetext_error(state: &LuaState, message: &str) {
    let text = error_delivery::with_failing_functions(state, message);
    let _ = sink_lua_error(state, &text, LuaErrorEmitPolicy::Always);
}

/// VERIFIED (F5; request 80, Q2): call a hook protected under its own Lua
/// closure tag, else the source of its hooker, else the source left by the
/// original script. Then restore the callers. Known gap: taint on the call
/// frame of the original is gone here (docs/specs/hook-taint.md).
pub(crate) fn call_script_hook_protected(
    state: &mut LuaState,
    hook: Val,
    hooker: Option<String>,
    args: &[Val],
) {
    let hook_taint = crate::lua_api::taint::tagged_lua_closure_taint(state, hook)
        .or(hooker)
        .or_else(|| crate::lua_api::taint::current_stack_taint(state));
    let saved_taints = crate::lua_api::taint::clear_active_stack_taint(state);
    if let Some(frame) = state.call_stack.get_mut(state.ci) {
        frame.taint = hook_taint;
    }
    let result = call_script_state(state, hook, args);
    crate::lua_api::taint::restore_active_stack_taint(state, saved_taints);
    if let Err(error) = result {
        error.report(state);
    }
}

pub(crate) fn new_rust_script_closure(
    state: &mut LuaState,
    func: rilua::RustFn,
    name: &str,
    upvalues: Vec<Val>,
) -> Val {
    let mut closure = RustClosure::new(func, name);
    closure.upvalues = upvalues;
    Val::Function(state.gc.alloc_closure(Closure::Rust(closure)))
}

pub(crate) fn rust_closure_upvalues(state: &LuaState) -> LuaResult<Vec<Val>> {
    let func = state.stack_get(state.call_stack[state.ci].func);
    if let Val::Function(func_ref) = func
        && let Some(Closure::Rust(closure)) = state.gc.closures.get(func_ref)
    {
        return Ok(closure.upvalues.clone());
    }
    Err(runtime_error("rust closure is missing its upvalues"))
}

pub(crate) fn current_rust_args(state: &LuaState) -> Vec<Val> {
    (state.base..state.top)
        .map(|slot| state.stack_get(slot))
        .collect()
}

const CHAINED_SCRIPT_HANDLER_NAME: &str = "ChainedScriptHandler";
/// The function between a secure delegate and its target. The client has nothing for it.
pub(crate) const SECURE_DELEGATE_TARGET_NAME: &str = "SecureDelegateTarget";

/// VERIFIED (C3b/F4): XML inherit chains call each part directly in one
/// untagged function; the first error propagates. Dispatch runs it under the
/// stored source of its entry, a direct call under the source of the caller.
/// The third upvalue records addon eligibility without stamping execution taint.
pub(crate) fn build_chained_script_handler(state: &mut LuaState, first: Val, second: Val) -> Val {
    let addon_installed = crate::lua_api::taint::current_stack_taint(state).is_some();
    new_rust_script_closure(
        state,
        call_chained_script_handler,
        CHAINED_SCRIPT_HANDLER_NAME,
        vec![first, second, Val::Bool(addon_installed)],
    )
}

pub(crate) fn chained_handler_is_addon_installed(state: &LuaState, value: Val) -> bool {
    let Val::Function(func_ref) = value else {
        return false;
    };
    let Some(Closure::Rust(closure)) = state.gc.closures.get(func_ref) else {
        return false;
    };
    closure.name == CHAINED_SCRIPT_HANDLER_NAME
        && matches!(closure.upvalues.get(2), Some(Val::Bool(true)))
}

fn call_chained_script_handler(state: &mut LuaState) -> LuaResult<u32> {
    let upvalues = rust_closure_upvalues(state)?;
    let args = current_rust_args(state);
    call_passing_errors(state, upvalues[0], &args)?;
    call_passing_errors(state, upvalues[1], &args)?;
    Ok(0)
}

/// Host frame identity, not Lua-editable taint, selects the watchdog owner.
pub(crate) fn call_frame_handler_state(
    state: &mut LuaState,
    frame_id: u64,
    func: Val,
    args: &[Val],
    event: Option<&str>,
) -> Result<Vec<Val>, ScriptError> {
    super::execution_budget::call_frame_handler(state, frame_id, func, args, event)
}

pub fn call_void_function_state(
    state: &mut LuaState,
    func: Val,
    args: &[Val],
) -> Result<(), String> {
    call_function_state(state, func, args)
        .map(|_| ())
        .map_err(|error| error.to_string())
}

pub(crate) fn registry_value(state: &mut LuaState, key: &'static str) -> Val {
    let key_ref = state.gc.intern_string_static(key.as_bytes());
    state
        .gc
        .tables
        .get(state.registry)
        .map(|table| table.get_str(key_ref, &state.gc.string_arena))
        .unwrap_or(Val::Nil)
}

pub(crate) fn set_registry_value(state: &mut LuaState, key: &'static str, value: Val) {
    let key_ref = state.gc.intern_string_static(key.as_bytes());
    let registry = state.registry;
    if let Some(table) = state.gc.tables.get_mut(registry) {
        let _ = table.raw_set(Val::Str(key_ref), value, &state.gc.string_arena);
    }
    state.gc.barrier_back(registry);
}

/// Collect a Lua error into SimState for later retrieval.
pub fn collect_lua_error(state: &LuaState, msg: &str) -> bool {
    sink_lua_error(state, msg, LuaErrorEmitPolicy::Never).is_first
}
