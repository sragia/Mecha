//! Lightweight loader environment for addon loading.

use super::env::WowLuaEnv;
use super::globals::security::mark_secure_replay_state;
use super::methods::create_string;
use crate::Result;
use crate::lua_api::methods::{call_function_state_multi, create_table};
use crate::lua_bridge::table_set_rust_fn_static;
use rilua::Val;
use rilua::vm::closure::RustFn;
use rilua::vm::state::LuaState;
use rilua::{Function, LuaApiMut};
use std::borrow::Cow;
use std::cell::{Ref, RefMut};
use std::marker::PhantomData;
use std::ptr::NonNull;
use std::rc::Rc;

use super::state::SimState;

/// A generated chunk does the work of the client's native loader, so its stores
/// take the source of the load.
fn stamp_load_source(state: &mut LuaState, chunk: &Function) -> Result<()> {
    let Some(source) = rilua::api::stack_taint_origin(state).map(str::to_owned) else {
        return Ok(());
    };
    crate::lua_api::taint::stamp_addon_taint_state(state, chunk, &source)
        .map_err(|error| crate::Error::Other(error.to_string()))
}

pub(crate) enum GeneratedChunkArg {
    String(String),
    Number(f64),
    /// A native function. XML regions never call the public `Create*` and `Set*Texture`
    /// methods, so replacing those methods in Lua does not affect XML loading.
    NativeFunction {
        key: &'static str,
        function: RustFn,
    },
}

pub struct LoaderEnv<'a> {
    lua: Rc<std::cell::RefCell<rilua::Lua>>,
    state: Rc<std::cell::RefCell<SimState>>,
    current_state: Option<NonNull<LuaState>>,
    _marker: PhantomData<&'a WowLuaEnv>,
}

impl<'a> LoaderEnv<'a> {
    pub fn new(env: &'a WowLuaEnv) -> Self {
        Self {
            lua: Rc::clone(&env.lua),
            state: Rc::clone(&env.state),
            current_state: None,
            _marker: PhantomData,
        }
    }

