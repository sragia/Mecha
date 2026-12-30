//! The frame that follows the pointer after `StartMoving` or `StartSizing`.

use crate::LayoutRect;
use crate::lua_api::state::SimState;
use crate::widget::clamp_geometry::{COORDINATE_ROOT, uses_retail_clamp_producers};
use crate::widget::{AnchorPoint, Frame};

impl SimState {
    /// The pointer went `dx` to the right and `dy` down on the screen. Returns whether a frame
    /// followed it.
    pub fn move_with_pointer(&mut self, dx: f32, dy: f32) -> bool {
        let Some(id) = self.moving_frame else {
            return false;
        };
        self.ensure_layout_rects();
        if let Some((width, height)) = sizing_update(self, id, dx, dy) {
            apply_sizing(self, id, width, height);
            return true;
        }
        let Some((parent, x, y)) = moving_anchor_update(self, id, dx, dy) else {
            return false;
        };
        reanchor_moving_frame(self, id, parent, x, y);
        true
    }
}

fn moving_anchor_update(
    state: &SimState,
    id: u64,
    dx: f32,
    dy: f32,
) -> Option<(Option<u64>, f32, f32)> {
    let frame = state.widgets.get(id)?;
    if !frame.is_moving {
        return None;
    }
    let rect = frame.layout_rect?;
    let scale = frame.effective_scale.max(1e-6);
    let (parent_id, parent_x, parent_y) = moving_origin(state, frame);
    let mut left = rect.x + dx;
    let mut top = rect.y + dy;
    if frame.effective_screen_clamp() {
        left = clamp_axis_to_viewport(left, rect.width, state.screen_width);
        top = clamp_axis_to_viewport(top, rect.height, state.screen_height);
    }
    Some((
        parent_id,
        (left - parent_x) / scale,
        -(top - parent_y) / scale,
    ))
}

fn moving_origin(state: &SimState, frame: &Frame) -> (Option<u64>, f32, f32) {
    let parent_id = if uses_retail_clamp_producers() {
        Some(COORDINATE_ROOT as u64)
    } else {
        frame.parent_id
    };
    let (parent_x, parent_y) = parent_id
        .and_then(|id| state.widgets.get(id).and_then(|parent| parent.layout_rect))
        .map(|rect| (rect.x, rect.y))
        .unwrap_or((0.0, 0.0));
    (parent_id, parent_x, parent_y)
}

fn clamp_axis_to_viewport(position: f32, size: f32, viewport_size: f32) -> f32 {
    if size >= viewport_size {
        position
    } else {
        position.clamp(0.0, viewport_size - size)
    }
}

fn reanchor_moving_frame(
    state: &mut SimState,
    id: u64,
    parent_id: Option<u64>,
    x_offset: f32,
    y_offset: f32,
) {
    if !uses_retail_clamp_producers() {
        state.widgets.remove_all_anchor_dependents_for(id);
        if let Some(parent_id) = parent_id {
            state.widgets.add_anchor_dependent(parent_id, id);
        }
    }
    if let Some(frame) = state.widgets.get_mut_visual(id) {
        frame.clear_all_points();
        frame.set_point(
            AnchorPoint::TopLeft,
            parent_id.map(|id| id as usize),
            AnchorPoint::TopLeft,
            x_offset,
            y_offset,
        );
    }
    if uses_retail_clamp_producers() {
        state.widgets.reindex_anchor_dependents_for_frame(id);
    }
    state.widgets.mark_rect_dirty(id);
}

/// The new size in frame units within the resize bounds, or none if the frame is not sized.
fn sizing_update(state: &SimState, id: u64, dx: f32, dy: f32) -> Option<(f32, f32)> {
    let frame = state.widgets.get(id)?;
    if !frame.is_sizing {
        return None;
    }
    let rect = frame.layout_rect?;
    let (dw, dh) = match frame.sizing_point {
        AnchorPoint::BottomRight => (dx, dy),
        AnchorPoint::BottomLeft => (-dx, dy),
        AnchorPoint::TopRight => (dx, -dy),
        AnchorPoint::TopLeft => (-dx, -dy),
        AnchorPoint::Right => (dx, 0.0),
        AnchorPoint::Left => (-dx, 0.0),
        AnchorPoint::Bottom => (0.0, dy),
        AnchorPoint::Top => (0.0, -dy),
        AnchorPoint::Center => return None,
    };

    // The layout rect and mouse deltas are in screen units. Resize bounds
    // and Frame::set_size use frame units.
    let scale = frame.effective_scale.max(1e-6);
    let mut width = (rect.width + dw) / scale;
    let mut height = (rect.height + dh) / scale;

    let (min_width, min_height) = frame.resize_bounds_min;
    width = width.max(min_width.max(1.0));
    height = height.max(min_height.max(1.0));
    // 0 is no maximum, for each side alone.
    let (max_width, max_height) = frame.resize_bounds_max;
    if max_width > 0.0 {
        width = width.min(max_width);
    }
    if max_height > 0.0 {
        height = height.min(max_height);
    }
    Some((width, height))
}

