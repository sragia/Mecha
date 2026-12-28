//! Lua bootstrap strings executed during environment initialisation.
//!
//! The actual Lua sources live in sibling `.lua` files so this Rust file
//! stays small — see `shared_bootstrap.lua` for the pre-addon stubs and
//! `runtime_surface_bootstrap.lua` for the large post-enum runtime surface.

use crate::lua_api::callstack::SECURE_HOOK_CHUNK;
use crate::lua_api::script_helpers::new_script_runner;
use rilua::vm::state::LuaState;
use rilua::{LuaApiMut, LuaResult, Val};

const SECURE_HOOK_LUA: &str = include_str!("secure_hook.lua");
const SHARED_BOOTSTRAP_LUA: &str = include_str!("shared_bootstrap.lua");
const RUNTIME_SURFACE_BOOTSTRAP_LUA: &str = include_str!("runtime_surface_bootstrap.lua");

/// Run `load` with the private call that runs a function without the caller's
/// taint. The bootstrap chunk that receives it keeps it as a local.
pub(super) fn with_secure_call(
    lua: &mut rilua::Lua,
    load: impl FnOnce(&mut rilua::Lua, Val) -> crate::Result<()>,
) -> crate::Result<()> {
    const GLOBAL: &str = "__wow_internal_projection_call";
    LuaApiMut::register_function(lua, GLOBAL, secure_projection_call)?;
    let secure_call = LuaApiMut::get_global_val(lua, GLOBAL);
    load(lua, secure_call)?;
    LuaApiMut::set_global_val(lua, GLOBAL, Val::Nil)?;
    Ok(())
}

pub(crate) fn init_shared_bootstrap(lua: &mut rilua::Lua) -> crate::Result<()> {
    with_secure_call(lua, |lua, secure_projection| {
        let bootstrap = lua.load_bytes(SHARED_BOOTSTRAP_LUA.as_bytes(), "@shared-bootstrap")?;
        #[cfg(feature = "forbidden-aspects")]
        let delegate_projection =
            crate::lua_api::script_object_transfer::delegate_projection(lua.state_mut());
        #[cfg(not(feature = "forbidden-aspects"))]
        let delegate_projection = Val::Nil;
        let new_secure_hook = load_secure_hook(lua)?;
        let args =
            shared_bootstrap_arguments(secure_projection, delegate_projection, new_secure_hook);
        lua.call_function(&bootstrap, &args)?;
        Ok(())
    })?;
    #[cfg(not(feature = "client-wrath"))]
    remove_math_mod(lua)?;
    register_distinct_gfind(lua)
}

