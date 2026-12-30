//! Mouse event handlers for the iced application.

use iced::Point;
use iced::advanced::mouse::{Button, Click, click::Kind};
use rilua::{LuaApiMut, Val};

use wow_ui_sim::lua_api::hyperlinks::{LinkArea, LinkScript};

use super::app::App;
#[cfg(feature = "simulated-mouse-input")]
use super::mouse_buttons::OtherButton;
use super::mouse_drag::SliderDragTrack;
use super::mouse_links::run_link_script;
use super::view::hit_testing::PointerInput;
pub(crate) use wow_ui_sim::widget::frame_click_registration_matches;

/// Minimum distance (in pixels) the mouse must move while held to start a drag.
const DRAG_THRESHOLD: f32 = 5.0;

fn refresh_hovered_button_fonts(
    env: &wow_ui_sim::lua_api::WowLuaEnv,
    hovered: impl IntoIterator<Item = u64>,
) {
    let mut lua = env.rilua_mut();
    for id in hovered {
        if let Err(error) = wow_ui_sim::lua_api::refresh_button_font(lua.state_mut(), id) {
            wow_ui_sim::lua_api::call_error_handler_state(lua.state_mut(), &error.to_string());
        }
    }
}

/// Does nothing for other frames.
pub(super) fn click_nameplate(env: &wow_ui_sim::lua_api::WowLuaEnv, frame_id: u64) {
    if let Err(error) = env.click_nameplate(frame_id) {
        eprintln!("click on nameplate {frame_id} failed: {error}");
    }
}

fn hold_slider(env: &wow_ui_sim::lua_api::WowLuaEnv, id: u64, value: f64) {
    let mut lua = env.rilua_mut();
    if let Err(error) = wow_ui_sim::lua_api::set_slider_value_from_drag(lua.state_mut(), id, value)
    {
        wow_ui_sim::lua_api::call_error_handler_state(lua.state_mut(), &error.to_string());
    }
}

/// Does nothing for frames that are no edit boxes.
pub(super) fn press_edit_box(env: &wow_ui_sim::lua_api::WowLuaEnv, frame_id: u64) {
    report(env.press_edit_box(frame_id));
}

pub(super) fn release_edit_box(env: &wow_ui_sim::lua_api::WowLuaEnv) {
    report(env.release_edit_box());
}

fn report(result: wow_ui_sim::Result<()>) {
    if let Err(error) = result {
        eprintln!("mouse in an edit box failed: {error}");
    }
}

/// Whether the pointer is far enough from the press for a drag.
pub(super) fn is_drag_distance(pressed: Point, pos: Point) -> bool {
    pressed.distance(pos) >= DRAG_THRESHOLD
}

impl App {
    pub(super) fn handle_mouse_move(&mut self, pos: Point) {
        let previous_pos = self.mouse_position;
        self.sync_mouse_position(pos);
        if !self.update_slider_thumb_drag(pos) {
            if self.is_moving_a_frame() {
                self.move_frame_with_pointer(previous_pos, pos);
                return;
            }
            self.maybe_start_drag(pos);
            self.move_frame_with_pointer(previous_pos, pos);
        }
        self.update_hovered_frame(pos, true);
    }

    fn update_slider_thumb_drag(&mut self, pos: Point) -> bool {
        let env = self.env.borrow();
        let (id, value) = {
            let mut state = env.state().borrow_mut();
            let Some(id) = state.active_slider_thumb_drag_frame else {
                return false;
            };
            let enabled = state.widgets.get(id).is_some_and(|slider| {
                slider.mouse_enabled && slider.is_enabled() && state.widgets.is_ancestor_visible(id)
            });
            if !enabled {
                state.set_active_slider_thumb_drag_frame(None);
                // The press belonged to the slider even if a callback disabled it.
                self.mouse_down_pos = None;
                return true;
            }
            let Some(grab_offset) = self.slider_thumb_grab_offset else {
                return true;
            };
            state.ensure_layout_rects();
            let value = state.widgets.get(id).and_then(|slider| {
                SliderDragTrack::new(&state.widgets, slider)?.value_at(slider, pos, grab_offset)
            });
            (id, value)
        };
        if let Some(value) = value {
            hold_slider(&env, id, value);
        }
        true
    }

