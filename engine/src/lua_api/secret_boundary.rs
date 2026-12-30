//! Documented secret-value rules at the API boundary (12.2).
//!
//! One check, driven by the API manifest, runs around every documented native
//! function and widget method. Before the call it rejects a secret argument that
//! the documentation does not allow for this caller, so a rejected call has no
//! effect. After the call it makes the results secret where the documentation says
//! so, with the documented capabilities. A call without secrets skips all of this;
//! the VM only tests whether an argument is a secret wrapper.
//!
//! See `docs/SECRETS.md` in the Mecha root for evidence, inferences and gaps.

mod arguments;
mod policy;
mod usage;

use crate::c_api::secrecy::{self, Subject};
use crate::lua_api::globals::lua_duration_object;
use crate::lua_api::globals::security::{secure_env_table, secure_replay_env_table};
use crate::lua_api::manifest_results;
use crate::lua_api::methods::{
    borrow_state, borrow_state_mut, frame_id_from_stack_unrestricted, registry_get, table_get,
};
use crate::widget::{Frame, WidgetType};
use policy::{
    ArgRule, Arguments, CapsPolicy, Contents, Entry, Policies, Policy, ReturnRule, Shape, policies,
};
use rilua::stdlib::arg_error;
use rilua::table_security::{
    ApiBoundary, BoundaryCall, can_access_secrets, host_secret_payload,
    host_secret_with_exact_caps, is_secret_value, secret_caps, secret_operation_error,
    secret_payload_kind, secret_value_caps,
};
use rilua::vm::closure::{BOUNDARY_ALWAYS_ENTER, BOUNDARY_SECRET_RESULTS, Closure};
use rilua::vm::gc::arena::GcRef;
use rilua::vm::state::LuaState;
use rilua::vm::table::Table;
use rilua::{LuaError, LuaResult, Val};
use std::sync::atomic::{AtomicBool, Ordering};

/// Print documented functions without a guarded native closure.
const TRACE_ENV: &str = "WOW_SIM_TRACE_SECRET_BOUNDARY";

/// Low bits of a closure's boundary tag: entry number plus one.
const ENTRY_MASK: u32 = BOUNDARY_SECRET_RESULTS - 1;
const MAX_TABLE_DEPTH: u32 = 6;
/// Lua library functions: tainted code gets an error where they convert a secret.
const LIBRARY: u32 = ENTRY_MASK;
/// `strjoin` and `strconcat` accept secrets from every caller; the result is secret.
const LIBRARY_JOIN: u32 = ENTRY_MASK - 1;
/// Functions on a table, and `select`: only the table, numbers and separators are
/// unwrapped, so that a stored value or a key stays secret.
const LIBRARY_TABLE: u32 = ENTRY_MASK - 2;

/// Whether execution stays tainted after an addon function returns to secure Lua.
/// The simulator binary sets this; a bare test environment keeps taint per call.
pub(super) static TAINT_OUTLIVES_CALLS: AtomicBool = AtomicBool::new(false);

mod aspect {
    pub const TEXT: u32 = 8;
    pub const SHOWN: u32 = 32;
    pub const TEX_COORDS: u32 = 8_192;
    pub const BAR_VALUE: u32 = 16_384;
    pub const COOLDOWN: u32 = 32_768;
    pub const BUTTON_STATE: u32 = 2_097_152;
    pub const SCROLL_OFFSET: u32 = 4_194_304;
}

// ── Installation ────────────────────────────────────────────────────────────

/// Guard every documented closure. Runs after all native registrations.
pub(crate) fn install(state: &mut LuaState) -> LuaResult<()> {
    let policies = policies();
    if policies.entries.is_empty() {
        return Ok(());
    }
    state.api_boundary = Some(ApiBoundary { enter, exit, fail });
    state.strict_taint = true;
    state.host_source = Some(crate::lua_api::callstack::stands_in_for_native);
    state.client_errors = true;
    state.taint_outlives_calls = TAINT_OUTLIVES_CALLS.load(Ordering::Relaxed);
    let environments = [
        Val::Table(state.global),
        Val::Table(secure_env_table(state)?),
        Val::Table(secure_replay_env_table(state)?),
    ];
    let mut unguarded = guard_functions(state, &environments);
    if let frame_metatable @ Val::Table(_) = registry_get(state, "__rilua_frame_mt") {
        guard_index(state, frame_metatable);
    }
    crate::lua_api::globals::font_strings_collection::fonts::guard_font_methods(state);
    report_unguarded(&mut unguarded, policies);
    Ok(())
}

/// Guard the global functions before `api_surface_wrapper` hides natives that the client
/// does not declare, such as `strsub`, behind Lua functions.
pub(crate) fn guard_before_wrapping(state: &mut LuaState) {
    guard_functions(state, &[Val::Table(state.global)]);
}

/// Returns the documented functions without a native closure.
fn guard_functions(state: &mut LuaState, environments: &[Val]) -> Vec<&'static str> {
    let policies = policies();
    let mut unguarded = Vec::new();
    for (name, entry) in policies.functions() {
        let mut guarded = false;
        for environment in environments {
            let function = documented_function(state, *environment, name);
            guarded |= guard(state, function, policies, entry);
        }
        if !guarded {
            unguarded.push(name);
        }
    }
    guard_library(state);
    unguarded
}

