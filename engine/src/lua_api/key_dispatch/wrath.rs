//! The arrows up and down: the history of a line, and the lines of a longer text.

use crate::Result;
use crate::lua_api::frame::methods::text_attribute_event::set_frame_text_value;
use crate::lua_api::methods::borrow_state_mut;
use crate::widget::editbox_editing::byte_range;
use rilua::vm::state::LuaState;
use std::ops::Range;

pub(super) fn press_vertical_arrow(
    state: &mut LuaState,
    edit_box: u64,
    backward: bool,
) -> Result<()> {
    let recalled = {
        let mut sim = borrow_state_mut(state)?;
        let Some(frame) = sim.widgets.get_mut_visual(edit_box) else {
            return Ok(());
        };
        if frame.editbox_multi_line {
            let text = frame.text.as_deref().unwrap_or_default();
            let cursor = frame.editbox_cursor_pos.max(0) as usize;
            frame.editbox_cursor_pos = line_cursor_target(text, cursor, backward) as i32;
            None
        } else {
            frame.recall_editbox_history(backward)
        }
    };
    if let Some(text) = recalled {
        set_frame_text_value(state, edit_box, Some(text), false)?;
    }
    Ok(())
}

fn adjacent_line(text: &str, current: Range<usize>, backward: bool) -> Option<Range<usize>> {
    if backward {
        let end = current.start.checked_sub(1)?;
        let start = text[..end].rfind('\n').map_or(0, |position| position + 1);
        return Some(start..end);
    }
    if current.end == text.len() {
        return None;
    }
    let start = current.end + 1;
    let end = text[start..]
        .find('\n')
        .map_or(text.len(), |position| start + position);
    Some(start..end)
}

fn line_cursor_target(text: &str, cursor: usize, backward: bool) -> usize {
    let byte = byte_range(text, cursor..cursor).start;
    let start = text[..byte].rfind('\n').map_or(0, |position| position + 1);
    let end = text[byte..]
        .find('\n')
        .map_or(text.len(), |position| byte + position);
    let column = text[start..byte].chars().count();
    let Some(target) = adjacent_line(text, start..end, backward) else {
        return cursor;
    };
    let target_byte = text[target.clone()]
        .char_indices()
        .nth(column)
        .map_or(target.end, |(offset, _)| target.start + offset);
    text[..target_byte].chars().count()
}
