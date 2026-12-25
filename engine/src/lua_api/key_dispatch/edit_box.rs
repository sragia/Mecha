//! Keys in the focused edit box: its scripts, its text and its cursor.

use super::wrath;
use crate::Result;
use crate::client_profile::{ACTIVE, ClientProfile};
use crate::key_names::KeyChord;
use crate::lua_api::editbox_update::flush_during_input;
use crate::lua_api::env_events::fire_script_handler_state;
use crate::lua_api::methods::{borrow_state, borrow_state_mut, create_string};
use crate::lua_api::script_helpers::get_scripts_for_dispatch;
use crate::widget::Frame;
use rilua::vm::state::LuaState;
use std::ops::Range;

/// What a key types: the text of the window or, without it, the name of the key, unless the
/// key is a shortcut.
pub(super) fn typed_text(chord: &KeyChord, text: Option<&str>) -> Option<String> {
    let typed = match (text, chord.key.as_str()) {
        (Some(text), _) => text.chars().filter(|c| !c.is_control()).collect(),
        (None, _) if is_shortcut(chord) => String::new(),
        (None, "SPACE") => " ".to_string(),
        (None, key) if key.chars().count() > 1 => String::new(),
        (None, key) if chord.modifiers.shift => key.to_string(),
        (None, key) => key.to_lowercase(),
    };
    (!typed.is_empty()).then_some(typed)
}

fn is_shortcut(chord: &KeyChord) -> bool {
    let modifiers = chord.modifiers;
    modifiers.control || modifiers.alt || modifiers.meta
}

fn is_arrow(key: &str) -> bool {
    matches!(key, "LEFT" | "RIGHT" | "UP" | "DOWN")
}

/// The alt arrow mode leaves the arrows without Alt to the key bindings.
pub(super) fn wants(state: &LuaState, edit_box: u64, chord: &KeyChord) -> Result<bool> {
    let sim = borrow_state(state)?;
    let frame = sim.widgets.get(edit_box);
    let alt_arrows = frame.is_some_and(|frame| frame.editbox_alt_arrow_key_mode);
    Ok(!alt_arrows || chord.modifiers.alt || !is_arrow(&chord.key))
}

/// The keys that never leave a focused edit box, whatever its scripts answer or do with the
/// focus, and with any modifier (compared with clients, docs/specs/editbox-keys.md).
pub(super) fn keeps(chord: &KeyChord) -> bool {
    matches!(chord.key.as_str(), "ENTER" | "ESCAPE" | "TAB")
}

/// What an edit box does with a key after `OnKeyDown`: the script of the key, then the text.
pub(super) fn type_key(
    state: &mut LuaState,
    edit_box: u64,
    chord: &KeyChord,
    text: Option<&str>,
) -> Result<()> {
    let script = match chord.key.as_str() {
        "ENTER" => Some("OnEnterPressed"),
        "ESCAPE" => Some("OnEscapePressed"),
        "SPACE" => Some("OnSpacePressed"),
        "TAB" => Some("OnTabPressed"),
        _ => None,
    };
    if let Some(script) = script {
        run_script(state, edit_box, script, None)?;
    }
    // A script may have moved the focus.
    if borrow_state(state)?.focused_frame_id != Some(edit_box) {
        return Ok(());
    }
    edit(state, edit_box, chord, text)
}

fn run_script(
    state: &mut LuaState,
    edit_box: u64,
    script: &str,
    argument: Option<&str>,
) -> Result<()> {
    let argument = argument.map(|argument| create_string(state, argument));
    fire_script_handler_state(state, edit_box, script, Vec::from_iter(argument))?;
    flush_during_input(state)
}

/// Change the text or move the cursor.
pub(super) fn edit(
    state: &mut LuaState,
    edit_box: u64,
    chord: &KeyChord,
    text: Option<&str>,
) -> Result<()> {
    let key = chord.key.as_str();
    if is_arrow(key) {
        return press_arrow(state, edit_box, key);
    }
    if let Some(text) = text {
        return type_text(state, edit_box, text);
    }
    match key {
        // Modifiers change nothing for this key (docs/specs/editbox-keys.md).
        "ENTER" if breaks_lines(state, edit_box)? => insert(state, edit_box, "\n").map(|_| ()),
        _ if is_shortcut(chord) => Ok(()),
        "BACKSPACE" => delete(state, edit_box, true),
        "DELETE" => delete(state, edit_box, false),
        "HOME" => move_cursor(state, edit_box, |_, _| 0),
        "END" => move_cursor(state, edit_box, |_, end| end),
        _ => Ok(()),
    }
}

/// The new line of `ENTER` is the default of a multi line edit box. `ScrollingEditBoxMixin`
/// inserts it itself (`useDefaultEnterHandling`), as its box has an `OnEnterPressed` script.
fn breaks_lines(state: &mut LuaState, edit_box: u64) -> Result<bool> {
    let multi_line =
        (borrow_state(state)?.widgets.get(edit_box)).is_some_and(|frame| frame.editbox_multi_line);
    Ok(multi_line && get_scripts_for_dispatch(state, edit_box, "OnEnterPressed").is_empty())
}

/// The script gets the direction, not the modifiers.
fn press_arrow(state: &mut LuaState, edit_box: u64, arrow: &str) -> Result<()> {
    let is_wrath = ACTIVE == ClientProfile::Wrath;
    if !is_wrath {
        run_script(state, edit_box, "OnArrowPressed", Some(arrow))?;
    }
    match arrow {
        "LEFT" => move_cursor(state, edit_box, |cursor, _| cursor - 1),
        "RIGHT" => move_cursor(state, edit_box, |cursor, _| cursor + 1),
        _ if is_wrath => wrath::press_vertical_arrow(state, edit_box, arrow == "UP"),
        _ => Ok(()),
    }
}