/// Undocumented library functions follow the general rule of `Secret Values` on
/// warcraft.wiki.gg: a function must be marked as accepting secrets. For untainted
/// code a secret is effectively a regular value, and the result stays secret.
fn guard_library(state: &mut LuaState) {
    const JOINS: &[&str] = &["concat", "join", "strconcat", "strjoin"];
    // These read secrets themselves.
    const FORMATS: &[&str] = &["format"];
    // Global names of `string` and `math` functions with closures of their own.
    const GLOBALS: &[&str] = &[
        "abs",
        "ceil",
        "floor",
        "gmatch",
        "gsub",
        "max",
        "min",
        "mod",
        "strbyte",
        "strchar",
        "strconcat",
        "strfind",
        "strjoin",
        "strlen",
        "strlower",
        "strmatch",
        "strrep",
        "strrev",
        "strsplit",
        "strsplittable",
        "strsub",
        "strtrim",
        "strupper",
        "strlenutf8",
        "tonumber",
        "tostringall",
    ];
    let global = Val::Table(state.global);
    let mut functions: Vec<(String, Val)> = GLOBALS
        .iter()
        .map(|name| ((*name).to_owned(), table_get(state, global, name)))
        .collect();
    for library in ["string", "math", "bit"] {
        if let Val::Table(table) = table_get(state, global, library) {
            let entries = state.gc.tables.get(table).map(Table::hash_entries);
            functions.extend(
                entries
                    .unwrap_or_default()
                    .into_iter()
                    .filter_map(|(key, function)| Some((string_value(state, key)?, function))),
            );
        }
    }
    for name in [
        "ipairs", "next", "pairs", "rawget", "rawset", "select", "unpack",
    ] {
        let function = table_get(state, global, name);
        stamp(state, function, LIBRARY_TABLE);
    }
    if let Val::Table(table) = table_get(state, global, "table") {
        let entries = state.gc.tables.get(table).map(Table::hash_entries);
        for (_, function) in entries.unwrap_or_default() {
            stamp(state, function, LIBRARY_TABLE);
        }
    }
    for (name, function) in functions {
        if !FORMATS.contains(&name.as_str()) {
            let join = JOINS.contains(&name.as_str());
            stamp(state, function, if join { LIBRARY_JOIN } else { LIBRARY });
        }
    }
}

fn documented_function(state: &mut LuaState, environment: Val, name: &str) -> Val {
    name.split('.')
        .fold(environment, |parent, key| match parent {
            Val::Table(_) => table_get(state, parent, key),
            _ => Val::Nil,
        })
}

fn report_unguarded(unguarded: &mut [&str], policies: &Policies) {
    if std::env::var_os(TRACE_ENV).is_none() {
        return;
    }
    unguarded.sort_unstable();
    eprintln!(
        "[secret-boundary] {} documented function(s), {} without a native closure: {}",
        policies.functions().count(),
        unguarded.len(),
        unguarded.join(", ")
    );
}

/// Guard the methods of a metatable's `__index` table, by method name.
pub(crate) fn guard_index(state: &mut LuaState, metatable: Val) {
    if let index @ Val::Table(_) = table_get(state, metatable, "__index") {
        guard_methods(state, index, None);
    }
}

/// Guard the closures of a method table. `type_name` is the engine's name of a
/// script object type whose methods belong to that type only.
pub(crate) fn guard_methods(state: &mut LuaState, methods: Val, type_name: Option<&str>) {
    let Val::Table(reference) = methods else {
        return;
    };
    let entries = state
        .gc
        .tables
        .get(reference)
        .map(Table::hash_entries)
        .unwrap_or_default();
    for (key, function) in entries {
        if let Some(name) = string_value(state, key) {
            guard_method(state, function, type_name, &name);
        }
    }
}

/// Guard one method of a script object type such as `LuaDurationObject`.
pub(crate) fn guard_method(
    state: &mut LuaState,
    function: Val,
    type_name: Option<&str>,
    name: &str,
) {
    let policies = policies();
    let entry = match type_name {
        Some(type_name) => object_entry(policies, type_name, name),
        None => policies.method_entry(name),
    };
    if let Some(entry) = entry {
        guard(state, function, policies, entry);
    }
}

/// The documentation names the object of type `T` `TAPI` or `TObjectAPI`, and
/// documents inherited methods on a base object.
fn object_entry(policies: &Policies, type_name: &str, method: &str) -> Option<usize> {
    [
        format!("{type_name}API"),
        format!("{type_name}ObjectAPI"),
        "LuaCurveObjectBaseAPI".to_owned(),
        "NumericFormatterAPI".to_owned(),
    ]
    .iter()
    .find_map(|object| policies.object_entry(object, method))
}

fn guard(state: &mut LuaState, function: Val, policies: &Policies, entry: usize) -> bool {
    stamp(state, function, tag(policies, entry))
}

/// The first tag of a closure wins. Returns whether the function is native.
fn stamp(state: &mut LuaState, function: Val, tag: u32) -> bool {
    let Val::Function(reference) = function else {
        return false;
    };
    let Some(Closure::Rust(closure)) = state.gc.closures.get_mut(reference) else {
        return false;
    };
    if closure.boundary == 0 {
        closure.boundary = tag;
    }
    true
}

fn tag(policies: &Policies, entry: usize) -> u32 {
    let mut tag = u32::try_from(entry + 1).unwrap_or(ENTRY_MASK);
    if policies.entry_policies(entry).any(Policy::always_enter) {
        tag |= BOUNDARY_ALWAYS_ENTER;
    }
    if policies.entry_policies(entry).any(Policy::labels_results) {
        tag |= BOUNDARY_SECRET_RESULTS;
    }
    tag
}

// ── Policy of a call ────────────────────────────────────────────────────────

fn resolve(state: &LuaState, boundary: u32) -> Option<(usize, &'static Policy)> {
    let policies = policies();
    let entry = policies
        .entries
        .get((boundary & ENTRY_MASK).checked_sub(1)? as usize)?;
    let id = match entry {
        Entry::One(policy) => *policy,
        Entry::ByObject(objects) => match objects.as_slice() {
            [(_, policy)] => *policy,
            [(_, first), ..] if !has_receiver(state) => *first,
            _ => receiver_policy(state, objects)?,
        },
    };
    Some((id, policies.policies.get(id)?))
}

/// Whether the first argument can be an object with methods.
fn has_receiver(state: &LuaState) -> bool {
    let first = state.stack[state.base..state.top].first();
    matches!(first, Some(Val::Table(_) | Val::Userdata(_)))
}

