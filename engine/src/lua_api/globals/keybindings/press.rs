//! What a bound key does: the body of a binding file, a click on a button, a spell, an item
//! or a macro.

use super::actions;
use crate::key_names::KeyChord;
use crate::lua_api::env_events::{click_arguments, fire_script_handler_state};
use crate::lua_api::frame::methods::button_anchor_hierarchy::{button_enabled, set_button_pushed};
use crate::lua_api::frame::methods::widgets::toggle_checkbutton_for_click;
use crate::lua_api::methods::{borrow_state, call_function_state, create_string, table_get};
use crate::lua_api::script_helpers::{call_error_handler_state, call_void_function_state};
use crate::lua_api::sim_substates::{BindingBody, HeldBinding};
use rilua::Val;
use rilua::vm::state::LuaState;

/// Run a key of the simulator itself, unless the game has a binding for it.
pub(crate) fn press_simulator_key(state: &mut LuaState, chord: &KeyChord) -> crate::Result<bool> {
    let chord = chord.name();
    let bound = {
        let bindings = &borrow_state(state)?.keybindings;
        bindings.effective_action(&chord, None).is_some()
    };
    if bound {
        return Ok(false);
    }
    let command = actions::simulator_command(state, &chord);
    if let Some(command) = command {
        actions::run(state, command);
    }
    Ok(command.is_some())
}

/// Run the command of a key. The release of the key runs what comes back.
pub(crate) fn press_chord(
    state: &mut LuaState,
    chord: &KeyChord,
) -> crate::Result<Option<HeldBinding>> {
    let command = {
        let bindings = &borrow_state(state)?.keybindings;
        let command = bindings.triggered_action(&chord.name(), None);
        command.map(str::to_string)
    };
    command.map_or(Ok(None), |command| press(state, &command))
}

fn press(state: &mut LuaState, command: &str) -> crate::Result<Option<HeldBinding>> {
    if let Some((kind, target)) = command.split_once(' ') {
        match kind {
            "CLICK" => return press_button(state, target),
            "SPELL" => call_global(state, &["CastSpellByName"], target),
            "ITEM" => call_global(state, &["C_Item", "UseItemByName"], target),
            "MACRO" => call_global(state, &["RunMacro"], target),
            _ => (),
        }
        return Ok(None);
    }
    let body = (borrow_state(state)?.keybindings.bodies.get(command)).cloned();
    let Some(body) = body else {
        actions::run(state, command);
        return Ok(None);
    };
    execute_binding_body(state, &body, "down");
    Ok(body.run_on_up.then_some(HeldBinding::Body(body)))
}

pub(crate) fn release(state: &mut LuaState, held: &HeldBinding) -> crate::Result<()> {
    match held {
        HeldBinding::Body(body) => execute_binding_body(state, body, "up"),
        HeldBinding::Click { frame, button } => {
            set_button_pushed(state, *frame, false)?;
            click(state, *frame, button, false)?;
        }
    }
    Ok(())
}

/// The body of a binding is a function of the key state, `down` or `up` (wowless,
/// `xmleval.lua`).
pub(crate) fn execute_binding_body(state: &mut LuaState, body: &BindingBody, key_state: &str) {
    let key_state = create_string(state, key_state);
    if let Err(error) = call_void_function_state(state, body.function, &[key_state]) {
        call_error_handler_state(state, &error);
    }
}

/// `CLICK <frame name>:<mouse button>`: a hidden button works, a disabled one does not.
/// INFERRED: the button looks pushed while the key is down.
fn press_button(state: &mut LuaState, target: &str) -> crate::Result<Option<HeldBinding>> {
    let (name, button) = target.rsplit_once(':').unwrap_or((target, "LeftButton"));
    let frame = {
        let sim = borrow_state(state)?;
        let id = sim.widgets.get_id_by_name(name);
        id.filter(|id| (sim.widgets.get(*id)).is_some_and(|frame| frame.is_button()))
    };
    let Some(frame) = frame else {
        return Ok(None);
    };
    set_button_pushed(state, frame, true)?;
    click(state, frame, button, true)?;
    let button = button.to_string();
    Ok(Some(HeldBinding::Click { frame, button }))
}

/// Click a button if it is enabled and registered for this edge of the key.
fn click(state: &mut LuaState, frame: u64, button: &str, down: bool) -> crate::Result<()> {
    let accepted = (borrow_state(state)?.widgets.get(frame))
        .is_some_and(|frame| button_enabled(frame) && frame.takes_click(button, down));
    if !accepted {
        return Ok(());
    }
    toggle_checkbutton_for_click(state, frame)?;
    for script in ["PreClick", "OnClick", "PostClick"] {
        let button = create_string(state, button);
        let arguments = click_arguments(button, down, true);
        fire_script_handler_state(state, frame, script, arguments)?;
    }
    Ok(())
}

/// Call a client function by its global name with one string.
fn call_global(state: &mut LuaState, path: &[&str], argument: &str) {
    let globals = Val::Table(state.global);
    let function = path.iter().fold(globals, |table, name| match table {
        Val::Table(_) => table_get(state, table, name),
        _ => Val::Nil,
    });
    if !matches!(function, Val::Function(_)) {
        return;
    }
    let argument = create_string(state, argument);
    if let Err(error) = call_function_state(state, function, &[argument]) {
        call_error_handler_state(state, &error.to_string());
    }
}
