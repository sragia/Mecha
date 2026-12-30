use crate::iced_app::app::App;
use crate::iced_app::frame_collect::frame_accepts_mouse_button;
use crate::iced_app::hit_area::{line_contains, passes_line_test};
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
        state
            .widgets
            .get(frame_id)
            .is_some_and(|frame| passes_line_test(&state.widgets, frame, pos))
            && ancestor_clips_contain(&state.widgets, frame_id, pos)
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
    /// After finding the topmost frame at the cursor position (highest strata/level),
    /// drills down through child frames to find the deepest mouse-enabled descendant.
    /// This matches WoW behavior where child frames always receive clicks over parents,
    /// regardless of the parent's frame level. Descent walks through any visible child
    /// whose visual rect contains the point — even non-mouse-enabled containers — so
    /// hittable descendants of a transparent panning/scroll container are still reachable.
    pub(crate) fn hit_test(&self, pos: iced::Point) -> Option<u64> {
        self.apply_hit_grid_changes();
        let cache = self.cached_hittable.borrow();
        let grid = cache.as_ref()?;

        let env = self.env.borrow();
        let state = env.state().borrow();
        let topmost = grid.topmost_matching_at(pos, |id| {
            state.widgets.get(id).is_some_and(|frame| {
                frame.accepts_mouse() && passes_line_test(&state.widgets, frame, pos)
            })
        });
        match topmost {
            Some(id) => deepest_hover_target_through_visible_children(&state.widgets, id, pos),
            None => state.nameplate_at(pos.x, pos.y),
        }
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
        grid.topmost_target_at(pos, |id| {
            let takes_input = (state.widgets.get(id))
                .is_some_and(|frame| frame.accepts_mouse() || frame.mouse_wheel_enabled);
            if !takes_input || !target_contains_point(&state.widgets, id, pos) {
                return None;
            }
            deepest_target_through_visible_children(&state.widgets, id, pos, |frame, id| {
                frame.mouse_motion_enabled
                    || frame.mouse_wheel_enabled
                    || (frame.mouse_enabled
                        && mouse_wheel_handler(&state.widgets, &env, id).is_some())
            })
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
        let frame = grid.topmost_target_at(pos, |id| {
            if !state
                .widgets
                .get(id)
                .is_some_and(|frame| frame.accepts_mouse())
            {
                return None;
            }
            deepest_click_target_through_visible_children(
                &state.widgets,
                &env,
                id,
                pos,
                button_name,
                down,
            )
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
            // A hit test prefers a child to its parent, whatever their levels are.
            let is_below = |id| {
                id != top
                    && !beneath.contains(&id)
                    && (grid.render_order_key(id) < grid.render_order_key(above)
                        || is_ancestor(widgets, id, above))
            };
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

fn is_ancestor(widgets: &wow_ui_sim::widget::WidgetRegistry, id: u64, of: u64) -> bool {
    let parent = |id: &u64| widgets.get(*id)?.parent_id;
    std::iter::successors(parent(&of), parent).any(|ancestor| ancestor == id)
}

/// What `frames_beneath` asks about.
#[derive(Clone, Copy)]
pub(crate) enum PointerInput<'a> {
    Button(&'a str),
    Motion,
}

fn deepest_hover_target_through_visible_children(
    widgets: &wow_ui_sim::widget::WidgetRegistry,
    frame_id: u64,
    pos: iced::Point,
) -> Option<u64> {
    deepest_target_through_visible_children(widgets, frame_id, pos, |frame, _| {
        frame.mouse_motion_enabled
    })
}

fn deepest_click_target_through_visible_children(
    widgets: &wow_ui_sim::widget::WidgetRegistry,
    env: &wow_ui_sim::lua_api::WowLuaEnv,
    frame_id: u64,
    pos: iced::Point,
    button_name: &str,
    down: bool,
) -> Option<u64> {
    deepest_target_through_visible_children(widgets, frame_id, pos, |frame, id| {
        frame_has_mouse_button_action(frame, env, id, button_name, down)
    })
}

fn deepest_target_through_visible_children(
    widgets: &wow_ui_sim::widget::WidgetRegistry,
    frame_id: u64,
    pos: iced::Point,
    accepts_frame: impl Fn(&wow_ui_sim::widget::Frame, u64) -> bool,
) -> Option<u64> {
    let mut stack = vec![HitVisit::Enter(frame_id)];
    let mut seen = FxHashSet::default();

    while let Some(visit) = stack.pop() {
        match visit {
            HitVisit::Enter(current_id) => {
                if !seen.insert(current_id) {
                    continue;
                }
                let Some(frame) = widgets.get(current_id) else {
                    continue;
                };
                stack.push(HitVisit::Check(current_id));
                let mut child_ids = visible_descendants_at_point_by_z_order(widgets, frame, pos);
                while let Some(child_id) = child_ids.pop() {
                    stack.push(HitVisit::Enter(child_id));
                }
            }
            HitVisit::Check(current_id) => {
                let Some(frame) = widgets.get(current_id) else {
                    continue;
                };
                if target_contains_point(widgets, current_id, pos)
                    && accepts_frame(frame, current_id)
                {
                    return Some(current_id);
                }
            }
        }
    }

    None
}

enum HitVisit {
    Enter(u64),
    Check(u64),
}

fn target_contains_point(
    widgets: &wow_ui_sim::widget::WidgetRegistry,
    frame_id: u64,
    pos: iced::Point,
) -> bool {
    widgets
        .get(frame_id)
        .is_some_and(|frame| frame_visually_contains(widgets, frame_id, frame, pos))
}

fn visible_descendants_at_point_by_z_order(
    widgets: &wow_ui_sim::widget::WidgetRegistry,
    frame: &wow_ui_sim::widget::Frame,
    pos: iced::Point,
) -> Vec<u64> {
    let mut child_ids: Vec<_> = frame
        .children
        .iter()
        .copied()
        .filter(|&child_id| {
            widgets
                .get(child_id)
                .is_some_and(|child| child_visually_contains(widgets, child, pos))
                && direct_parent_clip_contains(frame, child_id, pos)
        })
        .collect();
    child_ids.sort_by_key(|&child_id| {
        widgets
            .get(child_id)
            .map(|child| hit_sort_key(child, child_id))
            .unwrap_or_default()
    });
    child_ids.reverse();
    child_ids
}

/// Whether the child's visual bounds (visible+layout_rect, scaled by UI_SCALE)
/// contain the screen-space point. Used for hit-test descent through any
/// visible frame, regardless of mouse-enabled status.
fn child_visually_contains(
    widgets: &wow_ui_sim::widget::WidgetRegistry,
    child: &wow_ui_sim::widget::Frame,
    pos: iced::Point,
) -> bool {
    if !child.visible {
        return false;
    }
    if child.widget_type == wow_ui_sim::widget::WidgetType::Line {
        return line_contains(widgets, child, pos);
    }
    rect_contains_screen_point(child.layout_rect, pos)
}

fn frame_visually_contains(
    widgets: &wow_ui_sim::widget::WidgetRegistry,
    frame_id: u64,
    frame: &wow_ui_sim::widget::Frame,
    pos: iced::Point,
) -> bool {
    child_visually_contains(widgets, frame, pos) && ancestor_clips_contain(widgets, frame_id, pos)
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

fn hit_sort_key(
    frame: &wow_ui_sim::widget::Frame,
    id: u64,
) -> (wow_ui_sim::widget::FrameStrata, i32, i32, u64) {
    (frame.frame_strata, frame.frame_level, frame.raise_order, id)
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
    use super::{
        deepest_click_target_through_visible_children,
        deepest_hover_target_through_visible_children, frame_visually_contains,
    };
    use iced::Point;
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

    fn set_mouse_enabled(registry: &mut WidgetRegistry, frame_id: u64) {
        registry
            .get_mut_visual(frame_id)
            .expect("frame should exist")
            .set_mouse_enabled(true);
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

        let button_frame = registry.get(button).expect("button should exist");
        assert!(
            !frame_visually_contains(
                &registry,
                button,
                button_frame,
                iced::Point::new(20.0, 160.0),
            ),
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

        let button_frame = registry.get(button).expect("button should exist");
        assert!(
            frame_visually_contains(
                &registry,
                button,
                button_frame,
                iced::Point::new(20.0, 60.0),
            ),
            "scroll-frame clipped descendants inside the viewport should remain hittable"
        );
    }

    #[test]
    fn click_hit_testing_handles_deep_visible_child_chain_iteratively() {
        let env = wow_ui_sim::lua_api::WowLuaEnv::new().expect("Lua env should initialize");
        let mut registry = WidgetRegistry::new();
        let hit_rect = rect(0.0, 0.0, 100.0, 100.0);
        let root = register_frame(&mut registry, WidgetType::Frame, None, hit_rect);
        let mut parent = root;

        for _ in 0..20_000 {
            parent = register_frame(&mut registry, WidgetType::Frame, Some(parent), hit_rect);
        }
        let leaf = register_frame(&mut registry, WidgetType::Button, Some(parent), hit_rect);
        set_mouse_enabled(&mut registry, leaf);
        assert_eq!(
            deepest_click_target_through_visible_children(
                &registry,
                &env,
                root,
                Point::new(50.0, 50.0),
                "LeftButton",
                true
            ),
            Some(leaf)
        );
    }

    #[test]
    fn hover_hit_testing_handles_deep_visible_child_chain_iteratively() {
        let mut registry = WidgetRegistry::new();
        let hit_rect = rect(0.0, 0.0, 100.0, 100.0);
        let root = register_frame(&mut registry, WidgetType::Frame, None, hit_rect);
        set_mouse_enabled(&mut registry, root);
        let mut parent = root;

        for _ in 0..20_000 {
            parent = register_frame(&mut registry, WidgetType::Frame, Some(parent), hit_rect);
            set_mouse_enabled(&mut registry, parent);
        }
        assert_eq!(
            deepest_hover_target_through_visible_children(&registry, root, Point::new(50.0, 50.0)),
            Some(parent)
        );
    }
}