/// The policy of the receiver's most derived type. A receiver without a widget is a
/// Font. A method that the documentation does not list for this type has no policy.
fn receiver_policy(state: &LuaState, objects: &[(&'static str, usize)]) -> Option<usize> {
    let find = |object: &str| {
        objects
            .iter()
            .find(|(known, _)| *known == object)
            .map(|(_, policy)| *policy)
    };
    let Ok(id) = frame_id_from_stack_unrestricted(state, 1) else {
        return find("SimpleFontAPI").or_else(|| find("SimpleFrameScriptObjectAPI"));
    };
    let sim = borrow_state(state).ok()?;
    let frame = sim.widgets.get(id)?;
    let (own, inherited) = script_objects(frame);
    own.iter().chain(inherited).find_map(|object| find(object))
}

type Objects = &'static [&'static str];

const FRAME: Objects = &[
    "SimpleFrameAPI",
    "SimpleScriptRegionResizingAPI",
    "SimpleScriptRegionAPI",
    "SimpleAnimatableObjectAPI",
    "SimpleObjectAPI",
    "SimpleFrameScriptObjectAPI",
];
const REGION: Objects = &[
    "SimpleRegionAPI",
    "SimpleScriptRegionResizingAPI",
    "SimpleScriptRegionAPI",
    "SimpleAnimatableObjectAPI",
    "SimpleObjectAPI",
    "SimpleFrameScriptObjectAPI",
];
const ANIMATION: Objects = &[
    "SimpleAnimAPI",
    "SimpleObjectAPI",
    "SimpleFrameScriptObjectAPI",
];
const OBJECT: Objects = &["SimpleObjectAPI", "SimpleFrameScriptObjectAPI"];

/// Documented script objects of a widget, most derived first.
fn script_objects(frame: &Frame) -> (Objects, Objects) {
    if let Some(objects) = frame.object_type_name.as_deref().and_then(named_objects) {
        return objects;
    }
    match frame.widget_type {
        WidgetType::Frame | WidgetType::WorldFrame => (&[], FRAME),
        WidgetType::Button => (&["SimpleButtonAPI"], FRAME),
        WidgetType::CheckButton => (&["SimpleCheckboxAPI", "SimpleButtonAPI"], FRAME),
        WidgetType::FontString => (&["SimpleFontStringAPI"], REGION),
        WidgetType::Texture => (&["SimpleTextureAPI", "SimpleTextureBaseAPI"], REGION),
        WidgetType::Line => (
            &["SimpleLineAPI", "SimpleTextureAPI", "SimpleTextureBaseAPI"],
            REGION,
        ),
        WidgetType::EditBox => (&["SimpleEditBoxAPI"], FRAME),
        WidgetType::ScrollFrame => (&["SimpleScrollFrameAPI"], FRAME),
        WidgetType::Slider => (&["SimpleSliderAPI"], FRAME),
        WidgetType::StatusBar => (&["SimpleStatusBarAPI"], FRAME),
        WidgetType::Cooldown => (&["FrameAPICooldown"], FRAME),
        WidgetType::Model => (&["SimpleModelAPI"], FRAME),
        WidgetType::PlayerModel => (
            &[
                "FrameAPICinematicModel",
                "FrameAPIDressUpModel",
                "FrameAPITabardModel",
                "FrameAPITabardModelBase",
                "FrameAPICharacterModelBase",
                "SimpleModelAPI",
            ],
            FRAME,
        ),
        WidgetType::ModelScene => (&["FrameAPIModelSceneFrame"], FRAME),
        WidgetType::ColorSelect => (&["SimpleColorSelectAPI"], FRAME),
        WidgetType::MessageFrame => (&["SimpleMessageFrameAPI"], FRAME),
        WidgetType::SimpleHTML => (&["SimpleHTMLAPI"], FRAME),
        WidgetType::GameTooltip => (&["FrameAPITooltip"], FRAME),
        WidgetType::Minimap => (&["MinimapFrameAPI"], FRAME),
    }
}

/// Types that share a `WidgetType` with another type.
fn named_objects(name: &str) -> Option<(Objects, Objects)> {
    Some(match name {
        "MaskTexture" => (&["SimpleTextureBaseAPI"], REGION),
        "ModelSceneActor" => (
            &[
                "FrameAPIModelSceneFrameActor",
                "FrameAPIModelSceneFrameActorBase",
            ],
            OBJECT,
        ),
        "Browser" => (&["SimpleBrowserAPI"], FRAME),
        "Checkout" => (&["FrameAPISimpleCheckout"], FRAME),
        "NamePlate" => (&["FrameAPINamePlate"], FRAME),
        "AnimationGroup" => (&["SimpleAnimGroupAPI"], OBJECT),
        "ControlPoint" => (&["SimpleControlPointAPI"], OBJECT),
        "Animation" => (&[], ANIMATION),
        "Alpha" => (&["SimpleAnimAlphaAPI"], ANIMATION),
        "FlipBook" => (&["SimpleAnimFlipBookAPI"], ANIMATION),
        "Path" => (&["SimpleAnimPathAPI"], ANIMATION),
        "RadialProgress" => (&["SimpleAnimRadialProgressAPI"], ANIMATION),
        "Rotation" => (&["SimpleAnimRotationAPI"], ANIMATION),
        "Scale" | "LineScale" => (&["SimpleAnimScaleAPI"], ANIMATION),
        "TextureCoordTranslation" => (&["SimpleAnimTextureCoordTranslationAPI"], ANIMATION),
        "Translation" | "LineTranslation" => (&["SimpleAnimTranslationAPI"], ANIMATION),
        "VertexColor" => (&["SimpleAnimVertexColorAPI"], ANIMATION),
        _ => return None,
    })
}

// ── Before the call ─────────────────────────────────────────────────────────

/// What `enter` tells `exit`, packed into `BoundaryCall::data`.
#[derive(Clone, Copy, Debug)]
struct Context {
    policy: usize,
    /// An argument was secret.
    secret_args: bool,
    /// Every secret argument had the capabilities that its parameter requires.
    qualified: bool,
    /// Capabilities that every secret argument has.
    shared_caps: u32,
    /// The value itself is secret for this caller.
    secret_source: bool,
    /// The caller may not read secrets.
    tainted: bool,
}

impl Context {
    fn new(policy: usize, tainted: bool) -> Self {
        Self {
            policy,
            secret_args: false,
            qualified: true,
            shared_caps: u32::MAX >> 8,
            secret_source: false,
            tainted,
        }
    }

    fn pack(self) -> u64 {
        u64::from(self.secret_args)
            | u64::from(self.qualified) << 1
            | u64::from(self.secret_source) << 2
            | u64::from(self.tainted) << 3
            | u64::from(self.shared_caps) << 8
            | (self.policy as u64 + 1) << 32
    }

    fn unpack(data: u64) -> Option<Self> {
        Some(Self {
            policy: (data >> 32).checked_sub(1)? as usize,
            secret_args: data & 1 != 0,
            qualified: data & 2 != 0,
            secret_source: data & 4 != 0,
            tainted: data & 8 != 0,
            shared_caps: (data >> 8) as u32 & (u32::MAX >> 8),
        })
    }
}

fn enter(state: &mut LuaState, boundary: u32) -> LuaResult<BoundaryCall> {
    let tainted = !can_access_secrets(state);
    if matches!(boundary, LIBRARY | LIBRARY_JOIN) {
        return enter_library(state, tainted && boundary == LIBRARY);
    }
    if boundary == LIBRARY_TABLE {
        enter_table_library(state, tainted)?;
        return Ok(BoundaryCall::default());
    }
    let Some((id, policy)) = resolve(state, boundary) else {
        return Ok(BoundaryCall::default());
    };
    if policy.is_method() && !has_receiver(state) {
        return Err(usage_error(state, 1));
    }
    // Measured in 12.2. Forever's answers to wrong types are unknown.
    if cfg!(feature = "retail-12-2-0") {
        check_types(state, policy)?;
    }
    if !tainted && skips_secure_call(state, boundary) {
        find_named_spell(state, policy)?;
        return Ok(BoundaryCall {
            inspect_results: policy.completes,
            ..BoundaryCall::default()
        });
    }
    let mut call = Context::new(id, tainted);
    check_arguments(state, policy, &mut call)?;
    call.secret_source = tainted && policy.has_secret_source() && is_secret_source(state, policy)?;
    if call.secret_args && policy.is_method() {
        // Before the call, so that a script handler it runs sees a secret receiver.
        record_aspects(state, policy.add_aspects)?;
    }
    if call.secret_args && !policy.keep_wrappers {
        replace_arguments(state, policy);
    }
    find_named_spell(state, policy)?;
    Ok(BoundaryCall {
        grant: call.secret_source || (call.secret_args && policy.keep_wrappers),
        inspect_results: policy.completes || labels_results(policy, call),
        data: call.pack(),
    })
}

/// A `SpellIdentifier` is an ID, a name or a link. The functions get the ID, and 0, which no
/// spell has, for a name that the client does not find.
fn find_named_spell(state: &mut LuaState, policy: &Policy) -> LuaResult<()> {
    #[cfg(feature = "secret-rules")]
    if let Some(index) = policy.spell_arg {
        let slot = state.base + usize::from(policy.is_method()) + index;
        if slot < state.top
            && let name @ Val::Str(_) = state.stack_get(slot)
        {
            let id = crate::c_api::c_spell::spell_of_text(state, name)?.unwrap_or(0);
            state.stack_set(slot, Val::Num(f64::from(id)));
        }
    }
    let _ = (state, policy);
    Ok(())
}

/// Whether plain results of this call can become secret.
fn labels_results(policy: &Policy, call: Context) -> bool {
    call.secret_args
        || call.secret_source
        || policy.inspect_tables
        || (call.tainted && policy.any_always_secret)
}

/// Reject the first argument whose type the documentation does not allow, with the text of
/// the client: `bad argument #1 to '?' (Usage: local info = C_Map.GetMapInfo(uiMapID))`.
/// The function gets the others as the client reads them, so "5" as 5.
fn check_types(state: &mut LuaState, policy: &Policy) -> LuaResult<()> {
    if policy.types.is_empty() {
        return Ok(());
    }
    let first = state.base + usize::from(policy.is_method());
    for (index, rule) in policy.types.iter().enumerate() {
        let slot = first + index;
        let value = if slot < state.top {
            state.stack_get(slot)
        } else {
            Val::Nil
        };
        match rule.read(state, value, policy.object) {
            Ok(read) if read == value => {}
            Ok(read) => state.stack_set(slot, read),
            Err(reason) => return refuse(state, policy, slot, &reason),
        }
    }
    Ok(())
}

/// The client's error for the argument at `slot`, with the usage of the function.
fn refuse(state: &LuaState, policy: &Policy, slot: usize, reason: &str) -> LuaResult<()> {
    if policy.name == "SetTexCoord" {
        return Err(rilua::error_without_position(TEX_COORD_USAGE));
    }
    let reason = format!("{reason}Usage: {}", policy.usage());
    let error = arg_error(state, slot - state.base + 1, &reason);
    if std::env::var_os("WOW_SIM_TRACE_ARGUMENTS").is_none() {
        return Err(error);
    }
    let value = state.stack[state.base..state.top].get(slot - state.base);
    let kind = value.map_or("no value", |value| value.type_name());
    eprintln!("[argument] {} got {kind} | {error}", policy.object);
    Ok(())
}

/// The policy of the running function.
fn running_policy(state: &LuaState) -> Option<&'static Policy> {
    let Val::Function(function) = state.stack_get(state.call_stack[state.ci].func) else {
        return None;
    };
    let Some(Closure::Rust(closure)) = state.gc.closures.get(function) else {
        return None;
    };
    resolve(state, closure.boundary).map(|(_, policy)| policy)
}