    pub(super) fn handle_mouse_leave(&mut self) {
        self.mouse_position = None;
        self.last_button_click = None;
        {
            let env = self.env.borrow();
            env.state().borrow_mut().set_mouse_position(None);
        }
        self.set_pointer_over_world(false);
        let cleared_pressed = self.pressed_frame.is_some();
        if cleared_pressed {
            self.clear_pressed_frame();
        }
        self.sync_pointer_focus();
        let any_hovered = self
            .env
            .borrow()
            .state()
            .borrow()
            .hovered_frames()
            .next()
            .is_some();
        if any_hovered || self.hovered_link.is_some() {
            self.fire_hover_transition(None, Vec::new(), None, true);
            self.flush_mouse_move_visual_updates();
        } else if cleared_pressed {
            self.flush_mouse_move_visual_updates();
        }
    }

    pub(super) fn sync_mouse_position(&mut self, pos: Point) {
        self.mouse_position = Some(pos);
        {
            let env = self.env.borrow();
            env.state()
                .borrow_mut()
                .set_mouse_position(Some((pos.x, pos.y)));
        }
    }

    fn maybe_start_drag(&mut self, pos: Point) {
        // Check drag threshold while mouse is held down.
        if let (Some(down_pos), Some(down_frame), false) =
            (self.mouse_down_pos, self.mouse_down_frame, self.dragging)
        {
            if is_drag_distance(down_pos, pos) && !self.other_presses.is_dragging() {
                let mut pressed = vec![down_frame];
                pressed.extend(&self.mouse_down_beneath);
                self.dragging = self.fire_drag_start(&pressed, "LeftButton");
                self.flush_post_script_updates();
            }
        }
        self.maybe_start_other_drag(pos);
    }

    fn is_moving_a_frame(&self) -> bool {
        self.env.borrow().state().borrow().moving_frame.is_some()
    }

    fn move_frame_with_pointer(&mut self, previous_pos: Option<Point>, pos: Point) {
        let Some(previous_pos) = previous_pos else {
            return;
        };
        let (dx, dy) = (pos.x - previous_pos.x, pos.y - previous_pos.y);
        if dx.abs() < f32::EPSILON && dy.abs() < f32::EPSILON {
            return;
        }
        let followed = {
            let env = self.env.borrow();
            let mut state = env.state().borrow_mut();
            state.move_with_pointer(dx, dy)
        };
        if followed {
            self.mark_all_strata_dirty();
        }
    }

    /// The core owns the focus: it drops a hidden frame, and scripts can set it.
    fn sync_pointer_focus(&mut self) {
        self.hovered_frame = self.env.borrow().state().borrow().hovered_frame;
    }

    /// `motion` is true if the pointer moved, false for a hit test at rest.
    pub(super) fn update_hovered_frame(&mut self, pos: Point, motion: bool) {
        self.sync_pointer_focus();
        let hit = self.hit_test(pos);
        let link = self.link_at(pos, hit);
        self.set_pointer_over_world(hit.is_none() && link.is_none() && self.world_at(pos));
        let new_hovered = hit.filter(|_| link.is_none());
        let beneath = new_hovered.map_or_else(Vec::new, |top| {
            self.frames_beneath(top, pos, PointerInput::Motion)
        });
        let same_beneath = self.env.borrow().state().borrow().widgets.hovered_beneath == beneath;
        if new_hovered == self.hovered_frame && same_beneath && self.is_on_same_link(link.as_ref())
        {
            self.flush_mouse_move_visual_updates();
            return;
        }

        self.fire_hover_transition(new_hovered, beneath, link, motion);
        // OnEnter/OnLeave scripts may show/hide tooltips or change widget
        // state; hit_test freshens the grid on entry, so the pending changes
        // coalesce until the next query instead of being applied eagerly here.
        self.flush_mouse_move_visual_updates();
    }

    /// The mouse on a link is on no frame.
    fn fire_hover_transition(
        &mut self,
        new_hovered: Option<u64>,
        beneath: Vec<u64>,
        new_link: Option<LinkArea>,
        motion: bool,
    ) {
        // Update hovered_frame in both iced_app and SimState BEFORE firing events,
        // so IsMouseMotionFocus() / GetMouseFocus() return correct values in OnEnter.
        self.hovered_frame = new_hovered;
        let old_link = std::mem::replace(&mut self.hovered_link, new_link);
        {
            let env = self.env.borrow();
            let old: Vec<u64> = env.state().borrow().hovered_frames().collect();
            let new: Vec<u64> = new_hovered.into_iter().chain(beneath.clone()).collect();
            let left: Vec<u64> = old.iter().copied().filter(|id| !new.contains(id)).collect();
            let entered: Vec<u64> = new.iter().copied().filter(|id| !old.contains(id)).collect();
            if let Err(error) = env.set_hovered_frames(new_hovered, beneath) {
                eprintln!("mouse focus change failed: {error}");
            }
            {
                let mut state = env.state().borrow_mut();
                for &id in left.iter().chain(&entered) {
                    mark_button_state_visuals_dirty(&mut state, Some(id));
                }
            }
            refresh_hovered_button_fonts(&env, left.iter().chain(&entered).copied());
            if let Some(link) = &old_link {
                run_link_script(&env, link, LinkScript::Leave);
            }
            self.fire_hover_scripts(&left, &entered, motion);
            if let Some(link) = &self.hovered_link {
                run_link_script(&env, link, LinkScript::Enter);
            }
            if let Err(error) = env.update_mouseover_unit() {
                self.log_messages.push(format!("Event error: {error}"));
            }
        }
    }