    pub fn from_parts(
        lua: Rc<std::cell::RefCell<rilua::Lua>>,
        state: Rc<std::cell::RefCell<SimState>>,
    ) -> LoaderEnv<'static> {
        Self::from_parts_with_state(lua, state, None)
    }

    pub fn from_parts_active(
        lua: Rc<std::cell::RefCell<rilua::Lua>>,
        state: Rc<std::cell::RefCell<SimState>>,
        current_state: &mut LuaState,
    ) -> LoaderEnv<'static> {
        Self::from_parts_with_state(lua, state, Some(NonNull::from(current_state)))
    }

    fn from_parts_with_state(
        lua: Rc<std::cell::RefCell<rilua::Lua>>,
        state: Rc<std::cell::RefCell<SimState>>,
        current_state: Option<NonNull<LuaState>>,
    ) -> LoaderEnv<'static> {
        LoaderEnv {
            lua,
            state,
            current_state,
            _marker: PhantomData,
        }
    }

    fn load_dynamic_chunk_without_slots(
        state: &mut LuaState,
        code: &str,
        tag: &str,
    ) -> Result<rilua::Function> {
        let saved_slots = state.global_slots.take();
        let cache_tag = format!("{tag}-no-global-slots");
        let result = crate::loader::chunk_cache::load_chunk(state, code, &cache_tag)
            .map_err(|e| crate::Error::Other(e.to_string()));
        state.global_slots = saved_slots;
        result
    }

    pub fn with_state<T, E>(
        &self,
        f: impl FnOnce(&mut LuaState) -> std::result::Result<T, E>,
    ) -> std::result::Result<T, E> {
        match self.current_state {
            Some(mut current_state) => {
                let state = unsafe { current_state.as_mut() };
                f(state)
            }
            None => {
                let mut lua = self.lua.borrow_mut();
                f(lua.state_mut())
            }
        }
    }

    fn loading_addon_uses_secure_env(&self) -> bool {
        let state = self.state.borrow();
        state.loading_addon_secure_env.unwrap_or_else(|| {
            state
                .loading_addon_index
                .and_then(|idx| state.addons.get(idx as usize))
                .is_some_and(|addon| addon.use_secure_env)
        })
    }

    fn apply_generated_chunk_environment(
        &self,
        state: &mut LuaState,
        func: &Function,
    ) -> Result<()> {
        let secure_addon = self.loading_addon_uses_secure_env();
        if secure_addon {
            // Retail 12.1.5 uses the temporary proxy; other profiles use secureenv.
            mark_secure_replay_state(state, func)?;
        }
        let preserve_secure_replay = secure_addon
            && crate::client_profile::is_active_retail_12_1_5()
            && super::methods::borrow_state(state)?
                .loading_scoped_script_env
                .is_some();
        if preserve_secure_replay {
            return Ok(());
        }
        apply_loading_scoped_fenv_state(state, func)
    }

    pub fn exec(&self, code: &str) -> Result<()> {
        self.exec_chunk(code, true)
    }

    pub(crate) fn exec_with_result(&self, code: &str) -> Result<Vec<Val>> {
        self.exec_generated(code, &[])
    }

    pub fn exec_public(&self, code: &str) -> Result<()> {
        self.exec_chunk(code, false)
    }

    /// Generated XML chunks receive the argument table before the wrapper evaluator.
    pub(crate) fn exec_with_args(&self, code: &str, args: &[GeneratedChunkArg]) -> Result<()> {
        self.exec_generated(code, args).map(drop)
    }

    fn exec_chunk(&self, code: &str, use_loading_environment: bool) -> Result<()> {
        let (code, frame_ids) = frame_ids_as_arguments(code, 0);
        let code = if frame_ids.is_empty() {
            code
        } else {
            format!("local __args = ...; {code}").into()
        };
        self.with_state(|state| {
            let func = Self::load_dynamic_chunk_without_slots(state, &code, "loader-exec")?;
            if use_loading_environment {
                self.apply_generated_chunk_environment(state, &func)?;
            }
            stamp_load_source(state, &func)?;
            let args = if frame_ids.is_empty() {
                Vec::new()
            } else {
                vec![create_generated_args_table(state, &[], &frame_ids)?]
            };
            crate::lua_api::script_helpers::call_void_function_state(
                state,
                Val::Function(func.gc_ref()),
                &args,
            )
            .map_err(crate::Error::Other)
        })
    }

    pub(crate) fn exec_generated(
        &self,
        code: &str,
        args: &[GeneratedChunkArg],
    ) -> Result<Vec<Val>> {
        let positional = args
            .iter()
            .filter(|arg| !matches!(arg, GeneratedChunkArg::NativeFunction { .. }))
            .count();
        let (code, frame_ids) = frame_ids_as_arguments(code, positional);
        self.with_state(|state| {
            // Generated code reads its arguments through the `__args` local, so no
            // statement starts with `(`, which Lua 5.1 can reject as ambiguous.
            let separator = if crate::loader::helpers::uses_native_xml_wrapper_text() {
                '\n'
            } else {
                ' '
            };
            let source = format!(
                "local __args, {} = ...{separator}{code}",
                crate::loader::helpers::XML_HELPER_LOCALS
            );
            let func = Self::load_dynamic_chunk_without_slots(state, &source, "loader-exec")?;
            self.apply_generated_chunk_environment(state, &func)?;
            stamp_load_source(state, &func)?;
            let values = Self::generated_values(state, args, &frame_ids)?;
            call_function_state_multi(state, Val::Function(func.gc_ref()), &values)
                .map_err(|error| crate::Error::Other(error.to_string()))
        })
    }

    fn generated_values(
        state: &mut LuaState,
        args: &[GeneratedChunkArg],
        frame_ids: &[f64],
    ) -> Result<[Val; 4]> {
        let args = if args.is_empty() && frame_ids.is_empty() {
            Val::Nil
        } else {
            create_generated_args_table(state, args, frame_ids)?
        };
        let [evaluate, accept, set_binding] =
            super::globals::loader_script_bindings::xml_helper_values(state);
        Ok([args, evaluate, accept, set_binding])
    }

    pub fn exec_with_varargs(
        &self,
        code: &str,
        name: &str,
        addon_name: &str,
        addon_table: Val,
    ) -> Result<()> {
        self.with_state(|state| {
            let saved_slots = state.global_slots.take();
            let func = LuaApiMut::load_bytes(state, code.as_bytes(), name)?;
            state.global_slots = saved_slots;
            let addon_name = create_string(state, addon_name);
            crate::lua_api::methods::call_function_state(
                state,
                Val::Function(func.gc_ref()),
                &[addon_name, addon_table],
            )?;
            Ok(())
        })
    }

    pub fn fire_event_with_args(&self, event: &str, args: &[Val]) -> Result<()> {
        self.with_state(|state| {
            super::globals::state_backed_queries::dispatch_event_now(state, event, args)?;
            Ok(())
        })
    }

    pub fn restore_post_cleanup_globals(&self) -> crate::Result<()> {
        let mut lua = self.lua.borrow_mut();
        super::workarounds::restore_post_cleanup_globals(&mut lua, Rc::clone(&self.state))
    }

    pub fn create_addon_table(&self) -> Result<Val> {
        self.with_state(create_addon_table_state)
    }

    pub fn lua(&self) -> &Rc<std::cell::RefCell<rilua::Lua>> {
        &self.lua
    }

    pub fn rilua(&self) -> Ref<'_, rilua::Lua> {
        self.lua.borrow()
    }

    pub fn rilua_mut(&self) -> RefMut<'_, rilua::Lua> {
        self.lua.borrow_mut()
    }

    pub fn state(&self) -> &Rc<std::cell::RefCell<SimState>> {
        &self.state
    }

    /// The TOC files parsed in this UI session.
    pub fn toc_cache(&self) -> Rc<crate::toc::TocCache> {
        self.state.borrow().toc_cache()
    }
}

