//! Pasting into an edit box.

use super::{fire_script_handler_state, flush_during_input, run_script, type_letter, typed_by};
use crate::Result;
use crate::lua_api::methods::{borrow_state, borrow_state_mut, create_string};
use crate::lua_api::script_helpers::get_scripts_for_dispatch;
use rilua::vm::state::LuaState;

/// The client pastes letter by letter, which takes it seconds for long texts. From this number
/// of letters on, the text goes in at once and the scripts hear of its letters after that.
const LONG_PASTE: usize = 1000;

/// Paste what is in the clipboard.
pub(super) fn paste(state: &mut LuaState, edit_box: u64) -> Result<()> {
    let text = {
        let sim = borrow_state(state)?;
        let frame = sim.widgets.get(edit_box);
        let text = sim.clipboard.last_text.clone();
        text.filter(|_| frame.is_some_and(|frame| !frame.editbox_security_disable_paste))
    };
    let text = text.unwrap_or_default();
    if text.chars().nth(LONG_PASTE).is_some() {
        return paste_at_once(state, edit_box, &text);
    }
    let mut letters = text.chars();
    letters.try_for_each(|letter| type_letter(state, edit_box, letter))
}

fn paste_at_once(state: &mut LuaState, edit_box: u64, text: &str) -> Result<()> {
    let typed = {
        let mut sim = borrow_state_mut(state)?;
        let Some(frame) = sim.widgets.get_mut_visual(edit_box) else {
            return Ok(());
        };
        let letters = text.chars();
        let letters = letters.filter(|letter| frame.takes_editbox_letter(*letter));
        let typed: Vec<_> = letters
            .filter_map(|letter| typed_by(frame, letter))
            .collect();
        if typed.is_empty() || !frame.insert_into_editbox(&typed.concat(), Some(true)) {
            return Ok(());
        }
        typed
    };
    if !get_scripts_for_dispatch(state, edit_box, "OnChar").is_empty() {
        for letter in &typed {
            let letter = create_string(state, letter);
            fire_script_handler_state(state, edit_box, "OnChar", vec![letter])?;
        }
        flush_during_input(state)?;
    }
    if typed.iter().any(|letter| letter == " ") {
        run_script(state, edit_box, "OnSpacePressed", None)?;
    }
    Ok(())
}