    /// `OnLeave` of the frames left, then `OnEnter` of the new ones. `OnLeave` can hide a
    /// new frame, which then leaves the focus again and gets no `OnEnter`.
    fn fire_hover_scripts(&self, left: &[u64], entered: &[u64], motion: bool) {
        let env = self.env.borrow();
        for &id in left {
            if self.motion_scripts_allowed(id) {
                let _ = env.fire_script_handler(id, "OnLeave", vec![Val::Bool(motion)]);
            }
        }
        for &id in entered {
            let has_focus = env.state().borrow().is_hovered(id);
            if has_focus && self.motion_scripts_allowed(id) {
                let _ = env.fire_script_handler(id, "OnEnter", vec![Val::Bool(motion)]);
            }
        }
    }

    /// Mouse frames or links were shown or hidden: one hit test at the saved pointer position.
    pub(super) fn rehit_resting_pointer(&mut self) {
        let stale = {
            let env = self.env.borrow();
            let mut state = env.state().borrow_mut();
            std::mem::take(&mut state.pointer_focus_stale)
        };
        if let Some(pos) = self.mouse_position.filter(|_| stale) {
            self.update_hovered_frame(pos, false);
        }
    }

    fn flush_mouse_move_visual_updates(&mut self) {
        let (dirty_mask, dirty_ids) = self
            .env
            .borrow()
            .state()
            .borrow()
            .widgets
            .take_render_dirty_with_ids();
        if dirty_mask != 0 {
            self.drain_console();
            self.mark_strata_dirty(dirty_mask);
            self.merge_pending_dirty_ids(dirty_ids);
        } else {
            self.drain_console();
        }
    }

    pub(super) fn handle_mouse_down(&mut self, pos: Point) {
        self.sync_mouse_position(pos);
        self.set_mouse_button_state("LeftButton", true);
        self.fire_global_mouse_event("LeftButton", true);
        self.press_left_button(pos);
    }

    /// A button went down or up, wherever the pointer is. MEASURED on 12.2.0.71601 (`click.order`
    /// in tests/conformance/client): the press comes before the scripts of the frame, the release
    /// after them.
    pub(super) fn fire_global_mouse_event(&mut self, button: &str, down: bool) {
        let event = if down {
            "GLOBAL_MOUSE_DOWN"
        } else {
            "GLOBAL_MOUSE_UP"
        };
        let sent = {
            let env = self.env.borrow();
            env.fire_event_with_args(event, &[env.lua_string(button)])
        };
        if let Err(error) = sent {
            self.log_messages.push(format!("Event error: {error}"));
        }
        self.flush_post_script_updates();
    }

    /// The same with a frame that the button meets, and nil for the world.
    ///
    /// MEASURED on 12.2.0.71601 (squares 21 to 24 of /nextcard): each frame that hears the button
    /// is named just before its `OnMouseDown` or `OnMouseUp`, also those below one that lets
    /// clicks through. INFERRED: a release names the frames that were pressed, like `OnMouseUp`.
    pub(super) fn fire_region_mouse_event(&self, frame: Option<u64>, button: &str, down: bool) {
        let event = if down {
            "GLOBAL_REGION_MOUSE_DOWN"
        } else {
            "GLOBAL_REGION_MOUSE_UP"
        };
        let env = self.env.borrow();
        if let Err(error) = env.fire_region_mouse_event(event, frame, button) {
            eprintln!("{event} failed: {error}");
        }
    }

