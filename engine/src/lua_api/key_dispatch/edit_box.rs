//! Keys in the focused edit box: its scripts, its text and its cursor.

mod clipboard;

use crate::Result;
use crate::client_profile::{ACTIVE, ClientProfile};
use crate::key_names::KeyChord;
use crate::lua_api::editbox_update::{flush_during_input, flush_edit_box};
use crate::lua_api::env_events::fire_script_handler_state;
use crate::lua_api::frame::methods::text_attribute_event::set_frame_text_value;
use crate::lua_api::methods::{borrow_state, borrow_state_mut, create_string};
use crate::lua_api::script_helpers::get_scripts_for_dispatch;
use crate::widget::Frame;
use rilua::vm::state::LuaState;
use sim_render::cursor_stops::{cursor_stops, neighbor, neighbor_word};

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
        return press_arrow(state, edit_box, chord);
    }
    if let Some(text) = text {
        let mut letters = text.chars();
        return letters.try_for_each(|letter| type_letter(state, edit_box, letter));
    }
    let (shift, command) = (chord.modifiers.shift, is_command(chord));
    match key {
        // Modifiers change nothing for this key (docs/specs/editbox-keys.md).
        "ENTER" if breaks_lines(state, edit_box)? => type_letter(state, edit_box, '\n'),
        "A" if command => change(state, edit_box, |frame| {
            frame.move_editbox_cursor(0, false);
            frame.move_editbox_cursor(frame.editbox_text().chars().count(), true);
        }),
        "C" | "INSERT" if command => copy(state, edit_box),
        _ if pastes(chord) => clipboard::paste(state, edit_box),
        "X" if command => cut(state, edit_box, chord),
        "DELETE" if shift => cut(state, edit_box, chord),
        "BACKSPACE" => delete(state, edit_box, chord, true),
        "DELETE" => delete(state, edit_box, chord, false),
        "HOME" | "END" if chord.modifiers.control => move_cursor(state, edit_box, chord, |frame| {
            if key == "HOME" {
                0
            } else {
                frame.editbox_text().chars().count()
            }
        }),
        "HOME" | "END" => {
            flush_edit_box(state, edit_box)?;
            move_cursor(state, edit_box, chord, |frame| {
                frame.editbox_line_edge(key == "HOME")
            })
        }
        _ => Ok(()),
    }
}

pub(super) fn pastes(chord: &KeyChord) -> bool {
    match chord.key.as_str() {
        "V" => is_command(chord),
        "INSERT" => chord.modifiers.shift,
        _ => false,
    }
}

/// INFERRED: the client on a Mac takes Cmd for these keys as well, as other programs do.
fn is_command(chord: &KeyChord) -> bool {
    chord.modifiers.control || chord.modifiers.meta
}

/// The new line of `ENTER` is the default of a multi line edit box. `ScrollingEditBoxMixin`
/// inserts it itself (`useDefaultEnterHandling`), as its box has an `OnEnterPressed` script.
fn breaks_lines(state: &mut LuaState, edit_box: u64) -> Result<bool> {
    // A box that blocks text of Lua gets no newline (docs/specs/editbox-keys.md).
    let multi_line = (borrow_state(state)?.widgets.get(edit_box))
        .is_some_and(|frame| frame.editbox_multi_line && !frame.editbox_rejects_lua_text());
    Ok(multi_line && get_scripts_for_dispatch(state, edit_box, "OnEnterPressed").is_empty())
}

/// The script gets the direction, not the modifiers.
fn press_arrow(state: &mut LuaState, edit_box: u64, chord: &KeyChord) -> Result<()> {
    let arrow = chord.key.as_str();
    if ACTIVE != ClientProfile::Wrath {
        run_script(state, edit_box, "OnArrowPressed", Some(arrow))?;
    }
    if matches!(arrow, "UP" | "DOWN") {
        return press_vertical_arrow(state, edit_box, chord);
    }
    move_cursor(state, edit_box, chord, |frame| {
        next_place(frame, chord, arrow == "LEFT")
    })
}

