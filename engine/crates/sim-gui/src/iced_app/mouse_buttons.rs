//! The mouse buttons besides the left one, and the wheel. A frame that wants them gets them;
//! otherwise they are keys, such as `BUTTON4` or `SHIFT-MOUSEWHEELUP`.
//! See `docs/specs/mouse-buttons-and-wheel.md`.

use iced::{Point, mouse};

use super::app::App;
use super::mouse::{press_edit_box, release_edit_box};
use super::view::hit_testing::PointerInput;

/// A trackpad scrolls by window points; so many are one step of a wheel.
const POINTS_PER_STEP: f32 = 40.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OtherButton {
    Right,
    Middle,
    Button4,
    Button5,
}

impl OtherButton {
    pub(super) const ALL: [Self; 4] = [Self::Right, Self::Middle, Self::Button4, Self::Button5];

    pub(super) fn from_iced(button: mouse::Button) -> Option<Self> {
        Self::ALL.into_iter().find(|other| other.iced() == button)
    }

    /// The name that scripts get.
    pub(super) fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|other| other.name() == name)
    }

    pub(super) fn iced(self) -> mouse::Button {
        match self {
            Self::Right => mouse::Button::Right,
            Self::Middle => mouse::Button::Middle,
            Self::Button4 => mouse::Button::Back,
            Self::Button5 => mouse::Button::Forward,
        }
    }

    pub(super) fn name(self) -> &'static str {
        match self {
            Self::Right => "RightButton",
            Self::Middle => "MiddleButton",
            Self::Button4 => "Button4",
            Self::Button5 => "Button5",
        }
    }

    /// The name in key bindings.
    fn key(self) -> &'static str {
        match self {
            Self::Right => "BUTTON2",
            Self::Middle => "BUTTON3",
            Self::Button4 => "BUTTON4",
            Self::Button5 => "BUTTON5",
        }
    }
}

/// A button that went down on a frame.
#[derive(Clone)]
struct Press {
    button: OtherButton,
    frame: u64,
    /// The frames below it that the press went on to.
    beneath: Vec<u64>,
    pos: Point,
    dragging: bool,
}

/// The buttons besides the left one that are down on a frame.
#[derive(Default)]
pub(crate) struct OtherPresses(Vec<Press>);

impl OtherPresses {
    fn take(&mut self, button: OtherButton) -> Option<Press> {
        let index = self.0.iter().position(|press| press.button == button)?;
        Some(self.0.swap_remove(index))
    }

    #[cfg(test)]
    pub(super) fn frame_of(&self, button: OtherButton) -> Option<u64> {
        let press = self.0.iter().find(|press| press.button == button)?;
        Some(press.frame)
    }

    pub(super) fn is_dragging(&self) -> bool {
        self.0.iter().any(|press| press.dragging)
    }
}

/// The turn of the wheel that is not a whole step yet.
#[derive(Default)]
pub(crate) struct WheelRest(f32);

impl WheelRest {
    /// The steps that are complete now, negative ones down. The other direction starts anew.
    fn add(&mut self, turned: f32) -> i32 {
        if self.0 * turned < 0.0 {
            self.0 = 0.0;
        }
        self.0 += turned;
        let steps = self.0.trunc();
        self.0 -= steps;
        steps as i32
    }
}

/// The middle button belongs to the simulator in a window with its controls.
fn opens_inspector(button: OtherButton) -> bool {
    button == OtherButton::Middle && !super::view::bare_window()
}

impl App {
    pub(super) fn handle_other_button_down(&mut self, pos: Point, button: OtherButton) {
        if opens_inspector(button) {
            self.handle_middle_click(pos);
            return;
        }
        self.sync_mouse_position(pos);
        self.set_mouse_button_state(button.name(), true);
        self.press_other_button(pos, button);
        self.fire_global_mouse_event(button.name(), true);
    }

    fn press_other_button(&mut self, pos: Point, button: OtherButton) {
        let name = button.name();
        let hit_frame = self.hit_test_mouse_button(pos, name, true);
        if self.press_link(pos, name, hit_frame) {
            return;
        }
        let Some(frame) = hit_frame else {
            self.press_world(pos, name);
            self.press_mouse_key(button.key());
            return;
        };
        if !self.is_frame_enabled(frame) {
            return;
        }
        let beneath = self.frames_beneath(frame, pos, PointerInput::Button(name));
        self.other_presses.take(button);
        self.other_presses.0.push(Press {
            button,
            frame,
            beneath: beneath.clone(),
            pos,
            dragging: false,
        });
        let clicks_on_down = self.frame_clicks_on_edge(frame, name, true);
        {
            let env = self.env.borrow();
            let argument = env.lua_string(name);
            if self.frame_mouse_on_edge(frame, name, true) {
                let _ = env.fire_script_handler(frame, "OnMouseDown", vec![argument]);
            }
            press_edit_box(&env, frame);
            if clicks_on_down {
                self.fire_click_sequence(frame, &env, &argument, true);
            }
            self.press_frames_beneath(&beneath, &env, name, &argument);
        }
        self.push_frame_in(frame);
        self.flush_post_script_updates();
    }

