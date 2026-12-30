use crate::iced_app::app::App;
use crate::iced_app::frame_collect::frame_accepts_mouse_button;
use crate::iced_app::hit_area::passes_line_test;
use crate::iced_app::mouse::{mouse_propagation_forced, mouse_wheel_handler};
use rustc_hash::FxHashSet;
use wow_ui_sim::lua_api::hyperlinks::LinkArea;

impl App {
    pub(crate) fn mouse_release_inside(&self, frame_id: u64, pos: iced::Point) -> bool {
        if !self
            .cached_hittable
            .borrow()
            .as_ref()
            .is_some_and(|grid| grid.contains(frame_id, pos))
        {
            return false;
        }
        let env = self.env.borrow();
        let state = env.state().borrow();
        target_contains_point(&state.widgets, frame_id, pos)
    }

    /// The link at a point where `mouse_frame` takes the mouse.
    pub(crate) fn link_at(&self, pos: iced::Point, mouse_frame: Option<u64>) -> Option<LinkArea> {
        self.env
            .borrow()
            .link_at(pos, mouse_frame, |widgets, text| {
                ancestor_clips_contain(widgets, text, pos)
            })
    }

    /// Hit test to find frame under cursor (uses cached rects from render pass).
    ///
    /// The highest strata and level wins. MEASURED on 12.2.0.71601
    /// (tests/conformance/client/12.2.0.71601-mousecard.txt): that is so between a parent and its
    /// child as well.
    pub(crate) fn hit_test(&self, pos: iced::Point) -> Option<u64> {
        self.apply_hit_grid_changes();
        let cache = self.cached_hittable.borrow();
        let grid = cache.as_ref()?;

        let env = self.env.borrow();
        let state = env.state().borrow();
        let topmost = grid.topmost_matching_at(pos, |id| {
            state.widgets.get(id).is_some_and(|frame| {
                frame.mouse_motion_enabled && target_contains_point(&state.widgets, id, pos)
            })
        });
        topmost.or_else(|| state.nameplate_at(pos.x, pos.y))
    }

    /// No frame that takes the mouse is here, only the world behind the UI. A frame counts even
    /// when it has no script for the mouse.
    pub(crate) fn world_at(&self, pos: iced::Point) -> bool {
        self.apply_hit_grid_changes();
        let cache = self.cached_hittable.borrow();
        let Some(grid) = cache.as_ref() else {
            return false;
        };
        let env = self.env.borrow();
        let state = env.state().borrow();
        let frame = grid.topmost_matching_at(pos, |id| {
            state.widgets.get(id).is_some_and(|frame| {
                frame.accepts_mouse() && passes_line_test(&state.widgets, frame, pos)
            })
        });
        frame.is_none() && state.nameplate_at(pos.x, pos.y).is_none()
    }

    pub(crate) fn hit_test_mouse_wheel(&self, pos: iced::Point) -> Option<u64> {
        self.apply_hit_grid_changes();
        let cache = self.cached_hittable.borrow();
        let grid = cache.as_ref()?;

        let env = self.env.borrow();
        let state = env.state().borrow();
        grid.topmost_matching_at(pos, |id| {
            let takes_wheel = state.widgets.get(id).is_some_and(|frame| {
                frame.mouse_motion_enabled
                    || frame.mouse_wheel_enabled
                    || (frame.mouse_enabled
                        && mouse_wheel_handler(&state.widgets, &env, id).is_some())
            });
            takes_wheel && target_contains_point(&state.widgets, id, pos)
        })
    }

    pub(crate) fn hit_test_mouse_button(
        &self,
        pos: iced::Point,
        button_name: &str,
        down: bool,
    ) -> Option<u64> {
        self.apply_hit_grid_changes();
        let cache = self.cached_hittable.borrow();
        let grid = cache.as_ref()?;

        let env = self.env.borrow();
        let state = env.state().borrow();
        let frame = grid.topmost_matching_at(pos, |id| {
            state.widgets.get(id).is_some_and(|frame| {
                frame_has_mouse_button_action(frame, &env, id, button_name, down)
            }) && target_contains_point(&state.widgets, id, pos)
        });
        frame.or_else(|| state.nameplate_at(pos.x, pos.y))
    }