/// Replace the frame IDs in generated code with arguments, numbered after `positional`
/// others. Frame IDs differ in every load, so with them in the text no reload would find
/// its chunks in the bytecode cache.
fn frame_ids_as_arguments(code: &str, positional: usize) -> (Cow<'_, str>, Vec<f64>) {
    const REFERENCE: &str = "__rilua_frame_refs[";
    let mut ids: Vec<f64> = Vec::new();
    let mut result = String::new();
    let mut copied = 0;
    for (start, _) in code.match_indices(REFERENCE) {
        let start = start + REFERENCE.len();
        let Some(length) = code[start..].find(']') else {
            break;
        };
        // An index that is already an argument is not a number.
        let Ok(id) = code[start..start + length].parse::<u64>() else {
            continue;
        };
        let id = id as f64;
        let index = ids
            .iter()
            .position(|known| *known == id)
            .unwrap_or_else(|| {
                ids.push(id);
                ids.len() - 1
            });
        result.push_str(&code[copied..start]);
        result.push_str(&format!("__args[{}]", positional + index + 1));
        copied = start + length;
    }
    if ids.is_empty() {
        return (code.into(), ids);
    }
    result.push_str(&code[copied..]);
    (result.into(), ids)
}

fn create_generated_args_table(
    state: &mut LuaState,
    args: &[GeneratedChunkArg],
    frame_ids: &[f64],
) -> Result<Val> {
    let size = args.len() + frame_ids.len();
    let table_ref = state
        .gc
        .alloc_table(rilua::vm::table::Table::with_sizes(size, 1));
    let mut positional_index = 0;
    let frame_ids: Vec<_> = frame_ids
        .iter()
        .map(|id| GeneratedChunkArg::Number(*id))
        .collect();
    for arg in args.iter().chain(&frame_ids) {
        let value = match arg {
            GeneratedChunkArg::String(text) => create_string(state, text),
            GeneratedChunkArg::Number(number) => Val::Num(*number),
            GeneratedChunkArg::NativeFunction { key, function } => {
                table_set_rust_fn_static(state, table_ref, key, *function)
                    .map_err(|error| crate::Error::Other(error.to_string()))?;
                continue;
            }
        };
        positional_index += 1;
        let table = state.gc.tables.get_mut(table_ref).ok_or_else(|| {
            crate::Error::Other("generated XML arguments table is invalid".into())
        })?;
        table
            .raw_set(
                Val::Num(positional_index as f64),
                value,
                &state.gc.string_arena,
            )
            .map_err(|error| crate::Error::Other(error.to_string()))?;
    }
    state.gc.barrier_back(table_ref);
    Ok(Val::Table(table_ref))
}