/// The client's error for a wrong argument of the running function, whose own code found it.
/// Arguments count from 1, with the object of a method.
pub(crate) fn usage_error(state: &LuaState, argument: usize) -> LuaError {
    let usage = running_policy(state).map(Policy::usage);
    arg_error(
        state,
        argument,
        &format!("Usage: {}", usage.unwrap_or_default()),
    )
}

/// The range errors of the engine's readers have no usage, those of the client do:
/// `(outside of expected range 0 to 3 - Usage: …)`.
fn fail(state: &LuaState, boundary: u32, error: LuaError) -> LuaError {
    let LuaError::Runtime(mut error) = error else {
        return error;
    };
    if error.message.contains("(outside of expected range ")
        && !error.message.contains("Usage: ")
        && let Some((_, policy)) = resolve(state, boundary)
        && let Some(end) = error.message.rfind(')')
    {
        let usage = format!(" - Usage: {}", policy.usage());
        error.message.insert_str(end, &usage);
    }
    LuaError::Runtime(error)
}

const NUMERIC: &str = "perform numeric conversion on";
const TEXT: &str = "perform string conversion on";
/// A secret in the place of a table is a wrong argument. MEASURED on 12.2.0.71601 for `next`,
/// `pairs`, `rawget` and `unpack`; INFERRED for the other table functions.
const TABLE: &str = "table";