    /// The frames that input on `top` goes on to, from the top down: always the next one below
    /// the pointer that takes it, whether related or not, as long as the one before lets it
    /// through (warcraft.wiki.gg, `SetPropagateMouseClicks` and `SetPropagateMouseMotion`).
    pub(crate) fn frames_beneath(
        &self,
        top: u64,
        pos: iced::Point,
        input: PointerInput<'_>,
    ) -> Vec<u64> {
        let cache = self.cached_hittable.borrow();
        let env = self.env.borrow();
        let mut beneath = Vec::new();
        let Some(grid) = cache.as_ref() else {
            return beneath;
        };
        let mut above = top;
        loop {
            let forced = mouse_propagation_forced(&env, above);
            let state = env.state().borrow();
            let widgets = &state.widgets;
            let goes_on = widgets.get(above).is_some_and(|frame| {
                forced
                    || match input {
                        PointerInput::Button(_) => frame.propagate_mouse_clicks,
                        PointerInput::Motion => frame.propagate_mouse_motion,
                    }
            });
            if !goes_on {
                return beneath;
            }
            let is_below = |id| grid.render_order_key(id) < grid.render_order_key(above);
            let next = grid.topmost_matching_at(pos, |id| {
                let takes_it = widgets.get(id).is_some_and(|frame| match input {
                    PointerInput::Button(name) => frame_accepts_mouse_button(frame, name),
                    PointerInput::Motion => frame.mouse_motion_enabled,
                });
                takes_it && is_below(id) && target_contains_point(widgets, id, pos)
            });
            let Some(next) = next else {
                let plate = state.nameplate_at(pos.x, pos.y);
                beneath.extend(plate.filter(|plate| *plate != top && !beneath.contains(plate)));
                return beneath;
            };
            beneath.push(next);
            above = next;
        }
    }
}

/// What `frames_beneath` asks about.
#[derive(Clone, Copy)]
pub(crate) enum PointerInput<'a> {
    Button(&'a str),
    Motion,
}

/// Whether a frame whose hit rectangle has the point in the hit grid is there to be hit.
fn target_contains_point(
    widgets: &wow_ui_sim::widget::WidgetRegistry,
    frame_id: u64,
    pos: iced::Point,
) -> bool {
    widgets
        .get(frame_id)
        .is_some_and(|frame| passes_line_test(widgets, frame, pos))
        && ancestor_clips_contain(widgets, frame_id, pos)
}

fn direct_parent_clip_contains(
    parent: &wow_ui_sim::widget::Frame,
    child_id: u64,
    pos: iced::Point,
) -> bool {
    if !parent_clips_child(parent, child_id) {
        return true;
    }
    rect_contains_screen_point(parent.layout_rect, pos)
}

fn ancestor_clips_contain(
    widgets: &wow_ui_sim::widget::WidgetRegistry,
    frame_id: u64,
    pos: iced::Point,
) -> bool {
    let mut current_id = frame_id;
    let mut seen = FxHashSet::default();
    while let Some(parent_id) = widgets.get(current_id).and_then(|frame| frame.parent_id) {
        if !seen.insert(current_id) || seen.contains(&parent_id) {
            return false;
        }
        let Some(parent) = widgets.get(parent_id) else {
            break;
        };
        if !direct_parent_clip_contains(parent, current_id, pos) {
            return false;
        }
        current_id = parent_id;
    }
    true
}

fn parent_clips_child(parent: &wow_ui_sim::widget::Frame, child_id: u64) -> bool {
    parent.clips_children
        || (matches!(
            parent.widget_type,
            wow_ui_sim::widget::WidgetType::ScrollFrame
        ) && parent.scroll_child_id == Some(child_id))
}