    /// The pointer moved while buttons are down on frames.
    pub(super) fn maybe_start_other_drag(&mut self, pos: Point) {
        if self.dragging || self.other_presses.is_dragging() {
            return;
        }
        for index in 0..self.other_presses.0.len() {
            let press = self.other_presses.0[index].clone();
            if !super::mouse::is_drag_distance(press.pos, pos) {
                continue;
            }
            let mut pressed = vec![press.frame];
            pressed.extend(self.taking_input(&press.beneath));
            let started = self.fire_drag_start(&pressed, press.button.name());
            // The script may have let go of the buttons.
            if let Some(press) = self.other_presses.0.get_mut(index) {
                press.dragging = started;
            }
            self.flush_post_script_updates();
            if started {
                return;
            }
        }
    }

    pub(super) fn handle_other_button_up(&mut self, pos: Point, button: OtherButton) {
        if opens_inspector(button) {
            return;
        }
        self.sync_mouse_position(pos);
        self.set_mouse_button_state(button.name(), false);
        self.release_other_button(Some(pos), button);
        self.fire_global_mouse_event(button.name(), false);
    }

    pub(super) fn handle_other_button_up_outside(&mut self, button: OtherButton) {
        let is_down = {
            let env = self.env.borrow();
            let state = env.state().borrow();
            state.mouse_buttons.is_down(Some(button.name()))
        };
        if is_down {
            self.set_mouse_button_state(button.name(), false);
            self.handle_mouse_leave();
            self.release_other_button(None, button);
            self.fire_global_mouse_event(button.name(), false);
        }
    }

    fn release_other_button(&mut self, pos: Option<Point>, button: OtherButton) {
        let name = button.name();
        release_edit_box(&self.env.borrow());
        self.release_mouse_key(button.key());
        if self.release_link(pos, name) {
            self.flush_post_script_updates();
            return;
        }
        self.release_world(pos, name);
        let press = self.other_presses.take(button);
        let was_dragging = press.as_ref().is_some_and(|press| press.dragging);
        // In the game the right button lets go of what the cursor holds.
        let clears_cursor = button == OtherButton::Right
            && pos.is_some()
            && !was_dragging
            && self.cursor_holds_item();
        if clears_cursor {
            let _ = self.env.borrow().call_global("ClearCursor", &[]);
        }
        let released_on = pos.and_then(|pos| self.hit_test_mouse_button(pos, name, false));
        let targets = self.drop_targets(released_on, pos, name);
        if was_dragging {
            self.last_button_click = None;
            self.finish_drag(&targets);
        } else {
            let mut pressed = Vec::new();
            if let Some(press) = &press {
                pressed.push(press.frame);
                pressed.extend(&press.beneath);
            }
            let clicked = if clears_cursor { &[][..] } else { &targets };
            self.release_on_frames(&pressed, clicked, name, button.iced());
        }
        if let Some(press) = press {
            self.let_go_beneath(&press.beneath);
            self.clear_pressed_frame();
        }
        self.flush_post_script_updates();
        if !clears_cursor && let Some(pos) = pos {
            self.update_hovered_frame(pos, true);
        }
    }

    /// No frame wants the button or the wheel: the key binding of that name runs, if there is one.
    pub(super) fn press_mouse_key(&mut self, key: &str) {
        let pressed = self.env.borrow().send_key_down(key, None);
        if let Err(error) = pressed {
            self.log_messages.push(format!("Key {key}: {error}"));
        }
        self.flush_post_script_updates();
    }

    pub(super) fn release_mouse_key(&self, key: &str) {
        self.env.borrow().send_key_up(key);
    }

    /// `dy`: lines of a wheel, up is positive.
    pub(super) fn handle_scroll(&mut self, _dx: f32, dy: f32) {
        let steps = self.wheel_rest.add(dy);
        for _ in 0..steps.abs() {
            self.turn_wheel(if steps > 0 { 1.0 } else { -1.0 });
        }
    }

    /// A trackpad moved the content by so many pixels.
    pub(super) fn handle_pixel_scroll(&mut self, dy: f32) {
        self.handle_scroll(0.0, dy / self.window_scale.get() / POINTS_PER_STEP);
    }

    fn turn_wheel(&mut self, step: f32) {
        if self.mouse_position.is_none() {
            return;
        }
        if self.fire_mouse_wheel(step) {
            self.invalidate_after_lua_mutation();
            return;
        }
        let key = if step > 0.0 {
            "MOUSEWHEELUP"
        } else {
            "MOUSEWHEELDOWN"
        };
        self.press_mouse_key(key);
        self.release_mouse_key(key);
        self.flush_post_script_updates();
    }
}

/// The right button, which most tests use.
#[cfg(test)]
impl App {
    pub(super) fn handle_right_mouse_down(&mut self, pos: Point) {
        self.handle_other_button_down(pos, OtherButton::Right);
    }

    pub(super) fn handle_right_mouse_up(&mut self, pos: Point) {
        self.handle_other_button_up(pos, OtherButton::Right);
    }

    pub(super) fn handle_right_mouse_up_outside(&mut self) {
        self.handle_other_button_up_outside(OtherButton::Right);
    }
}

#[cfg(test)]
#[path = "mouse_button_tests.rs"]
mod tests;