/// The arrows up and down go through the lines of a longer text and, where there is only one,
/// through the history.
fn press_vertical_arrow(state: &mut LuaState, edit_box: u64, chord: &KeyChord) -> Result<()> {
    let above = chord.key == "UP";
    let multi_line = {
        let sim = borrow_state(state)?;
        (sim.widgets.get(edit_box)).is_some_and(|frame| frame.editbox_multi_line)
    };
    if multi_line {
        flush_edit_box(state, edit_box)?;
        return move_cursor(state, edit_box, chord, |frame| {
            frame.editbox_letter_in_next_line(above)
        });
    }
    let recalled = {
        let mut sim = borrow_state_mut(state)?;
        let frame = sim.widgets.get_mut_visual(edit_box);
        frame.and_then(|frame| frame.recall_editbox_history(above))
    };
    if let Some(text) = recalled {
        set_frame_text_value(state, edit_box, Some(text), false)?;
    }
    Ok(())
}

/// Type a letter, as the client 3.3.5 does (whoa, `CSimpleEditBox::Insert`). `OnTextChanged`
/// follows at the end of the key.
fn type_letter(state: &mut LuaState, edit_box: u64, letter: char) -> Result<()> {
    let typed = {
        let mut sim = borrow_state_mut(state)?;
        let frame = sim.widgets.get_mut_visual(edit_box);
        frame.and_then(|frame| {
            let typed = typed_by(frame, letter)?;
            let is_typed = frame.insert_into_editbox(&typed, Some(true));
            is_typed.then_some(typed)
        })
    };
    let Some(typed) = typed else {
        return Ok(());
    };
    // The script gets every letter, also one that a limit has cut off again.
    run_script(state, edit_box, "OnChar", Some(&typed))?;
    if letter == ' ' {
        run_script(state, edit_box, "OnSpacePressed", None)?;
    }
    Ok(())
}

/// What a letter becomes in an edit box. A typed bar becomes two, which show one: players
/// can't write color codes and links. INFERRED: the login screen turns them back
/// (`AccountLogin.lua`).
fn typed_by(frame: &Frame, letter: char) -> Option<String> {
    if frame.editbox_read_only {
        return None;
    }
    match letter {
        '|' => Some("||".to_string()),
        '\t' => Some("    ".to_string()),
        '\n' if frame.editbox_multi_line => Some(letter.to_string()),
        _ => (!letter.is_control()).then(|| letter.to_string()),
    }
}

fn copy(state: &mut LuaState, edit_box: u64) -> Result<()> {
    let mut sim = borrow_state_mut(state)?;
    let frame = sim.widgets.get(edit_box);
    if let Some(text) = frame.and_then(Frame::selected_editbox_text) {
        sim.clipboard.copy(text);
    }
    Ok(())
}

fn cut(state: &mut LuaState, edit_box: u64, chord: &KeyChord) -> Result<()> {
    copy(state, edit_box)?;
    let selects = {
        let sim = borrow_state(state)?;
        let frame = sim.widgets.get(edit_box);
        frame.is_some_and(|frame| frame.editbox_selection().is_some())
    };
    if selects {
        delete(state, edit_box, chord, true)?;
    }
    Ok(())
}

/// Delete the selection, or the letter or word on one side of the cursor.
fn delete(state: &mut LuaState, edit_box: u64, chord: &KeyChord, before: bool) -> Result<()> {
    change(state, edit_box, |frame| {
        if frame.editbox_read_only {
            return;
        }
        let letters = frame.take_editbox_selection().unwrap_or_else(|| {
            let (cursor, end) = (frame.editbox_cursor(), next_place(frame, chord, before));
            cursor.min(end)..cursor.max(end)
        });
        frame.delete_from_editbox(letters, Some(true));
    })
}

/// Move the cursor to a place. `SHIFT` selects what it passes.
fn move_cursor(
    state: &mut LuaState,
    edit_box: u64,
    chord: &KeyChord,
    place: impl FnOnce(&Frame) -> usize,
) -> Result<()> {
    change(state, edit_box, |frame| {
        let place = place(frame);
        frame.move_editbox_cursor(place, chord.modifiers.shift);
    })
}

fn change(state: &mut LuaState, edit_box: u64, change: impl FnOnce(&mut Frame)) -> Result<()> {
    if let Some(frame) = borrow_state_mut(state)?.widgets.get_mut_visual(edit_box) {
        change(frame);
    }
    Ok(())
}

/// The next place for the cursor on one side of it, with `CTRL` a word away.
fn next_place(frame: &Frame, chord: &KeyChord, before: bool) -> usize {
    let stops = cursor_stops(frame.editbox_text());
    let next = if chord.modifiers.control {
        neighbor_word
    } else {
        neighbor
    };
    next(&stops, frame.editbox_cursor(), before)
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