/// A client raises when the function reads the secret (12.2.0.71601: `math.floor`,
/// `math.max`, `bit.band`, `string.len`, `string.sub`, `strsplit`). INFERRED: so does
/// every other function here, with the conversion that Lua's own source makes.
fn enter_library(state: &mut LuaState, rejects: bool) -> LuaResult<BoundaryCall> {
    let name = if rejects {
        called_name(state)
    } else {
        String::new()
    };
    if rejects && name == "tonumber" && reads_as_nil(state) {
        return Ok(BoundaryCall::default());
    }
    // A secret number stays one (measured in 12.2.0.71601).
    let rejects = rejects && !(name == "tonumber" && state.top == state.base + 1);
    for slot in state.base..state.top {
        let value = state.stack_get(slot);
        if !is_secret_value(state, value) {
            continue;
        }
        if rejects {
            let conversion = library_conversion(&name, slot - state.base);
            // Measured, probe5: `math.floor` of a secret "12" takes it for no number.
            // INFERRED: so does every number argument of these libraries.
            if conversion == NUMERIC
                && name != "tonumber"
                && matches!(host_secret_payload(state, value), Val::Str(_))
            {
                let message = "number expected, got secret";
                return Err(arg_error(state, slot - state.base + 1, message));
            }
            return Err(secret_operation_error(state, conversion, value));
        }
        let plain = host_secret_payload(state, value);
        state.stack_set(slot, plain);
    }
    Ok(BoundaryCall {
        inspect_results: true,
        ..BoundaryCall::default()
    })
}

/// `tonumber(secret)` is a plain nil for text, also for "12" (measured, probe5). The
/// argument becomes plain, because the function then returns nothing about it.
fn reads_as_nil(state: &mut LuaState) -> bool {
    if state.top != state.base + 1 {
        return false;
    }
    let number = matches!(
        host_secret_payload(state, state.stack_get(state.base)),
        Val::Num(_)
    );
    if !number {
        state.stack_set(state.base, Val::Nil);
    }
    !number
}

/// How a function of `string`, `math` or `bit` reads the argument at `index`.
fn library_conversion(name: &str, index: usize) -> &'static str {
    let texts = match name.strip_prefix("str").unwrap_or(name) {
        "len" | "lenutf8" | "lower" | "upper" | "rev" | "reverse" | "trim" => usize::MAX,
        "find" | "match" | "gmatch" | "gsub" | "split" | "splittable" => 2,
        "sub" | "byte" | "rep" | "dump" => 1,
        _ => 0,
    };
    if index < texts { TEXT } else { NUMERIC }
}

fn enter_table_library(state: &mut LuaState, rejects: bool) -> LuaResult<()> {
    let name = called_name(state);
    let count = state.top - state.base;
    for index in 0..count {
        let value = state.stack_get(state.base + index);
        if !is_secret_value(state, value) {
            continue;
        }
        let Some(operation) = table_operation(&name, index, count) else {
            continue;
        };
        if rejects && operation == TABLE {
            return Err(arg_error(state, index + 1, "table expected, got secret"));
        }
        if rejects {
            return Err(secret_operation_error(state, operation, value));
        }
        let plain = host_secret_payload(state, value);
        state.stack_set(state.base + index, plain);
    }
    Ok(())
}

/// What a table function does with the argument at `index`, or `None` if it only stores
/// it. A client confirms `select`.
fn table_operation(name: &str, index: usize, count: usize) -> Option<&'static str> {
    match (name, index) {
        ("select", 0) => Some(NUMERIC),
        ("select", _) => None,
        (_, 0) => Some(TABLE),
        ("concat", 1) => Some(TEXT),
        ("concat" | "unpack" | "remove" | "setn", _) => Some(NUMERIC),
        ("insert", 1) if count > 2 => Some(NUMERIC),
        _ => None,
    }
}

fn called_name(state: &LuaState) -> String {
    let function = state.stack_get(state.call_stack[state.ci].func);
    let Val::Function(reference) = function else {
        return "?".to_owned();
    };
    match state.gc.closures.get(reference) {
        Some(Closure::Rust(closure)) => {
            let name = closure.name.as_str();
            name.rsplit('.').next().unwrap_or(name).to_owned()
        }
        _ => "?".to_owned(),
    }
}

/// Code that can read secrets calls hot getters without a secret argument.
fn skips_secure_call(state: &LuaState, boundary: u32) -> bool {
    let policies = policies();
    let Some(entry) = (boundary & ENTRY_MASK).checked_sub(1) else {
        return true;
    };
    policies
        .entry_policies(entry as usize)
        .all(|policy| !policy.table_args && !policy.inspect_tables)
        && !state.stack[state.base..state.top]
            .iter()
            .any(|value| is_secret_value(state, *value))
}

/// Reject the first secret argument that this caller may not pass.
fn check_arguments(state: &mut LuaState, policy: &Policy, call: &mut Context) -> LuaResult<()> {
    let first = state.base + usize::from(policy.is_method());
    for slot in first..state.top {
        let value = state.stack_get(slot);
        let checked = match policy.arg(slot - first) {
            Some(rule) => check_argument(state, policy, rule, rule.caps, value, call, 0),
            None => check_extra_argument(state, policy, value, call),
        };
        if let Err(reason) = checked {
            if policy.name == "SetTexture" && reason == MISSING_CAPS {
                return Err(rilua::error_without_position(MISSING_ASSET));
            }
            let mut usage = format!("Usage: {}", policy.usage());
            if !reason.is_empty() {
                usage = format!("{usage}. {reason}");
            }
            let reason = usage;
            return Err(arg_error(state, slot - state.base + 1, &reason));
        }
    }
    Ok(())
}

/// A secret after the documented parameters is ignored like any other value there (measured in
/// 12.2.0.71601 with `SetScale`). INFERRED: without any documented parameter, the documentation is
/// incomplete and the rule of the function covers the secret.
fn check_extra_argument(
    state: &LuaState,
    policy: &Policy,
    value: Val,
    call: &Context,
) -> Result<bool, String> {
    // `issecretvalue(UnitName(unit))` passes every result of the inner call.
    if policy.arg(0).is_some() {
        return Ok(false);
    }
    let rejected = match policy.arguments {
        Arguments::NotAllowed => true,
        Arguments::Untainted => call.tainted,
        Arguments::Tainted | Arguments::Undocumented => false,
    };
    if rejected && is_secret_value(state, value) {
        return Err(label_rejection(policy.arguments).to_owned());
    }
    Ok(false)
}

