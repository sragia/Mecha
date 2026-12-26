//! How far the content of a ScrollFrame reaches beyond it. The client measures it once per frame,
//! and only after something in the content has changed. See docs/specs/scroll-frames.md.

use rilua::vm::state::LuaState;
use rilua::{LuaResult, Val};

use super::slider::fire_scroll_frame_event;
use crate::lua_api::SimState;
use crate::lua_api::frame::methods::misc::bounds::{content_bounds, valid_rect};
use crate::lua_api::methods::{borrow_state, borrow_state_mut, frame_id_from_stack};

/// A smaller change does not count (3.3.5: whoa, `CSimpleScrollFrame::UpdateScrollChildRect`).
const SMALLEST_CHANGE: f64 = 0.001;

/// Measure the scroll frames whose content has changed. A hidden one waits until it shows.
pub(crate) fn tick_scroll_ranges(state: &mut LuaState) -> LuaResult<()> {
    let changed = take_visible(&mut *borrow_state_mut(state)?);
    for id in changed {
        measure(state, id)?;
    }
    Ok(())
}

/// The same for one scroll frame, before the script of its edit box scrolls to the cursor.
pub(crate) fn tick_editor_scroll_range(state: &mut LuaState, scroll: u64) -> LuaResult<()> {
    let has_changed = {
        let mut sim = borrow_state_mut(state)?;
        collect_changes(&mut sim);
        sim.pending_scroll_range_updates.remove(&scroll)
    };
    if has_changed {
        measure(state, scroll)?;
    }
    Ok(())
}

/// `ScrollFrame:UpdateScrollChildRect()` measures at once: Blizzard's `ItemTextFrame.lua` and
/// `CampaignOverview.lua` read the range on the next line.
pub(super) fn update_scroll_child_rect(state: &mut LuaState) -> LuaResult<u32> {
    let id = frame_id_from_stack(state, 1)?;
    measure(state, id)?;
    Ok(0)
}

pub(super) fn get_horizontal_scroll_range(state: &mut LuaState) -> LuaResult<u32> {
    push_range(state, |(horizontal, _)| horizontal)
}

pub(super) fn get_vertical_scroll_range(state: &mut LuaState) -> LuaResult<u32> {
    push_range(state, |(_, vertical)| vertical)
}

fn push_range(state: &mut LuaState, pick: fn((f64, f64)) -> f64) -> LuaResult<u32> {
    let id = frame_id_from_stack(state, 1)?;
    let range = {
        let sim = borrow_state(state)?;
        sim.widgets.get(id).map_or(0.0, |f| pick(f.scroll_range))
    };
    state.push(Val::Num(range));
    Ok(1)
}

fn collect_changes(sim: &mut SimState) {
    let changed = sim.widgets.take_changed_scroll_frames();
    sim.pending_scroll_range_updates.extend(changed);
}

fn take_visible(sim: &mut SimState) -> Vec<u64> {
    collect_changes(sim);
    let widgets = &sim.widgets;
    let (mut visible, hidden): (Vec<u64>, Vec<u64>) = sim
        .pending_scroll_range_updates
        .drain()
        .partition(|id| widgets.is_ancestor_visible(*id));
    sim.pending_scroll_range_updates.extend(hidden);
    visible.sort_unstable();
    visible
}

/// Without a scroll child or a place on the screen, a scroll frame keeps its range.
fn measure(state: &mut LuaState, id: u64) -> LuaResult<()> {
    let Some(range) = scroll_range(state, id)? else {
        return Ok(());
    };
    let has_changed = {
        let mut sim = borrow_state_mut(state)?;
        let Some(frame) = sim.widgets.get_mut(id) else {
            return Ok(());
        };
        let old = std::mem::replace(&mut frame.scroll_range, range);
        (range.0 - old.0).abs() >= SMALLEST_CHANGE || (range.1 - old.1).abs() >= SMALLEST_CHANGE
    };
    if has_changed {
        let arguments = [Val::Num(range.0), Val::Num(range.1)];
        fire_scroll_frame_event(state, id, "OnScrollRangeChanged", &arguments)?;
    }
    Ok(())
}

/// What of the content does not fit, in the units of the scroll frame.
fn scroll_range(state: &mut LuaState, id: u64) -> LuaResult<Option<(f64, f64)>> {
    let child_and_scale = {
        let sim = borrow_state(state)?;
        let frame = sim.widgets.get(id);
        frame.and_then(|frame| Some((frame.scroll_child_id?, frame.effective_scale.max(1e-6))))
    };
    let Some((child, scale)) = child_and_scale else {
        return Ok(None);
    };
    let Some(view) = valid_rect(state, id)? else {
        return Ok(None);
    };
    let content = content_bounds(state, child)?;
    let size = content.map_or((0.0, 0.0), |bounds| (bounds.width, bounds.height));
    let beyond = |content: f32, view: f32| f64::from((content - view).max(0.0) / scale);
    Ok(Some((
        beyond(size.0, view.width),
        beyond(size.1, view.height),
    )))
}