    fn press_left_button(&mut self, pos: Point) {
        let hit_frame = self.hit_test_mouse_button(pos, "LeftButton", true);
        if self.press_link(pos, "LeftButton", hit_frame) {
            self.fire_region_mouse_event(hit_frame, "LeftButton", true);
            return;
        }

        let beneath = hit_frame.map_or_else(Vec::new, |frame| {
            self.frames_beneath(frame, pos, PointerInput::Button("LeftButton"))
        });
        let edit_box = beneath.iter().copied().find(|id| self.is_edit_box(*id));
        report(self.env.borrow().leave_edit_box(edit_box.or(hit_frame)));

        let Some(frame_id) = hit_frame else {
            self.fire_region_mouse_event(None, "LeftButton", true);
            self.press_world(pos, "LeftButton");
            self.press_mouse_key("BUTTON1");
            return;
        };

        self.mouse_down_frame = Some(frame_id);
        self.mouse_down_pos = Some(pos);
        self.dragging = false;
        let slider = std::iter::once(frame_id)
            .chain(self.taking_input(&beneath))
            .find(|id| self.is_slider(*id));
        let slider = slider.filter(|id| self.is_frame_enabled(*id));
        self.begin_slider_drag(slider, pos);
        self.mouse_down_beneath = beneath;
        self.fire_left_press(frame_id);
        self.push_frame_in(frame_id);
        self.flush_post_script_updates();
    }

    fn is_edit_box(&self, id: u64) -> bool {
        self.is_of_type(id, wow_ui_sim::widget::WidgetType::EditBox)
    }

    fn is_slider(&self, id: u64) -> bool {
        self.is_of_type(id, wow_ui_sim::widget::WidgetType::Slider)
    }

    fn is_of_type(&self, id: u64, kind: wow_ui_sim::widget::WidgetType) -> bool {
        let env = self.env.borrow();
        let state = env.state().borrow();
        (state.widgets.get(id)).is_some_and(|frame| frame.widget_type == kind)
    }

    /// A press on a Slider drags its thumb; a press elsewhere ends that drag.
    fn begin_slider_drag(&mut self, slider: Option<u64>, pos: Point) {
        let env = self.env.borrow();
        let mut state = env.state().borrow_mut();
        state.set_active_drag_frame(None);
        let slider = slider.and_then(|id| state.widgets.get(id));
        self.slider_thumb_grab_offset = slider.and_then(|slider| {
            SliderDragTrack::new(&state.widgets, slider)?.grab_offset(slider, pos)
        });
        let slider_id = slider.map(|slider| slider.id);
        state.set_active_slider_thumb_drag_frame(slider_id);
    }

    /// The scripts of a left press on `frame_id`.
    fn fire_left_press(&self, frame_id: u64) {
        let env = self.env.borrow();
        let button_val = env.lua_string_static("LeftButton");
        self.press_frame(frame_id, &env, "LeftButton", &button_val);
        self.press_frames_beneath(&self.mouse_down_beneath, &env, "LeftButton", &button_val);
    }

    pub(super) fn handle_mouse_up(&mut self, pos: Point) {
        self.sync_mouse_position(pos);
        self.release_left_button(Some(pos));
        self.fire_global_mouse_event("LeftButton", false);
        self.update_hovered_frame(pos, true);
    }

    pub(super) fn handle_mouse_up_outside(&mut self) {
        if self.mouse_down_frame.is_some() || self.env.borrow().state().borrow().mouse_buttons.left
        {
            self.handle_mouse_leave();
            self.release_left_button(None);
            self.fire_global_mouse_event("LeftButton", false);
        }
    }

    fn release_left_button(&mut self, pos: Option<Point>) {
        self.set_mouse_button_state("LeftButton", false);
        release_edit_box(&self.env.borrow());
        self.release_mouse_key("BUTTON1");
        if self.release_link(pos, "LeftButton") {
            let frame = pos.and_then(|pos| self.hit_test_mouse_button(pos, "LeftButton", false));
            self.fire_region_mouse_event(frame, "LeftButton", false);
            self.flush_post_script_updates();
            return;
        }
        let was_dragging = self.take_left_drag_state();
        let released_on = pos.and_then(|pos| self.hit_test_mouse_button(pos, "LeftButton", false));

        let targets = self.drop_targets(released_on, pos, "LeftButton");
        let mut pressed = Vec::from_iter(self.mouse_down_frame);
        pressed.extend(&self.mouse_down_beneath);
        if was_dragging {
            self.finish_drag(&pressed, &targets, "LeftButton", Button::Left);
        }
        // Finish the drop before mouse-up scripts can change the held thing.
        let over_world = pos.is_some_and(|pos| self.world_at(pos));
        if over_world && (was_dragging || self.world_press.left()) {
            self.drop_on_world();
        }
        if pressed.is_empty() {
            self.fire_region_mouse_event(None, "LeftButton", false);
        }
        self.release_world(pos, "LeftButton");
        // A click with something on the cursor is a click like any other: only a drag gives a
        // frame `OnReceiveDrag`. Blizzard's action buttons, bags and unit frames look at the
        // cursor in `OnClick`, and AceGUI and LibActionButton handle both for that reason.
        // A drag has neither `OnMouseUp` nor `OnClick` (Blizzard_TimeManager.lua).
        if !was_dragging {
            self.dispatch_left_mouse_release(&pressed, &targets);
        }
        self.mouse_down_frame = None;
        self.mouse_down_pos = None;
        let beneath = std::mem::take(&mut self.mouse_down_beneath);
        self.let_go_beneath(&beneath);
        self.clear_pressed_frame();
        self.flush_post_script_updates();
    }