/// Whether the value is a secret or contains one that the function reads. The error
/// is the reason why this caller may not pass it.
fn check_argument(
    state: &mut LuaState,
    policy: &Policy,
    rule: &ArgRule,
    required: u32,
    value: Val,
    call: &mut Context,
    depth: u32,
) -> Result<bool, String> {
    if rule.reference {
        return Ok(false);
    }
    let secret = check_value(state, policy, rule, required, value, call)?;
    let Some(table) = contents_table(state, value, rule, depth) else {
        return Ok(secret);
    };
    let mut found = secret;
    match &rule.contents {
        Contents::None => {}
        Contents::Never => {
            if contains_secret(state, table, depth) {
                return Err(NEVER.to_owned());
            }
        }
        Contents::Fields(names) => {
            for name in *names {
                let field = table_get(state, Val::Table(table), name);
                // The client gives no reason for a field (measured in 12.2.0.71601 with
                // `SetGradient`).
                found |= check_value(state, policy, rule, required, field, call)
                    .map_err(|_| String::new())?;
            }
        }
        Contents::Struct(id) => {
            for (name, rule) in &policies().arg_structs[*id] {
                let field = table_get(state, Val::Table(table), name);
                let required = if rule.caps == 0 { required } else { rule.caps };
                found |= check_argument(state, policy, rule, required, field, call, depth + 1)?;
            }
        }
        Contents::List(rule) => {
            for (_, value) in table_entries(state, table) {
                found |= check_argument(state, policy, rule, required, value, call, depth + 1)?;
            }
        }
    }
    Ok(found)
}

/// The table whose contents the function reads, also when the table itself is secret.
fn contents_table(
    state: &mut LuaState,
    value: Val,
    rule: &ArgRule,
    depth: u32,
) -> Option<GcRef<Table>> {
    if matches!(rule.contents, Contents::None) || depth > MAX_TABLE_DEPTH {
        return None;
    }
    let Val::Table(table) = host_secret_payload(state, value) else {
        return None;
    };
    // Widgets are references.
    let widget = state.gc.tables.get(table)?.backing().is_some();
    (!widget).then_some(table)
}

fn contains_secret(state: &LuaState, table: GcRef<Table>, depth: u32) -> bool {
    depth <= MAX_TABLE_DEPTH
        && table_entries(state, table)
            .into_iter()
            .any(|(_, value)| match value {
                Val::Table(inner) => contains_secret(state, inner, depth + 1),
                _ => is_secret_value(state, value),
            })
}

fn table_entries(state: &LuaState, table: GcRef<Table>) -> Vec<(Val, Val)> {
    let Some(table) = state.gc.tables.get(table) else {
        return Vec::new();
    };
    let mut entries: Vec<(Val, Val)> = table
        .array_slice()
        .iter()
        .enumerate()
        .map(|(index, value)| (Val::Num(index as f64 + 1.0), *value))
        .collect();
    entries.extend(table.hash_entries());
    entries
}

fn check_value(
    state: &LuaState,
    policy: &Policy,
    rule: &ArgRule,
    required: u32,
    value: Val,
    call: &mut Context,
) -> Result<bool, String> {
    let Some(caps) = secret_value_caps(state, value) else {
        return Ok(false);
    };
    let qualified = caps & required == required;
    if let Some(reason) = rejection(policy, rule, call.tainted, qualified) {
        return Err(reason);
    }
    call.secret_args = true;
    call.qualified &= qualified;
    call.shared_caps &= caps;
    Ok(true)
}

const MISSING_CAPS: &str =
    "Secret value does not have an allowed capability for tainted execution on this argument.";
/// `SetTexture` checks this itself in the client, and its error has no position.
const MISSING_ASSET: &str =
    "Texture:SetTexture(): Cannot set texture to a secret value without Asset capability.";
/// MEASURED on 12.2.0.71601, with the client's own spelling of the method.
const TEX_COORD_USAGE: &str = "Texture:SetTextCoord(): Usage (minX, maxX, minY, maxY) or \
     (ULx, ULy, LLx, LLy, URx, URy, LRx, LRy)";
const NEVER: &str = "Secret values are not allowed for this argument.";

fn label_rejection(arguments: Arguments) -> &'static str {
    match arguments {
        Arguments::NotAllowed => NEVER,
        _ => "Secret values are only allowed during untainted execution for this argument.",
    }
}

fn rejection(policy: &Policy, rule: &ArgRule, tainted: bool, qualified: bool) -> Option<String> {
    if rule.never || policy.arguments == Arguments::NotAllowed {
        return Some(NEVER.to_owned());
    }
    if !tainted {
        return None;
    }
    if policy.arguments == Arguments::Untainted && !rule.conditional {
        return Some(label_rejection(policy.arguments).to_owned());
    }
    (!qualified).then(|| MISSING_CAPS.to_owned())
}

/// Give the function plain values. The caller's own tables stay unchanged.
fn replace_arguments(state: &mut LuaState, policy: &Policy) {
    let first = state.base + usize::from(policy.is_method());
    for slot in first..state.top {
        match policy.arg(slot - first) {
            Some(rule) if !rule.reference => {
                if let Some(plain) = plain_argument(state, rule, state.stack_get(slot), 0) {
                    state.stack_set(slot, plain);
                }
            }
            _ => {}
        }
    }
}

/// The value without secrets in the parts that the function reads, or `None` if it has none.
fn plain_argument(state: &mut LuaState, rule: &ArgRule, value: Val, depth: u32) -> Option<Val> {
    if rule.reference {
        return None;
    }
    let plain = is_secret_value(state, value).then(|| host_secret_payload(state, value));
    let copy = contents_table(state, value, rule, depth).and_then(|table| {
        map_table(state, table, |state, key, value| match &rule.contents {
            Contents::List(rule) => plain_argument(state, rule, value, depth + 1),
            Contents::Struct(id) => {
                let name = string_value(state, key)?;
                let rule = policies().arg_structs[*id].get(name.as_str())?;
                plain_argument(state, rule, value, depth + 1)
            }
            _ => is_secret_value(state, value).then(|| host_secret_payload(state, value)),
        })
    });
    copy.or(plain)
}