/// Apply a new size and anchor the corner that is not dragged where it is.
fn apply_sizing(state: &mut SimState, id: u64, width: f32, height: f32) {
    let Some((sizing_point, old_rect)) = state
        .widgets
        .get(id)
        .map(|frame| (frame.sizing_point, frame.layout_rect))
    else {
        return;
    };
    if let Some(frame) = state.widgets.get_mut_visual(id) {
        frame.set_size(width, height);
    }
    let Some(old_rect) = old_rect else {
        state.widgets.mark_rect_dirty(id);
        return;
    };
    let fixed_anchor = opposite_anchor(sizing_point);
    let fixed_position = anchor_screen_position(fixed_anchor, &old_rect);
    reanchor_to_fixed_corner(state, id, fixed_anchor, fixed_position);
}

fn opposite_anchor(point: AnchorPoint) -> AnchorPoint {
    match point {
        AnchorPoint::BottomRight => AnchorPoint::TopLeft,
        AnchorPoint::BottomLeft => AnchorPoint::TopRight,
        AnchorPoint::TopRight => AnchorPoint::BottomLeft,
        AnchorPoint::TopLeft => AnchorPoint::BottomRight,
        AnchorPoint::Right => AnchorPoint::Left,
        AnchorPoint::Left => AnchorPoint::Right,
        AnchorPoint::Bottom => AnchorPoint::Top,
        AnchorPoint::Top => AnchorPoint::Bottom,
        AnchorPoint::Center => AnchorPoint::Center,
    }
}

fn anchor_screen_position(anchor: AnchorPoint, rect: &LayoutRect) -> (f32, f32) {
    let x = match anchor {
        AnchorPoint::TopLeft | AnchorPoint::Left | AnchorPoint::BottomLeft => rect.x,
        AnchorPoint::Top | AnchorPoint::Center | AnchorPoint::Bottom => rect.x + rect.width / 2.0,
        AnchorPoint::TopRight | AnchorPoint::Right | AnchorPoint::BottomRight => {
            rect.x + rect.width
        }
    };
    let y = match anchor {
        AnchorPoint::TopLeft | AnchorPoint::Top | AnchorPoint::TopRight => rect.y,
        AnchorPoint::Left | AnchorPoint::Center | AnchorPoint::Right => rect.y + rect.height / 2.0,
        AnchorPoint::BottomLeft | AnchorPoint::Bottom | AnchorPoint::BottomRight => {
            rect.y + rect.height
        }
    };
    (x, y)
}

fn reanchor_to_fixed_corner(
    state: &mut SimState,
    id: u64,
    fixed_anchor: AnchorPoint,
    (fixed_x, fixed_y): (f32, f32),
) {
    let Some(frame) = state.widgets.get(id) else {
        return;
    };
    // MEASURED (12.2.0.71601, `moved.sized`): a sized frame stays by its `TOPLEFT` on the screen's.
    if uses_retail_clamp_producers() {
        anchor_top_left_to_screen(state, id, fixed_anchor, (fixed_x, fixed_y));
        return;
    }
    let parent_id = frame.parent_id;
    let scale = frame.effective_scale.max(1e-6);
    let (parent_x, parent_y) = parent_id
        .and_then(|id| state.widgets.get(id).and_then(|parent| parent.layout_rect))
        .map(|rect| (rect.x, rect.y))
        .unwrap_or((0.0, 0.0));

    state.widgets.remove_all_anchor_dependents_for(id);
    if let Some(parent_id) = parent_id {
        state.widgets.add_anchor_dependent(parent_id, id);
    }
    if let Some(frame) = state.widgets.get_mut_visual(id) {
        frame.clear_all_points();
        frame.set_point(
            fixed_anchor,
            parent_id.map(|id| id as usize),
            AnchorPoint::TopLeft,
            (fixed_x - parent_x) / scale,
            -(fixed_y - parent_y) / scale,
        );
    }
    state.widgets.mark_rect_dirty(id);
}

/// The new size is set already; the corner or side that is not dragged stays at `fixed`.
fn anchor_top_left_to_screen(
    state: &mut SimState,
    id: u64,
    fixed_anchor: AnchorPoint,
    (fixed_x, fixed_y): (f32, f32),
) {
    let Some(frame) = state.widgets.get(id) else {
        return;
    };
    let scale = frame.effective_scale.max(1e-6);
    let size = LayoutRect {
        x: 0.0,
        y: 0.0,
        width: frame.width * scale,
        height: frame.height * scale,
    };
    let (from_left, from_top) = anchor_screen_position(fixed_anchor, &size);
    let root = Some(COORDINATE_ROOT as u64);
    let (left, top) = (fixed_x - from_left, fixed_y - from_top);
    reanchor_moving_frame(state, id, root, left / scale, -top / scale);
}

#[cfg(test)]
mod tests {
    use super::clamp_axis_to_viewport;

    #[test]
    fn oversized_frame_drag_does_not_snap_axis_to_viewport_origin() {
        let position = 84.0;
        let size = 900.0;
        let viewport_size = 768.0;

        assert_eq!(
            clamp_axis_to_viewport(position, size, viewport_size),
            position,
            "oversized frames cannot fit inside the viewport, so clamping to \
             zero would make panels jump to the top or left edge on first drag"
        );
    }
}