<<<<<<< ce63f9166c312ce47db5a1c9aeb37959fedffe5d
/// The function that makes the functions of `hooksecurefunc`.
fn load_secure_hook(lua: &mut rilua::Lua) -> crate::Result<Val> {
    let chunk = lua.load_bytes(SECURE_HOOK_LUA.as_bytes(), SECURE_HOOK_CHUNK)?;
    let run_script = new_script_runner(lua.state_mut());
    let factory = lua.call_function(&chunk, &[run_script])?;
    Ok(factory.first().copied().unwrap_or(Val::Nil))
=======
/// rilua has the Lua 5.0 name `math.mod` of `math.fmod`. No list of a client has it; for Wrath
/// there is no list, so the name stays there.
#[cfg(not(feature = "client-wrath"))]
fn remove_math_mod(lua: &mut rilua::Lua) -> crate::Result<()> {
    lua.exec("math.mod = nil")?;
    Ok(())
>>>>>>> 93e99daa8cfe8803d7dfdef9794b9b8b6307e151
}

fn register_distinct_gfind(lua: &mut rilua::Lua) -> crate::Result<()> {
    use crate::lua_bridge::table_set_rust_fn_static;
    let table = {
        let state = lua.state_mut();
        match crate::c_api::global_val(state, "string") {
            rilua::Val::Table(table) => Some(table),
            _ => None,
        }
    };
    if let Some(table) = table {
        table_set_rust_fn_static(
            lua.state_mut(),
            table,
            "gfind",
            rilua::stdlib::string::str_gmatch,
        )?;
    }
    Ok(())
}

<<<<<<< ce63f9166c312ce47db5a1c9aeb37959fedffe5d
// Keep the order in sync with the names in the first lines of shared_bootstrap.lua.
fn shared_bootstrap_arguments(
    secure_projection: Val,
    delegate_projection: Val,
    new_secure_hook: Val,
) -> [Val; 8] {
=======
fn shared_bootstrap_arguments(secure_projection: Val, delegate_projection: Val) -> [Val; 6] {
>>>>>>> 93e99daa8cfe8803d7dfdef9794b9b8b6307e151
    use crate::client_profile::ACTIVE;
    let (_, retire_glue_owner_defaults) = glue_bootstrap_retirements();
    [
        delegate_projection,
        Val::Bool(cfg!(modern_retail_api)),
        secure_projection,
        Val::Bool(retire_glue_owner_defaults),
        Val::Bool(cfg!(feature = "retail-12-1-5")),
        Val::Bool(ACTIVE.uses_retail_model()),
<<<<<<< ce63f9166c312ce47db5a1c9aeb37959fedffe5d
        Val::Bool(ACTIVE.shares_retail_12_api()),
        new_secure_hook,
=======
>>>>>>> 93e99daa8cfe8803d7dfdef9794b9b8b6307e151
    ]
}

fn secure_projection_call(state: &mut LuaState) -> LuaResult<u32> {
    if state.base >= state.top {
        return Ok(0);
    }
    let function = state.base;
    rilua::stdlib::taint::call_with_stack_taint(
        state,
        function,
        rilua::vm::callinfo::LUA_MULTRET,
        None,
    )?;
    Ok(state.top.saturating_sub(function) as u32)
}

pub(crate) fn init_runtime_surface_bootstrap(lua: &mut rilua::Lua) -> crate::Result<()> {
    with_secure_call(lua, |lua, secure_call| {
        let bootstrap = lua.load_bytes(
            RUNTIME_SURFACE_BOOTSTRAP_LUA.as_bytes(),
            "@runtime_surface_bootstrap.lua",
        )?;
        lua.call_function(&bootstrap, &runtime_surface_arguments(secure_call))?;
        Ok(())
    })
}

fn runtime_surface_arguments(secure_call: Val) -> [Val; 13] {
    use crate::client_profile::{ACTIVE, ClientProfile};
    let (retire_pve_frame_bridge, retire_glue_owner_defaults) = glue_bootstrap_retirements();
    let classic_combat = matches!(
        ACTIVE,
        ClientProfile::Mists
            | ClientProfile::Era
            | ClientProfile::Anniversary
            | ClientProfile::WowForever
    );
    let vanilla = matches!(ACTIVE, ClientProfile::Era | ClientProfile::Anniversary);
    let retire_map_canvas_repairs = ACTIVE.uses_native_map_canvas_pin_refresh();
    // Keep order in sync with runtime_surface_bootstrap.lua's argument destructuring.
    [
        Val::Bool(classic_combat),
        Val::Bool(ACTIVE == ClientProfile::WowForever),
        Val::Bool(vanilla),
        Val::Bool(crate::c_api::c_store_glue::enabled()),
        Val::Bool(ACTIVE.uses_retail_model()),
        Val::Bool(ACTIVE.uses_retail_model()),
        Val::Bool(retire_pve_frame_bridge),
        Val::Bool(retire_glue_owner_defaults),
        Val::Bool(retire_map_canvas_repairs),
        Val::Bool(retire_map_canvas_repairs),
        Val::Bool(ACTIVE.uses_wowless_pass_geometry()),
        secure_call,
        // The colours and texts of this client come from its own tables.
        Val::Bool(crate::client_profile::is_active_retail_12_2_0()),
    ]
}

/// Retire only in tested Glue profiles; Forever keeps its Group Finder bridge.
fn glue_bootstrap_retirements() -> (bool, bool) {
    use crate::client_profile::{ACTIVE, ClientProfile};
    let retire_pve_bridge = matches!(
        ACTIVE,
        ClientProfile::Retail | ClientProfile::Ptr | ClientProfile::Mists
    );
    let retire_glue_defaults = matches!(
        ACTIVE,
        ClientProfile::Retail
            | ClientProfile::Ptr
            | ClientProfile::WowForever
            | ClientProfile::Mists
    );
    (retire_pve_bridge, retire_glue_defaults)
}