    pub(super) fn set_mouse_button_state(&self, button: &str, down: bool) {
        self.env
            .borrow()
            .state()
            .borrow_mut()
            .set_mouse_button_down(button, down);
    }

    /// A mouse button holds a button down. The client pushes it in after the scripts of the press.
    pub(super) fn push_frame_in(&mut self, frame_id: u64) {
        if self.env.borrow().push_button(frame_id, true) {
            self.pressed_frame = Some(frame_id);
            self.mark_pressed_frame_visuals_dirty(Some(frame_id));
        }
    }

    pub(super) fn clear_pressed_frame(&mut self) {
        let old_pressed = self.pressed_frame.take();
        if let Some(frame_id) = old_pressed {
            self.env.borrow().push_button(frame_id, false);
        }
        self.mark_pressed_frame_visuals_dirty(old_pressed);
    }

    pub(super) fn mark_pressed_frame_visuals_dirty(&self, frame_id: Option<u64>) {
        let env = self.env.borrow();
        mark_button_state_visuals_dirty(&mut env.state().borrow_mut(), frame_id);
    }

    fn take_left_drag_state(&mut self) -> bool {
        let env = self.env.borrow();
        let mut state = env.state().borrow_mut();
        state.set_active_slider_thumb_drag_frame(None);
        std::mem::take(&mut self.dragging)
    }

    /// `released_on` are the frames that the button came up on.
    fn dispatch_left_mouse_release(&mut self, pressed: &[u64], released_on: &[u64]) {
        let Some(&frame_id) = pressed.first() else {
            self.last_button_click = None;
            return;
        };
        let clicks_on_up = self.frame_clicks_on_edge(frame_id, "LeftButton", false);
        self.log_click_dispatch_if_enabled(frame_id, clicks_on_up);
        self.release_on_frames(pressed, Some(released_on), "LeftButton", Button::Left);
    }

    /// For each frame that the button went down on, the top one first: `OnMouseUp`, then the
    /// click if the button also came up inside it. The order is the same for every button (whoa,
    /// `CSimpleButton::OnLayerMouseUp`). A frame that was hidden meanwhile hears nothing.
    /// Without `released_on` nothing is clicked.
    ///
    /// MEASURED on 12.2.0.71601 (tests/conformance/client/12.2.0.71601-mousecard.txt): another frame
    /// on top where the button comes up does not matter, and a disabled button hears `OnMouseDown`
    /// and `OnMouseUp`. INFERRED: both also for the frame that was pressed itself.
    pub(super) fn release_on_frames(
        &mut self,
        pressed: &[u64],
        released_on: Option<&[u64]>,
        button_name: &str,
        button: Button,
    ) {
        let inside = |id: u64| {
            let is_inside = |pos| self.mouse_release_inside(id, pos);
            released_on.is_some_and(|targets| {
                targets.contains(&id) || self.mouse_position.is_some_and(is_inside)
            })
        };
        let clicks = |id: u64| {
            inside(id)
                && self.is_frame_enabled(id)
                && self.frame_clicks_on_edge(id, button_name, false)
        };
        let clicked = pressed
            .iter()
            .copied()
            .find(|id| self.is_frame_visible(*id) && clicks(*id));
        // Scripts may move frames: the place of the release counts.
        let released: Vec<(u64, bool)> = pressed.iter().map(|&id| (id, inside(id))).collect();
        let double_click = self.record_button_release(clicked, button);
        let env = self.env.borrow();
        let argument = env.lua_string(button_name);
        for (index, &(id, inside)) in released.iter().enumerate() {
            if !self.is_frame_visible(id) {
                continue;
            }
            self.fire_region_mouse_event(Some(id), button_name, false);
            if self.frame_mouse_on_edge(id, button_name, false) {
                self.fire_mouse_up(id, &env, &argument);
            }
            if inside {
                if matches!(button, Button::Left | Button::Right) {
                    click_nameplate(&env, id);
                }
                if self.is_frame_enabled(id)
                    && self.frame_clicks_on_edge(id, button_name, false)
                    && !dispatch_double_click(&env, id, &argument, double_click)
                {
                    self.fire_click_sequence(id, &env, &argument, false);
                }
            }
            if index > 0 {
                mark_button_state_visuals_dirty(&mut env.state().borrow_mut(), Some(id));
            }
        }
    }