/// The documentation makes this result secret for a tainted caller, by its nature or
/// because of the receiver's state.
fn is_secret_source(state: &LuaState, policy: &Policy) -> LuaResult<bool> {
    if policy.secret_returns {
        return Ok(true);
    }
    if !policy.predicates.is_empty() {
        let subject = subject(state, policy);
        for predicate in &policy.predicates {
            if secrecy::is_secret(state, *predicate, &subject)? {
                return Ok(true);
            }
        }
    }
    if !policy.is_method() {
        return Ok(false);
    }
    if let Some(has_secrets) = policy.object_has_secrets {
        return Ok(has_secrets(state, state.stack_get(state.base)));
    }
    let Ok(id) = frame_id_from_stack_unrestricted(state, 1) else {
        return Ok(false);
    };
    if policy.when_anchoring_secret {
        return Ok(text_size_is_secret(state, id, policy)?
            || super::frame::methods::secret_origin::geometry_is_secret(state, id)?);
    }
    let sim = borrow_state(state)?;
    // A frame is visible only if its ancestors are, so their Shown aspect counts.
    let ancestors = policy.name == "IsVisible";
    let mut current = Some(id);
    while let Some(frame) = current.and_then(|id| sim.widgets.get(id)) {
        if secret_aspects(frame) & policy.return_aspects != 0
            || (policy.reads_texture && frame.secret_texture)
        {
            return Ok(true);
        }
        if !ancestors {
            break;
        }
        current = frame.parent_id;
    }
    // The coordinates end where the filled part of the bar ends.
    Ok(policy.return_aspects & aspect::TEX_COORDS != 0
        && (sim.widgets.get(id)).is_some_and(|frame| {
            super::frame::methods::secret_origin::shows_secret_bar_value(&sim.widgets, frame)
        }))
}

fn subject(state: &LuaState, policy: &Policy) -> Subject {
    let argument = |index: usize| {
        let slot = state.base + index;
        (slot < state.top).then(|| host_secret_payload(state, state.stack_get(slot)))
    };
    let number = |index: Option<usize>| match index.and_then(argument) {
        Some(Val::Num(number)) => Some(number as i32),
        _ => None,
    };
    Subject {
        units: policy
            .unit_args
            .iter()
            .filter_map(|index| string_value(state, argument(*index)?))
            .collect(),
        power_type: number(policy.power_arg),
        spell: number(policy.spell_arg),
    }
}

/// The size of a FontString with secret text is secret, also after `ClearText`
/// (12.2.0.71601). INFERRED: a width that was set stays public in `GetWidth`.
fn text_size_is_secret(state: &LuaState, id: u64, policy: &Policy) -> LuaResult<bool> {
    let sim = borrow_state(state)?;
    Ok(sim.widgets.get(id).is_some_and(|frame| {
        frame.has_secret_text_size()
            && (policy.object == "SimpleFontStringAPI"
                || frame.width <= 0.0
                || frame.width_is_text_auto)
    }))
}

/// Recorded aspects plus those that the engine tracks per input.
fn secret_aspects(frame: &Frame) -> u32 {
    [
        (frame.secret_text, aspect::TEXT),
        (frame.secret_shown, aspect::SHOWN),
        (frame.secret_timing, aspect::BAR_VALUE | aspect::COOLDOWN),
        (
            frame.secret_button_state || frame.secret_button_enabled,
            aspect::BUTTON_STATE,
        ),
        (
            frame.secret_scroll_horizontal || frame.secret_scroll_vertical,
            aspect::SCROLL_OFFSET,
        ),
    ]
    .iter()
    .filter(|(secret, _)| *secret)
    .fold(frame.explicit_secret_aspects, |mask, (_, bits)| mask | bits)
}

// ── After the call ──────────────────────────────────────────────────────────

fn exit(state: &mut LuaState, boundary: u32, call: BoundaryCall, mut count: u32) -> LuaResult<u32> {
    if matches!(boundary, LIBRARY | LIBRARY_JOIN) {
        for slot in state.top - count as usize..state.top {
            let value = state.stack_get(slot);
            if matches!(value, Val::Bool(_) | Val::Num(_) | Val::Str(_)) {
                let value = host_secret_with_exact_caps(state, value, secret_caps::NONE);
                state.stack_set(slot, value);
            }
        }
        return Ok(count);
    }
    let context = match Context::unpack(call.data) {
        Some(context) => context,
        // The call had no secret argument, but a result is secret.
        None => match resolve(state, boundary) {
            Some((id, _)) => Context::new(id, !can_access_secrets(state)),
            None => return Ok(count),
        },
    };
    let policy = &policies().policies[context.policy];
    if policy.completes {
        if manifest_results::returned_nothing(state, policy.doc, count as usize) {
            return Ok(0);
        }
        let returns = &policy.doc.returns;
        count = manifest_results::complete(state, &policy.call, returns, count as usize)? as u32;
        let results = state.top - count as usize..state.top;
        let labels = labels_results(policy, context)
            || results
                .into_iter()
                .any(|slot| is_secret_value(state, state.stack_get(slot)));
        if !labels {
            return Ok(count);
        }
    }
    if context.secret_args && policy.sets_texture {
        mark_texture(state)?;
    }
    if policy.never_returns {
        return Ok(count);
    }
    let first = state.top - count as usize;
    for index in 0..count as usize {
        let slot = first + index;
        let value = state.stack_get(slot);
        let rule = policy.result(index);
        if let Some(value) = secret_result(state, value, rule, None, context, 0) {
            state.stack_set(slot, value);
        }
    }
    Ok(count)
}

/// Aspects of the receiver become secret with the value. `SetPreventSecretValues`
/// blocks new marks.
fn record_aspects(state: &LuaState, aspects: u32) -> LuaResult<()> {
    if let Ok(id) = frame_id_from_stack_unrestricted(state, 1)
        && let Some(frame) = borrow_state_mut(state)?.widgets.get_mut(id)
        && !frame.prevent_secret_values
    {
        frame.explicit_secret_aspects |= aspects;
    }
    Ok(())
}

/// A texture asset has no aspect. The setter itself resets this mark first.
fn mark_texture(state: &LuaState) -> LuaResult<()> {
    if let Ok(id) = frame_id_from_stack_unrestricted(state, 1)
        && let Some(frame) = borrow_state_mut(state)?.widgets.get_mut(id)
        && !frame.prevent_secret_values
    {
        frame.secret_texture = true;
    }
    Ok(())
}

/// The value of a bar that the client's secure code filled with a secret.
#[cfg(feature = "retail-12-2-0")]
pub(crate) fn mark_secret_bar_value(bar: &mut Frame) {
    if !bar.prevent_secret_values {
        bar.explicit_secret_aspects |= aspect::BAR_VALUE;
    }
}

pub(crate) fn has_secret_bar_value(state: &LuaState, id: u64) -> LuaResult<bool> {
    Ok((borrow_state(state)?.widgets.get(id)).is_some_and(bar_value_is_secret))
}