/// Insert typed text and run `OnChar`. `OnTextChanged` follows at the end of the key.
///
/// A typed bar becomes two, which show one: players can't write color codes and links.
/// INFERRED: the login screen turns them back (`AccountLogin.lua`).
fn type_text(state: &mut LuaState, edit_box: u64, text: &str) -> Result<()> {
    if insert(state, edit_box, &text.replace('|', "||"))? {
        for letter in text.chars() {
            run_script(state, edit_box, "OnChar", Some(&letter.to_string()))?;
        }
    }
    Ok(())
}

/// Insert text at the cursor or in place of the selection. False: the edit box refuses it.
fn insert(state: &mut LuaState, edit_box: u64, text: &str) -> Result<bool> {
    let mut sim = borrow_state_mut(state)?;
    let frame = sim.widgets.get(edit_box);
    let Some(range) = frame.and_then(|frame| insertion_range(frame, text)) else {
        return Ok(false);
    };
    if let Some(frame) = sim.widgets.get_mut_visual(edit_box) {
        let _ = frame.take_editbox_selection();
        replace_bytes(frame, range, text);
    }
    Ok(true)
}

/// Delete the selection, or one character on the requested side of the cursor.
fn delete(state: &mut LuaState, edit_box: u64, before_cursor: bool) -> Result<()> {
    let mut sim = borrow_state_mut(state)?;
    if let Some(frame) = sim.widgets.get_mut_visual(edit_box)
        && let Some(range) = deletion_range(frame, before_cursor)
    {
        let range = byte_range(frame.text.as_deref().unwrap_or(""), range);
        replace_bytes(frame, range, "");
    }
    Ok(())
}

/// Move the cursor to where `target` says, given the cursor and the length of the text.
fn move_cursor(
    state: &mut LuaState,
    edit_box: u64,
    target: impl FnOnce(i32, i32) -> i32,
) -> Result<()> {
    if let Some(frame) = borrow_state_mut(state)?.widgets.get_mut(edit_box) {
        let end = letter_count(frame);
        frame.editbox_cursor_pos = target(frame.editbox_cursor_pos, end).clamp(0, end);
    }
    Ok(())
}

/// The part of the text that typed text replaces, unless the edit box refuses the text.
fn insertion_range(frame: &Frame, text: &str) -> Option<Range<usize>> {
    let is_number = |c: char| c.is_ascii_digit() || c == '.' || c == '-';
    if frame.editbox_numeric && !text.chars().all(is_number) {
        return None;
    }
    let selection = frame.editbox_selection().unwrap_or_else(|| {
        let cursor = frame.editbox_cursor_pos.max(0) as usize;
        cursor..cursor
    });
    let current = frame.text.as_deref().unwrap_or("");
    let range = byte_range(current, selection);
    let letters = current[..range.start].chars().count()
        + text.chars().count()
        + current[range.end..].chars().count();
    let bytes = current.len() - range.len() + text.len();
    let within_letters =
        frame.editbox_max_letters <= 0 || letters <= frame.editbox_max_letters as usize;
    let within_bytes = frame.editbox_max_bytes <= 0 || bytes <= frame.editbox_max_bytes as usize;
    (within_letters && within_bytes).then_some(range)
}

fn deletion_range(frame: &mut Frame, before_cursor: bool) -> Option<Range<usize>> {
    if let Some(range) = frame.take_editbox_selection() {
        return Some(range);
    }
    let cursor = frame.editbox_cursor_pos.max(0) as usize;
    let text = frame.text.as_deref().unwrap_or("");
    let is_two_bars = |start: usize| text.chars().skip(start).take(2).eq(['|', '|']);
    if before_cursor {
        let size = if cursor >= 2 && is_two_bars(cursor - 2) {
            2
        } else {
            1
        };
        return cursor.checked_sub(size).map(|start| start..cursor);
    }
    let size = if is_two_bars(cursor) { 2 } else { 1 };
    (cursor < text.chars().count()).then_some(cursor..cursor + size)
}

fn replace_bytes(frame: &mut Frame, range: Range<usize>, text: &str) {
    let current = frame.text.get_or_insert_with(String::new);
    let cursor = current[..range.start].chars().count() + text.chars().count();
    current.replace_range(range, text);
    frame.editbox_cursor_pos = cursor as i32;
    frame.text_stripped = frame.text.as_deref().map(crate::render::strip_wow_markup);
    frame.text_segments.clear();
    frame.mark_editbox_text_changed(Some(true));
}

/// The bytes of a range of letters.
pub(super) fn byte_range(text: &str, letters: Range<usize>) -> Range<usize> {
    let byte = |letter| {
        let mut letters = text.char_indices();
        letters.nth(letter).map_or(text.len(), |(byte, _)| byte)
    };
    byte(letters.start)..byte(letters.end)
}

fn letter_count(frame: &Frame) -> i32 {
    let text = frame.text.as_deref();
    text.map_or(0, |text| text.chars().count() as i32)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_key_types_its_text_unless_it_is_a_shortcut() {
        for (key, text, typed) in [
            ("A", Some("a"), Some("a")),
            ("A", None, Some("a")),
            ("SHIFT-A", None, Some("A")),
            ("SPACE", None, Some(" ")),
            ("ENTER", Some("\r"), None),
            ("F1", None, None),
            ("CTRL-C", None, None),
            ("ALT-L", Some("@"), Some("@")),
        ] {
            let chord = KeyChord::parse(key);
            assert_eq!(typed_text(&chord, text).as_deref(), typed, "{key}");
        }
    }
}
