use crate::client_profile::ACTIVE;
use crate::lua_api::methods::borrow_state_mut;
use crate::widget::ScriptInput;
use rilua::LuaResult;
use rilua::vm::state::LuaState;

/// `SetScript` switches on the input of its script. `KeybindListener`
/// (Blizzard_Keybindings.lua) and ScrollUtil.lua rely on it for the keyboard and the wheel.
/// Older clients: only known for the mouse.
pub(super) fn enable_input_of_script(
    state: &LuaState,
    frame_id: u64,
    script: &str,
) -> LuaResult<()> {
    let input = ScriptInput::of(script)
        .filter(|input| ACTIVE.shares_retail_12_api() || *input == ScriptInput::Mouse);
    let Some(input) = input else {
        return Ok(());
    };
    let mut sim = borrow_state_mut(state)?;
    let Some(frame) = sim.widgets.get_mut(frame_id) else {
        return Ok(());
    };
    let took_input = frame.has_hit_grid_input();
    frame.enable_input_of(input);
    if frame.has_hit_grid_input() != took_input {
        sim.queue_hit_grid_eligibility_change(frame_id);
    }
    Ok(())
}