    /// Those of the frames that are still shown and enabled.
    pub(super) fn taking_input(&self, frames: &[u64]) -> Vec<u64> {
        let takes_input = |id: &u64| self.is_frame_visible(*id) && self.is_frame_enabled(*id);
        frames.iter().copied().filter(takes_input).collect()
    }

    pub(super) fn record_button_release(&mut self, target: Option<u64>, button: Button) -> bool {
        let previous = self.last_button_click.take();
        let Some((frame_id, pos)) = target.zip(self.mouse_position) else {
            return false;
        };
        let previous = previous
            .filter(|(previous_id, _)| *previous_id == frame_id)
            .map(|(_, click)| click);
        let click = Click::new(pos, button, previous);
        let double_click = click.kind() == Kind::Double;
        self.last_button_click = (!double_click).then_some((frame_id, click));
        double_click
    }

    pub(super) fn cursor_holds_item(&self) -> bool {
        self.env.borrow().state().borrow().cursor_item.is_some()
    }

    /// Diagnostic trace for why a left-click did or didn't fire OnClick.
    /// Enable with WOW_SIM_DEBUG_CLICK_DISPATCH=1.
    fn log_click_dispatch_if_enabled(&self, frame_id: u64, clicks_on_up: bool) {
        if std::env::var_os("WOW_SIM_DEBUG_CLICK_DISPATCH").is_none() {
            return;
        }
        let env = self.env.borrow();
        let state = env.state().borrow();
        let describe = |id: u64| {
            state
                .widgets
                .get(id)
                .map(|frame| {
                    format!(
                        "{}(rect={:?})",
                        frame.name.as_deref().unwrap_or("<anon>"),
                        frame.layout_rect
                    )
                })
                .unwrap_or_else(|| "<missing>".to_string())
        };
        let registered = state
            .widgets
            .get(frame_id)
            .map(|frame| frame.registered_click_buttons.clone());
        let down_label = self.mouse_down_frame.map(describe);
        eprintln!(
            "[click-dispatch] release frame={frame_id} {} mouse_down_frame={:?} {down_label:?} clicks_on_up={clicks_on_up} registered={registered:?}",
            describe(frame_id),
            self.mouse_down_frame
        );
    }

    /// A check button changes its state before its scripts run, whichever mouse button it was.
    pub(super) fn fire_click_sequence(
        &self,
        frame_id: u64,
        env: &wow_ui_sim::lua_api::WowLuaEnv,
        button_val: &Val,
        down: bool,
    ) {
        self.toggle_checkbutton_if_needed(frame_id, env);

        let _ = env.fire_click(frame_id, button_val.clone(), down);
    }

    pub(super) fn is_frame_visible(&self, frame_id: u64) -> bool {
        let env = self.env.borrow();
        env.state().borrow().widgets.is_ancestor_visible(frame_id)
    }

    pub(super) fn frame_clicks_on_edge(
        &self,
        frame_id: u64,
        button_name: &str,
        down: bool,
    ) -> bool {
        let env = self.env.borrow();
        let state = env.state().borrow();
        let Some(frame) = state.widgets.get(frame_id) else {
            return false;
        };
        frame_click_registration_matches(frame, button_name, down)
    }

    pub(super) fn frame_mouse_on_edge(&self, frame_id: u64, button_name: &str, down: bool) -> bool {
        let env = self.env.borrow();
        let state = env.state().borrow();
        let Some(frame) = state.widgets.get(frame_id) else {
            return false;
        };
        crate::iced_app::frame_collect::frame_mouse_registration_matches(frame, button_name, down)
    }

    pub(super) fn fire_mouse_up(
        &self,
        frame_id: u64,
        env: &wow_ui_sim::lua_api::WowLuaEnv,
        button: &Val,
    ) {
        let up_inside = self
            .mouse_position
            .is_some_and(|pos| self.mouse_release_inside(frame_id, pos));
        let _ = env.fire_script_handler(
            frame_id,
            "OnMouseUp",
            vec![button.clone(), Val::Bool(up_inside)],
        );
    }