pub(crate) fn bar_value_is_secret(bar: &Frame) -> bool {
    secret_aspects(bar) & aspect::BAR_VALUE != 0
}

/// The value that replaces a result, or `None` to keep it. `inherited` are the
/// capabilities of the table around the value; they count if its own documentation names
/// none, because a table itself has no capabilities.
fn secret_result(
    state: &mut LuaState,
    value: Val,
    rule: Option<&ReturnRule>,
    inherited: Option<u32>,
    context: Context,
    depth: u32,
) -> Option<Val> {
    if rule.is_some_and(|rule| rule.never || matches!(rule.shape, Shape::Opaque)) {
        return None;
    }
    let caps = rule
        .filter(|rule| rule.caps != 0)
        .map(|rule| granted_caps(rule, context))
        .or(inherited);
    if is_secret_value(state, value) {
        return relabelled(state, value, caps?);
    }
    let wrap = context.secret_args
        || context.secret_source
        || (context.tainted && rule.is_some_and(|rule| rule.always));
    match value {
        Val::Bool(_) | Val::Num(_) | Val::Str(_) if wrap => {
            Some(host_secret_with_exact_caps(state, value, caps.unwrap_or(0)))
        }
        Val::Table(table) if depth < MAX_TABLE_DEPTH => {
            secret_table(state, table, rule?, caps, context, wrap, depth)
        }
        Val::Userdata(_) if wrap => {
            // The object is made for this call. It is no secret itself, but its times are.
            lua_duration_object::hide_timing(state, value);
            None
        }
        _ => None,
    }
}

/// A secret that the engine made itself gets the documented capabilities.
fn relabelled(state: &mut LuaState, value: Val, caps: u32) -> Option<Val> {
    let caps = secret_payload_kind(state, value).map_or(0, secret_caps::valid_for) & caps;
    if secret_value_caps(state, value) == Some(caps) {
        return None;
    }
    let plain = host_secret_payload(state, value);
    Some(host_secret_with_exact_caps(state, plain, caps))
}

fn granted_caps(rule: &ReturnRule, context: Context) -> u32 {
    if !context.secret_args {
        return rule.caps;
    }
    match rule.caps_policy {
        CapsPolicy::Unconditional => rule.caps,
        CapsPolicy::RequiresNoSecretArgs => 0,
        CapsPolicy::RequiresQualifiedArgs if context.qualified => rule.caps,
        CapsPolicy::RequiresQualifiedArgs => 0,
        CapsPolicy::ReducedBySecretArgs => rule.caps & context.shared_caps,
    }
}

/// Secrets inside a documented structure, list, color or vector. Widgets and script
/// objects are references, and a reference is not secret.
fn secret_table(
    state: &mut LuaState,
    table: GcRef<Table>,
    rule: &ReturnRule,
    caps: Option<u32>,
    context: Context,
    wrap: bool,
    depth: u32,
) -> Option<Val> {
    let source = state.gc.tables.get(table)?;
    // A Lua value of any type: a table is somebody's object and keeps its identity.
    if source.backing().is_some() || matches!(rule.shape, Shape::Value) {
        return None;
    }
    // A structure without documented fields, such as `TooltipData`. The aura and
    // tooltip functions label their fields themselves when auras are restricted. An object
    // with a metatable keeps its identity.
    let undocumented = matches!(rule.shape, Shape::Scalar);
    if undocumented && (!context.secret_args || source.metatable().is_some()) {
        return None;
    }
    // The documentation of `UnitHealthPercent` and its like names the capabilities of a number.
    // With a color curve the result is a color. On 12.2 its channels have the Color capability
    // alone (MEASURED, `caps.colour-curve`); before, INFERRED: the number's capabilities as well.
    let caps = match rule.shape {
        Shape::CurveResult => caps.map(|caps| match caps {
            0 => 0,
            _ if cfg!(feature = "retail-12-2-0") => secret_caps::COLOR,
            _ => caps | secret_caps::COLOR,
        }),
        _ => caps,
    };
    let field_context = Context {
        secret_source: context.secret_source || wrap,
        ..context
    };
    let structs = &policies().structs;
    // Most tables have no secrets; do not look up the rules of their plain fields.
    let plain_matters = wrap
        || (context.tainted
            && matches!(&rule.shape, Shape::Struct(id) if structs[*id].values().any(|rule| rule.always)));
    map_table(state, table, |state, key, value| {
        if !plain_matters && !matches!(value, Val::Table(_)) && !is_secret_value(state, value) {
            return None;
        }
        // INFERRED: Blizzard's tooltip code compares these; they follow from the function
        // that was called, not from the secret.
        if undocumented
            && string_value(state, key)
                .is_some_and(|name| matches!(name.as_str(), "type" | "dataInstanceID"))
        {
            return None;
        }
        let field = match &rule.shape {
            Shape::List(inner) => Some(&**inner),
            Shape::Struct(id) => {
                let name = string_value(state, key)?;
                structs[*id].get(name.as_str())
            }
            Shape::Fields | Shape::CurveResult | Shape::Scalar
                if matches!(value, Val::Table(_)) =>
            {
                Some(rule)
            }
            _ => None,
        };
        secret_result(state, value, field, caps, field_context, depth + 1)
    })
}

/// A shallow copy with some values replaced, or `None` if no value changes. The
/// original can be shared state, so it stays as it is.
fn map_table(
    state: &mut LuaState,
    table: GcRef<Table>,
    mut replace: impl FnMut(&mut LuaState, Val, Val) -> Option<Val>,
) -> Option<Val> {
    let metatable = state.gc.tables.get(table)?.metatable();
    let mut entries = table_entries(state, table);
    let mut changed = false;
    for (key, value) in &mut entries {
        if !value.is_nil()
            && let Some(replacement) = replace(state, *key, *value)
        {
            *value = replacement;
            changed = true;
        }
    }
    if !changed {
        return None;
    }
    let mut copy = Table::new();
    for (key, value) in entries.into_iter().filter(|(_, value)| !value.is_nil()) {
        // The source accepted the key.
        let _ = copy.raw_set(key, value, &state.gc.string_arena);
    }
    copy.set_metatable(metatable);
    Some(Val::Table(state.gc.alloc_table(copy)))
}

fn string_value(state: &LuaState, value: Val) -> Option<String> {
    let Val::Str(reference) = value else {
        return None;
    };
    let text = state.gc.string_arena.get(reference)?;
    std::str::from_utf8(text.data()).ok().map(str::to_owned)
}