pub(crate) fn apply_loading_scoped_fenv_state(state: &mut LuaState, func: &Function) -> Result<()> {
    let scoped_env = {
        let sim = super::methods::borrow_state(state)?;
        sim.loading_scoped_script_env
    };
    let Some(Val::Table(env_ref)) = scoped_env else {
        return Ok(());
    };
    if !matches!(
        state.gc.closures.get(func.gc_ref()),
        Some(rilua::vm::closure::Closure::Lua(_))
    ) {
        return Ok(());
    }
    let env = rilua::Table::from_gc_ref(env_ref);
    rilua::api::state_set_fenv(state, func, &env)?;
    Ok(())
}

pub(crate) fn create_addon_table(lua: &mut rilua::Lua) -> Result<Val> {
    create_addon_table_state(lua.state_mut())
}

pub(crate) fn create_addon_table_state(state: &mut LuaState) -> Result<Val> {
    let table = create_table(state);
    let Val::Table(table_ref) = table else {
        unreachable!("create_table must return a table");
    };
    table_set_rust_fn_static(state, table_ref, "unpack", addon_table_unpack)?;
    Ok(table)
}

fn addon_table_unpack(state: &mut LuaState) -> rilua::LuaResult<u32> {
    let table = state.stack_get(state.base);
    let values = addon_table_values(state, table);
    for value in values {
        state.push(value);
    }
    Ok(4)
}

fn addon_table_values(state: &LuaState, table: Val) -> [Val; 4] {
    let Val::Table(table_ref) = table else {
        return [Val::Nil, Val::Nil, Val::Nil, Val::Nil];
    };
    let Some(table) = state.gc.tables.get(table_ref) else {
        return [Val::Nil, Val::Nil, Val::Nil, Val::Nil];
    };
    let values = table.array_slice();
    [
        values.first().copied().unwrap_or(Val::Nil),
        values.get(1).copied().unwrap_or(Val::Nil),
        values.get(2).copied().unwrap_or(Val::Nil),
        values.get(3).copied().unwrap_or(Val::Nil),
    ]
}

#[cfg(test)]
mod tests {
    use super::frame_ids_as_arguments;

    #[test]
    fn frame_ids_leave_the_text_of_generated_code() {
        let code = "local a = r.__rilua_frame_refs[12] r.__rilua_frame_refs[__args[1]]:B(r.__rilua_frame_refs[7], r.__rilua_frame_refs[12])";
        let (text, ids) = frame_ids_as_arguments(code, 1);
        assert_eq!(
            text,
            "local a = r.__rilua_frame_refs[__args[2]] r.__rilua_frame_refs[__args[1]]:B(r.__rilua_frame_refs[__args[3]], r.__rilua_frame_refs[__args[2]])"
        );
        assert_eq!(ids, [12.0, 7.0]);
        assert!(frame_ids_as_arguments("return 1", 0).1.is_empty());
    }
}