fn rect_contains_screen_point(rect: Option<wow_ui_sim::LayoutRect>, pos: iced::Point) -> bool {
    let Some(rect) = rect else {
        return false;
    };
    let scale = wow_ui_sim::render::texture::UI_SCALE;
    let x = rect.x * scale;
    let y = rect.y * scale;
    let w = rect.width * scale;
    let h = rect.height * scale;
    pos.x >= x && pos.x < x + w && pos.y >= y && pos.y < y + h
}

fn frame_has_mouse_button_action(
    frame: &wow_ui_sim::widget::Frame,
    env: &wow_ui_sim::lua_api::WowLuaEnv,
    frame_id: u64,
    button_name: &str,
    down: bool,
) -> bool {
    if !crate::iced_app::frame_collect::frame_accepts_mouse_button(frame, button_name) {
        return false;
    }

    if crate::iced_app::mouse::frame_click_registration_accepts_button(frame, button_name) {
        return true;
    }

    if down {
        return true;
    }

    let script = if down { "OnMouseDown" } else { "OnMouseUp" };
    crate::iced_app::frame_collect::frame_mouse_registration_matches(frame, button_name, down)
        && env.has_script_handler(frame_id, script)
}

#[cfg(test)]
mod tests {
    use super::target_contains_point;
    use wow_ui_sim::widget::{Frame, WidgetRegistry, WidgetType};

    fn register_frame(
        registry: &mut WidgetRegistry,
        widget_type: WidgetType,
        parent_id: Option<u64>,
        rect: wow_ui_sim::LayoutRect,
    ) -> u64 {
        let mut frame = Frame::new(widget_type, None, parent_id);
        frame.visible = true;
        frame.effective_alpha = 1.0;
        frame.layout_rect = Some(rect);
        let id = frame.id;
        registry.register(frame);
        if let Some(parent_id) = parent_id {
            registry.add_child(parent_id, id);
        }
        id
    }

    fn rect(x: f32, y: f32, width: f32, height: f32) -> wow_ui_sim::LayoutRect {
        wow_ui_sim::LayoutRect {
            x,
            y,
            width,
            height,
        }
    }

    #[test]
    fn scroll_child_descendant_outside_scroll_frame_is_not_visually_hittable() {
        let mut registry = WidgetRegistry::new();
        let scroll_frame = register_frame(
            &mut registry,
            WidgetType::ScrollFrame,
            None,
            rect(0.0, 0.0, 100.0, 100.0),
        );
        let scroll_child = register_frame(
            &mut registry,
            WidgetType::Frame,
            Some(scroll_frame),
            rect(0.0, 0.0, 100.0, 300.0),
        );
        let button = register_frame(
            &mut registry,
            WidgetType::Button,
            Some(scroll_child),
            rect(10.0, 150.0, 80.0, 20.0),
        );
        registry
            .get_mut_visual(scroll_frame)
            .expect("scroll frame should exist")
            .scroll_child_id = Some(scroll_child);

        assert!(
            !target_contains_point(&registry, button, iced::Point::new(20.0, 160.0)),
            "scroll-frame clipped descendants below the viewport should not be hit-test candidates"
        );
    }

    #[test]
    fn scroll_child_descendant_inside_scroll_frame_stays_visually_hittable() {
        let mut registry = WidgetRegistry::new();
        let scroll_frame = register_frame(
            &mut registry,
            WidgetType::ScrollFrame,
            None,
            rect(0.0, 0.0, 100.0, 100.0),
        );
        let scroll_child = register_frame(
            &mut registry,
            WidgetType::Frame,
            Some(scroll_frame),
            rect(0.0, 0.0, 100.0, 300.0),
        );
        let button = register_frame(
            &mut registry,
            WidgetType::Button,
            Some(scroll_child),
            rect(10.0, 50.0, 80.0, 20.0),
        );
        registry
            .get_mut_visual(scroll_frame)
            .expect("scroll frame should exist")
            .scroll_child_id = Some(scroll_child);

        assert!(
            target_contains_point(&registry, button, iced::Point::new(20.0, 60.0)),
            "scroll-frame clipped descendants inside the viewport should remain hittable"
        );
    }
}
