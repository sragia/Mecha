//! What a bound key does: the body of a binding file, a click on a button, a spell, an item
//! or a macro.

use super::{actions, named_actions};
use crate::key_names::KeyChord;
use crate::lua_api::env_events::{click_arguments, fire_script_handler_state};
use crate::lua_api::frame::methods::button_anchor_hierarchy::{button_enabled, set_button_pushed};
use crate::lua_api::frame::methods::widgets::toggle_checkbutton_for_click;
use crate::lua_api::methods::{borrow_state, create_string};
use crate::lua_api::script_helpers::run_script_state;
use crate::lua_api::sim_substates::{BindingBody, HeldBinding};
use crate::widget::{frame_is_button, frame_key_click_registration_matches};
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
    if let Some(target) = command.strip_prefix("CLICK ") {
        return press_button(state, target);
    }
    if named_actions::is_named_action(command) {
        return Ok(Some(HeldBinding::Named(command.to_string())));
    }
    let body = (borrow_state(state)?.keybindings.bodies.get(command)).cloned();
    let Some(body) = body else {
        actions::run(state, command);
        return Ok(None);
    };
    execute_binding_body(state, &body, "down");
    Ok(body.run_on_up.then_some(HeldBinding::Body(body)))
}

/// The release runs what the press chose, also if the key has another binding by now.
pub(crate) fn release(state: &mut LuaState, held: &HeldBinding) -> crate::Result<()> {
    match held {
        HeldBinding::Body(body) => execute_binding_body(state, body, "up"),
        HeldBinding::Named(command) => named_actions::run_named_action(state, command),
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
    run_script_state(state, body.function, &[key_state]);
}

/// `CLICK <frame name>:<mouse button>`: a hidden button works, a disabled one does not. Nothing
/// happens if the command names no button, or has no `:`, which no name can have
/// (`RestrictedFrames.lua:553`). INFERRED: the button looks pushed while the key is down.
fn press_button(state: &mut LuaState, target: &str) -> crate::Result<Option<HeldBinding>> {
    let Some((name, button)) = target.split_once(':') else {
        return Ok(None);
    };
    let frame = {
        let sim = borrow_state(state)?;
        let id = sim.widgets.get_id_by_name(name);
        id.filter(|id| sim.widgets.get(*id).is_some_and(frame_is_button))
    };
    let Some(frame) = frame else {
        return Ok(None);
    };
    set_button_pushed(state, frame, true)?;
    click(state, frame, button, true)?;
    let button = button.to_string();
    Ok(Some(HeldBinding::Click { frame, button }))
}

/// Click a button if it is enabled and registered for this edge of the key. Unlike the mouse, a
/// key does not need the registration of its own mouse button (docs/specs/click-binding-dispatch.md).
fn click(state: &mut LuaState, frame: u64, button: &str, down: bool) -> crate::Result<()> {
    let accepted = (borrow_state(state)?.widgets.get(frame)).is_some_and(|frame| {
        button_enabled(frame) && frame_key_click_registration_matches(frame, down)
    });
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
