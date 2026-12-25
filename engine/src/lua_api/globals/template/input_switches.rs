//! The input that an XML element switches on or off for its frame.

use crate::client_profile::ACTIVE;
use crate::loader::helpers::script_clears_handler;
use crate::lua_api::SimState;
use crate::widget::{Frame, ScriptInput};
use crate::xml::FrameXml;

/// Apply the input attributes of one element, then its scripts, which switch on what they
/// listen to: `enableMouse="false"` has no effect beside an `OnEnter`
/// (Blizzard_NamePlateAuras.lua: "Registering OnEnter re-enables clicks, so this has to be
/// set in lua"). `autoEnableInput="false"` keeps a script from it.
pub(super) fn apply_input_switches(sim: &mut SimState, frame_id: u64, element: &FrameXml) {
    let Some(frame) = sim.widgets.get_mut(frame_id) else {
        return;
    };
    let took_input = frame.has_hit_grid_input();
    apply_attributes(frame, element);
    apply_scripts(frame, element);
    if frame.has_hit_grid_input() != took_input {
        sim.queue_hit_grid_eligibility_change(frame_id);
    }
}

fn apply_attributes(frame: &mut Frame, element: &FrameXml) {
    if let Some(enabled) = element.enable_mouse {
        frame.set_mouse_enabled(enabled);
    }
    if let Some(enabled) = element.enable_mouse_clicks {
        frame.mouse_enabled = enabled;
    }
    if let Some(enabled) = element.enable_mouse_motion {
        frame.mouse_motion_enabled = enabled;
    }
    if let Some(enabled) = element.enable_mouse_wheel {
        frame.mouse_wheel_enabled = enabled;
    }
    if let Some(enabled) = element.enable_keyboard {
        frame.keyboard_enabled = enabled;
    }
}

/// Older clients: only the wheel is known to follow its script.
fn apply_scripts(frame: &mut Frame, element: &FrameXml) {
    for scripts in element.script_blocks() {
        scripts.for_each(|name, script| {
            let input = ScriptInput::of(name)
                .filter(|input| ACTIVE.shares_retail_12_api() || *input == ScriptInput::MouseWheel);
            if let Some(input) = input
                && script.auto_enable_input != Some(false)
                && !script_clears_handler(script)
            {
                frame.enable_input_of(input);
            }
        });
    }
}
