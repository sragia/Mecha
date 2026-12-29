//! What addons find in `_G`: only the functions, libraries and constants that the client has.
//!
//! Mecha has more than that. Its own Lua code calls `debug.getinfo` and `FireEvent`, and the
//! engine also models older clients with `UnitBuff`, `GetMouseFocus` and `UseContainerItem`. An
//! addon for 12.2 that uses one of them would work here and fail in the game. So they leave `_G`
//! before the first addon loads. Blizzard's files have run by then: what those define stays, such
//! as the deprecated functions. Mecha's own code still finds what has left, see [`host_global`].
//!
//! Which functions the client has is in the manifest, and `retail_12_2_absent.txt` lists the rest.
//! VERIFIED: a client of 12.2.0.71509 has none of those that leave (its globals:
//! github.com/Ketho/BlizzardInterfaceResources).

use super::callstack::{SECURE_HOOK_CHUNK, ThreadStack, is_host_chunk};
use super::manifest_api::string_entries;
use super::methods::{registry_get, registry_table_or_create, table_get, table_set};
use crate::api_manifest::{ApiManifest, active};
use crate::lua_bridge::stack_val;
use rilua::vm::closure::Closure;
use rilua::vm::state::LuaState;
use rilua::{LuaApiMut, LuaResult, Val};

/// `{ [name] = value }` of everything that has left `_G`.
const HOST_GLOBALS_KEY: &str = "__wow_host_globals";

/// Libraries of Lua that the client does not have.
const LIBRARIES: &[&str] = &["debug", "io", "os", "package"];

/// Functions of libraries that the client does not have.
const LIBRARY_FUNCTIONS: &[(&str, &str)] = &[("math", "mod"), ("table", "unpack")];

/// Functions of Blizzard's files that Mecha defines itself.
const BLIZZARD_FUNCTIONS: &[&str] = &[
    "FCF_OnUpdate",
    "InGlue",
    "LocalizeFrames",
    "SetupLocalization",
];

/// Constants, enums and namespaces of older clients that 12.2 lacks.
const ABSENT_NAMES: &str = include_str!("globals/enum_data/retail_12_2_absent.txt");

/// Take everything out of `_G` that the client does not have. Later calls find what Mecha has
/// added since, and leave the globals of addons alone.
pub fn hide_host_globals(env: &super::WowLuaEnv) {
    let Some(manifest) = active() else {
        return;
    };
    let mut lua = env.rilua_mut();
    let state = lua.state_mut();
    let hidden = registry_table_or_create(state, HOST_GLOBALS_KEY);
    let global = Val::Table(state.global);
    for (name, value) in string_entries(state, global) {
        let leaves = if LIBRARIES.contains(&name.as_str()) {
            let known = table_get(state, hidden, &name);
            known == Val::Nil || known == value
        } else {
            is_host_function(state, manifest, &name, value)
        };
        if leaves {
            table_set(state, hidden, &name, value);
            table_set(state, global, &name, Val::Nil);
        }
    }
    for (library, member) in LIBRARY_FUNCTIONS {
        let library = table_get(state, global, library);
        table_set(state, library, member, Val::Nil);
    }
    // The list was measured on a 12.2 client only.
    let measured = crate::client_profile::is_active_retail_12_2_0();
    let names = ABSENT_NAMES
        .lines()
        .filter(|line| measured && !line.starts_with('#'));
    for name in names {
        remove_absent_name(state, global, name);
    }
}

/// `name` is `LE_SOMETHING`, `Enum.Something` or `Constants.Something.Member`. A star at its end
/// stands for the table and for the one that describes it, `Enum.SomethingMeta`.
fn remove_absent_name(state: &mut LuaState, global: Val, name: &str) {
    let (path, member) = name.rsplit_once('.').unwrap_or(("", name));
    let mut keys = path.split('.').filter(|key| !key.is_empty());
    let parent = keys.try_fold(global, |table, key| {
        let table = table_get(state, table, key);
        matches!(table, Val::Table(_)).then_some(table)
    });
    let Some(parent) = parent else {
        return;
    };
    if let Some(member) = member.strip_suffix('*') {
        remove_unless_of_addon(state, parent, member);
        remove_unless_of_addon(state, parent, &format!("{member}Meta"));
    } else {
        remove_unless_of_addon(state, parent, member);
    }
}