    /// A press goes on to the frames below. INFERRED: a button there is clicked too, which the
    /// invisible frames that EllesmereUI lays over its dropdowns rely on.
    pub(super) fn press_frames_beneath(
        &self,
        beneath: &[u64],
        env: &wow_ui_sim::lua_api::WowLuaEnv,
        button_name: &str,
        button_val: &Val,
    ) {
        for &id in beneath {
            if !self.is_frame_visible(id) {
                continue;
            }
            self.press_frame(id, env, button_name, button_val);
            env.push_button(id, true);
            mark_button_state_visuals_dirty(&mut env.state().borrow_mut(), Some(id));
        }
    }

    /// The scripts of a press on one frame. A disabled one hears `OnMouseDown` and no more.
    pub(super) fn press_frame(
        &self,
        id: u64,
        env: &wow_ui_sim::lua_api::WowLuaEnv,
        button_name: &str,
        button_val: &Val,
    ) {
        self.fire_region_mouse_event(Some(id), button_name, true);
        if !self.is_frame_visible(id) {
            return;
        }
        let enabled = self.is_frame_enabled(id);
        let clicks = enabled && self.frame_clicks_on_edge(id, button_name, true);
        self.press_slider(id, env);
        if self.frame_mouse_on_edge(id, button_name, true) {
            let _ = env.fire_script_handler(id, "OnMouseDown", vec![button_val.clone()]);
        }
        if enabled {
            press_edit_box(env, id);
        }
        if clicks {
            self.fire_click_sequence(id, env, button_val, true);
        }
    }

    /// A slider whose thumb the mouse takes tells its value before `OnMouseDown`.
    fn press_slider(&self, id: u64, env: &wow_ui_sim::lua_api::WowLuaEnv) {
        let value = {
            let state = env.state().borrow();
            let held = state.active_slider_thumb_drag_frame == Some(id);
            let slider = state.widgets.get(id).filter(|_| held);
            slider.map(|slider| slider.slider_value)
        };
        if let Some(value) = value.filter(|_| self.slider_thumb_grab_offset.is_some()) {
            hold_slider(env, id, value);
        }
    }

    /// The button is no longer held on these frames.
    pub(super) fn let_go_beneath(&self, beneath: &[u64]) {
        let env = self.env.borrow();
        for &id in beneath {
            env.push_button(id, false);
            mark_button_state_visuals_dirty(&mut env.state().borrow_mut(), Some(id));
        }
    }

    /// The frame that a button is let go on, and those that its clicks go on to.
    pub(super) fn drop_targets(
        &self,
        frame: Option<u64>,
        pos: Option<Point>,
        button_name: &str,
    ) -> Vec<u64> {
        let (Some(frame), Some(pos)) = (frame, pos) else {
            return Vec::new();
        };
        let mut targets = vec![frame];
        targets.extend(self.frames_beneath(frame, pos, PointerInput::Button(button_name)));
        targets
    }

    pub(super) fn handle_middle_click(&mut self, pos: Point) {
        self.last_button_click = None;
        if super::view::bare_window() {
            return;
        }
        if let Some(frame_id) = self.hit_test(pos) {
            self.populate_inspector(frame_id);
            self.inspected_frame = Some(frame_id);
            self.inspector_visible = true;
            let points = self.points_per_unit();
            self.inspector_position = Point::new(pos.x * points + 10.0, pos.y * points + 10.0);
        }
    }

    pub(super) fn fire_drag_start(&mut self, pressed: &[u64], button_name: &str) -> bool {
        let started = self.env.borrow().start_drag(pressed, button_name);
        started.unwrap_or_else(|error| {
            eprintln!("drag of frames {pressed:?} failed: {error}");
            false
        })
    }

    /// The dragged frame hears neither `OnMouseUp` nor a click, the others that were pressed with
    /// it do, before `OnDragStop` (MEASURED: 12.2.0.71601-mousecard.txt, for a release outside
    /// them. That a release inside clicks them is INFERRED).
    pub(super) fn finish_drag(
        &mut self,
        pressed: &[u64],
        target: &[u64],
        button_name: &str,
        button: Button,
    ) {
        let source = self.env.borrow().drag_source();
        let others: Vec<u64> = (pressed.iter().copied())
            .filter(|id| Some(*id) != source)
            .collect();
        if source.is_some() {
            self.fire_region_mouse_event(source, button_name, false);
        }
        self.release_on_frames(&others, Some(target), button_name, button);
        self.last_button_click = None;
        if let Err(error) = self.env.borrow().finish_drag(target) {
            eprintln!("end of a drag failed: {error}");
        }
    }

