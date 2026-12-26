//! The child of a ScrollFrame and its place. See docs/specs/scroll-frames.md.

use crate::lua_api::frame::methods::methods_hierarchy::reparent_widget;
use crate::widget::{AnchorPoint, anchor_at};

pub(crate) fn assign_scroll_child(
    state: &mut crate::lua_api::SimState,
    parent_id: u64,
    child_id: u64,
    should_reparent: bool,
) {
    let old_child = state.widgets.get(parent_id).and_then(|f| f.scroll_child_id);
    if old_child != Some(child_id) {
        clear_scroll_child(state, parent_id);
        state.invalidate_strata_buckets();
    }
    if let Some(frame) = state.widgets.get_mut_visual(parent_id) {
        frame.scroll_child_id = Some(child_id);
    }
    if should_reparent {
        reparent_widget(&mut state.widgets, child_id, Some(parent_id));
    }
    place_scroll_child(state, parent_id);
    state.pending_scroll_range_updates.insert(parent_id);
    state.visible_on_update_cache = None;
    state.invalidate_layout(child_id);
}

pub(crate) fn clear_scroll_child(state: &mut crate::lua_api::SimState, parent_id: u64) {
    let old_child = state.widgets.get(parent_id).and_then(|f| f.scroll_child_id);
    if let Some(frame) = state.widgets.get_mut_visual(parent_id) {
        frame.scroll_child_id = None;
    }
    if let Some(child_id) = old_child {
        state.invalidate_strata_buckets();
        reparent_widget(&mut state.widgets, child_id, None);
        state.invalidate_layout(child_id);
        state.visible_on_update_cache = None;
    }
}

/// The scroll frame decides where its child is, whatever points the child had: MEASURED on Retail
/// for `SetScrollChild` (wowless, `addon/Wowless/uiobjects.lua`). Every new offset does it again
/// (3.3.5: whoa, `CSimpleScrollFrame::UpdateScrollChild`).
pub(crate) fn place_scroll_child(state: &mut crate::lua_api::SimState, scroll_frame: u64) {
    let Some(frame) = state.widgets.get(scroll_frame) else {
        return;
    };
    let Some(child) = frame.scroll_child_id else {
        return;
    };
    let offset = (
        0.0 - frame.scroll_horizontal as f32,
        frame.scroll_vertical as f32,
    );
    let is_secret = frame.secret_scroll_horizontal || frame.secret_scroll_vertical;
    if state.widgets.would_create_anchor_cycle(child, scroll_frame) {
        return;
    }
    let point = AnchorPoint::TopLeft;
    let anchor = anchor_at(point, scroll_frame, offset);
    state.widgets.replace_anchors(child, Some(anchor));
    if is_secret && let Some(child) = state.widgets.get_mut(child) {
        child.secret_anchor_points.push(point);
    }
}