/// An addon may define a name that the client lacks.
fn remove_unless_of_addon(state: &mut LuaState, parent: Val, member: &str) {
    let Val::Table(table) = parent else {
        return;
    };
    let table = state.gc.tables.get(table);
    let writer = table.and_then(|table| table.get_slot_taint_str(member.as_bytes()));
    if writer.is_none() {
        table_set(state, parent, member, Val::Nil);
    }
}

/// Whether a global is a function of Mecha that the client does not have. Mecha's internal names
/// stay: no addon knows them.
fn is_host_function(state: &LuaState, manifest: &ApiManifest, name: &str, value: Val) -> bool {
    let Val::Function(function) = value else {
        return false;
    };
    let source = state.gc.closures.get(function).and_then(Closure::as_lua);
    let of_host = source.is_some_and(|closure| {
        let source = closure.proto.source.as_str();
        is_host_chunk(source) && source != SECURE_HOOK_CHUNK
    });
    of_host
        && !name.starts_with("__")
        && !name.starts_with("A_")
        && !BLIZZARD_FUNCTIONS.contains(&name)
        && manifest.has_function(name) == Some(false)
}

/// `remember(name, function)`: a global that `env_init/api_surface_wrapper.lua` takes out of `_G`, so
/// that `A_Admin.IsHostGlobal` knows of it and `mecha check` can say that the client lacks it.
pub(crate) fn remember_host_global(state: &mut LuaState) -> LuaResult<u32> {
    let name = <String as crate::lua_bridge::FromStack>::from_stack(state, 1)?;
    let value = stack_val(state, 2);
    let hidden = registry_table_or_create(state, HOST_GLOBALS_KEY);
    table_set(state, hidden, &name, value);
    Ok(0)
}

/// `A_Admin.IsHostGlobal(name)`: whether addons do not see a global because the client lacks it.
pub(crate) fn is_host_global(state: &mut LuaState) -> LuaResult<u32> {
    let name = stack_val(state, 1);
    let value = hidden_global(state, name);
    state.push(Val::Bool(value != Val::Nil));
    Ok(1)
}

fn hidden_global(state: &mut LuaState, name: Val) -> Val {
    let Val::Table(hidden) = registry_get(state, HOST_GLOBALS_KEY) else {
        return Val::Nil;
    };
    let hidden = state.gc.tables.get(hidden);
    hidden.map_or(Val::Nil, |hidden| hidden.get(name, &state.gc.string_arena))
}

/// `__wow_host_global(name)`, called by the `__index` of `_G`: a global that has left, if Mecha's
/// own Lua code reads it. For everyone else it is nil.
pub(crate) fn host_global(state: &mut LuaState) -> LuaResult<u32> {
    let name = stack_val(state, 1);
    let value = if is_read_by_host(state) {
        hidden_global(state, name)
    } else {
        Val::Nil
    };
    state.push(value);
    Ok(1)
}

/// The function that reads the global is below `__index`, which calls the running function. There
/// may be several of these handlers, each of which asks the one before it.
fn is_read_by_host(state: &LuaState) -> bool {
    let stack = ThreadStack::running(state);
    let lua = |frame: usize| stack.closure(frame).and_then(Closure::as_lua);
    let place = |frame: usize| {
        lua(frame).map(|closure| (&closure.proto.source, closure.proto.line_defined))
    };
    let handler = stack.current.saturating_sub(1);
    let below = (0..handler).rev();
    let reader = below
        .skip_while(|&frame| place(frame) == place(handler))
        .find_map(lua);
    reader.is_some_and(|reader| is_host_chunk(&reader.proto.source))
}