    /// Propagate OnMouseWheel up the parent chain. Returns true if handled.
    pub(super) fn fire_mouse_wheel(&mut self, dy: f32) -> bool {
        let pos = match self.mouse_position {
            Some(p) => p,
            None => return false,
        };
        let start_frame = match self.hit_test_mouse_wheel(pos) {
            Some(f) => f,
            None => return false,
        };

        let env = self.env.borrow();
        let recipient = mouse_wheel_handler(&env.state().borrow().widgets, &env, start_frame);
        let Some(frame_id) = recipient else {
            return false;
        };
        let _ = env.fire_script_handler(frame_id, "OnMouseWheel", vec![Val::Num(dy as f64)]);
        true
    }

    /// Replay accepted `SimulateMouse*` input at the current cursor through the same
    /// handlers as physical input. Input queued by these handlers waits for the next tick.
    #[cfg(feature = "simulated-mouse-input")]
    pub(super) fn dispatch_simulated_mouse_inputs(&mut self) {
        use wow_ui_sim::lua_api::globals::real::simulate_mouse::{
            SimulatedMouseButton::{Left, Right},
            SimulatedMouseInput::{Down, Up, Wheel},
        };
        let inputs = std::mem::take(
            &mut self
                .env
                .borrow()
                .state()
                .borrow_mut()
                .simulated_mouse_inputs,
        );
        // Without a cursor there is no mouse focus to receive the input.
        let Some(pos) = self.mouse_position else {
            return;
        };
        for input in inputs {
            match input {
                Down(Left) => self.handle_mouse_down(pos),
                Up(Left) => self.handle_mouse_up(pos),
                Down(Right) => self.handle_other_button_down(pos, OtherButton::Right),
                Up(Right) => self.handle_other_button_up(pos, OtherButton::Right),
                Wheel(delta) => {
                    if self.fire_mouse_wheel(delta) {
                        self.invalidate_after_lua_mutation();
                    }
                }
            }
        }
    }

    fn motion_scripts_allowed(&self, frame_id: u64) -> bool {
        let env = self.env.borrow();
        let state = env.state().borrow();
        state
            .widgets
            .get(frame_id)
            .map(wow_ui_sim::widget::Frame::allows_motion_scripts)
            .unwrap_or(false)
    }
}

pub(super) fn dispatch_double_click(
    env: &wow_ui_sim::lua_api::WowLuaEnv,
    frame_id: u64,
    button: &Val,
    double_click: bool,
) -> bool {
    double_click
        && env
            .dispatch_script_handler(frame_id, "OnDoubleClick", vec![button.clone()])
            .unwrap_or(false)
}

pub(super) fn mouse_wheel_handler(
    widgets: &wow_ui_sim::widget::WidgetRegistry,
    env: &wow_ui_sim::lua_api::WowLuaEnv,
    frame_id: u64,
) -> Option<u64> {
    let mut current = Some(frame_id);
    while let Some(id) = current {
        let frame = widgets.get(id)?;
        if frame.mouse_wheel_enabled
            && frame.allows_motion_scripts()
            && env.has_script_handler(id, "OnMouseWheel")
        {
            return Some(id);
        }
        current = frame.parent_id;
    }
    None
}

pub(crate) fn frame_click_registration_accepts_button(
    frame: &wow_ui_sim::widget::Frame,
    button_name: &str,
) -> bool {
    frame_click_registration_matches(frame, button_name, true)
        || frame_click_registration_matches(frame, button_name, false)
}

/// The HIGHLIGHT layer of the frame, and the font and the place of the text of a button.
fn mark_button_state_visuals_dirty(
    state: &mut wow_ui_sim::lua_api::SimState,
    frame_id: Option<u64>,
) {
    if let Some(frame_id) = frame_id {
        state.widgets.mark_visual_dirty(frame_id);
    }
}

/// AlwaysPropagateInput forces propagation regardless of SetPropagateMouseClicks and
/// SetPropagateMouseMotion.
pub(super) fn mouse_propagation_forced(
    env: &wow_ui_sim::lua_api::WowLuaEnv,
    frame_id: u64,
) -> bool {
    let mut lua = env.rilua_mut();
    wow_ui_sim::lua_api::input_propagation_forced(lua.state_mut(), frame_id).unwrap_or_else(
        |error| {
            eprintln!("forbidden-aspect propagation check failed for frame {frame_id}: {error}");
            false
        },
    )
}

#[cfg(test)]
#[path = "mouse_test_modules.rs"]
pub(super) mod mouse_test_modules;
