//! Rilua A_Admin handlers — Events, Output, Debug toggles.
//!
//! Extracted from rilua_admin_world.rs per the 750-line file cap and to keep
//! each sub-module focused on a single concern. The parent entry
//! point in admin.rs imports these as pub(super) and weaves
//! them into the A_Admin TableBuilder chain.

use crate::lua_api::globals::state_backed_queries::dispatch_event_now;
use crate::lua_api::methods::borrow_state_mut;
use crate::lua_bridge::{FromStack, stack_val};
use rilua::vm::state::LuaState;
use rilua::{LuaResult, Val, runtime_error};
use std::io::Write;

// ── Events ────────────────────────────────────────────────────────────────────

pub(super) fn fire_event_admin(state: &mut LuaState) -> LuaResult<u32> {
    let event_name = String::from_stack(state, 1)?;
    let nargs = state.top as i32 - state.base as i32;
    let mut event_args = Vec::new();
    for i in 2..=nargs {
        event_args.push(stack_val(state, i));
    }
    #[cfg(feature = "client-wowforever")]
    if event_name == "CONFIRM_TALENT_WIPE" {
        super::real::talent_wipe::stage_offer(state, &event_args)?;
    }
    if event_name == "COMBAT_TEXT_UPDATE" {
        crate::c_api::c_combat_text::dispatch_supplied_event(state, &event_args)?;
    } else {
        dispatch_event_now(state, &event_name, &event_args)?;
        // VERIFIED (R88h246): START and STOP notify before changing the row.
        // PAUSE forwards its payload but does not change the progress record.
        #[cfg(feature = "client-wowforever")]
        super::instance_info::apply_supplied_mirror_event(state, &event_name)?;
    }
    Ok(0)
}

// ── Output ────────────────────────────────────────────────────────────────────

/// `A_Admin.WriteLine(text)`: write a line for the program that has started Mecha. Addons have
/// no `io` library, and the chat takes what `print` writes.
pub(super) fn write_line(state: &mut LuaState) -> LuaResult<u32> {
    let Val::Str(text) = stack_val(state, 1) else {
        return Err(runtime_error("A_Admin.WriteLine(text)"));
    };
    let text = state.gc.string_arena.get(text);
    let mut line = text.map(|text| text.data().to_vec()).unwrap_or_default();
    line.push(b'\n');
    let mut output = std::io::stdout().lock();
    // The program may have stopped listening.
    let _ = output.write_all(&line).and_then(|()| output.flush());
    Ok(0)
}

// ── Display ───────────────────────────────────────────────────────────────────

/// `ok, message = A_Admin.SetWorldBackground(path)`: show a png or jpg where the game
/// shows the world, plain black for "black", or the simulator's marble for nil. An
/// unreadable file changes nothing.
#[cfg(feature = "gui")]
pub(super) fn set_world_background(state: &mut LuaState) -> LuaResult<u32> {
    use crate::render::world_background::WorldBackground;

    let background = match Option::<String>::from_stack(state, 1)? {
        None => None,
        Some(path) => match WorldBackground::load(std::path::Path::new(&path)) {
            Ok(background) => Some(std::sync::Arc::new(background)),
            Err(message) => {
                let message = crate::lua_api::methods::create_string(state, &message);
                state.push(Val::Bool(false));
                state.push(message);
                return Ok(2);
            }
        },
    };
    let mut sim = borrow_state_mut(state)?;
    sim.world_background = background;
    // The marble that is drawn without a picture comes or goes as well.
    sim.widgets.mark_all_visual_dirty();
    drop(sim);
    state.push(Val::Bool(true));
    Ok(1)
}

// ── Debug toggles ─────────────────────────────────────────────────────────────

pub(super) fn toggle_debug_borders(state: &mut LuaState) -> LuaResult<u32> {
    let mut st = borrow_state_mut(state)?;
    st.debug_borders = !st.debug_borders;
    st.invalidate_strata_buckets();
    let result = st.debug_borders;
    drop(st);
    state.push(Val::Bool(result));
    Ok(1)
}

pub(super) fn toggle_debug_anchors(state: &mut LuaState) -> LuaResult<u32> {
    let mut st = borrow_state_mut(state)?;
    st.debug_anchors = !st.debug_anchors;
    st.invalidate_strata_buckets();
    let result = st.debug_anchors;
    drop(st);
    state.push(Val::Bool(result));
    Ok(1)
}
