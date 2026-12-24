//! The named row FontStrings (`<tooltip>TextLeftN`, `<tooltip>TextRightN`) that Lua reads.

use super::line_data::show_reused_tooltip_line;
use super::line_frames::sync_tooltip_line_frame;
use crate::client_profile::{ACTIVE, ClientProfile};
use crate::lua_api::methods::{borrow_state, borrow_state_mut};
use crate::lua_api::state::SimState;
use rilua::LuaResult;
use rilua::vm::state::LuaState;

/// The clients whose `GameTooltipTemplate.xml` declares each row hidden: a row is shown
/// only while it has text.
pub(super) fn rows_show_with_text() -> bool {
    matches!(
        ACTIVE,
        ClientProfile::Wrath
            | ClientProfile::Mists
            | ClientProfile::Era
            | ClientProfile::Anniversary
    )
}

/// Write each data row to its `TextLeftN` and `TextRightN`, and empty the rows after them,
/// when all rows were replaced at once. Retail and PTR get most of their content through the
/// vendor data handler instead, which adds each row with `AddLine`.
/// Forever clears only active rows (docs/specs/tooltip-owner-lifecycle.md).
pub(super) fn sync_replaced_rows(state: &mut LuaState, tooltip_id: u64) -> LuaResult<()> {
    let count = borrow_state(state)?
        .tooltips
        .get(&tooltip_id)
        .map_or(0, |td| td.lines.len());
    let native = ACTIVE.draws_tooltip_rows_as_font_strings();
    for index in 1..=count {
        for right in [false, true] {
            if native {
                show_reused_tooltip_line(state, tooltip_id, right, index, false)?;
            } else {
                sync_tooltip_line_frame(state, tooltip_id, right, index)?;
            }
        }
    }
    clear_unused_rows(&mut *borrow_state_mut(state)?, tooltip_id);
    Ok(())
}

/// Empty and hide the row FontStrings that the data has no text for, where they are drawn
/// or shown by their text.
pub(super) fn clear_unused_rows(sim: &mut SimState, tooltip_id: u64) {
    if !ACTIVE.draws_tooltip_rows_as_font_strings() && !rows_show_with_text() {
        return;
    }
    let Some(td) = sim.tooltips.get(&tooltip_id) else {
        return;
    };
    let left = td.left_line_ids.iter().skip(td.lines.len());
    let right = td.right_line_ids.iter().enumerate().filter(|(index, _)| {
        let line = td.lines.get(*index);
        line.is_none_or(|line| line.right_text.is_none())
    });
    let unused: Vec<u64> = left.chain(right.map(|(_, id)| id)).copied().collect();
    super::line_data::clear_cached_tooltip_line_text(sim, &unused);
    super::line_data::reset_tooltip_lines(sim, &unused);
}
