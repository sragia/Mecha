use iced::widget::shader;
use iced::{Point, Rectangle, Size, mouse};

use super::super::Message;
use super::super::mouse_buttons::OtherButton;
use super::super::state::CanvasMessage;

/// Map a mouse event to a canvas message action.
pub(super) fn handle_mouse_event(
    mouse_event: &mouse::Event,
    bounds: Rectangle,
    cursor: mouse::Cursor,
    scene_size: Option<Size>,
) -> Option<shader::Action<Message>> {
    let to_scene = |position: Point| {
        scene_size.map_or(position, |size| {
            Point::new(
                position.x / bounds.width * size.width,
                position.y / bounds.height * size.height,
            )
        })
    };
    let cursor_position = || cursor.position_in(bounds).map(to_scene);

    match mouse_event {
        mouse::Event::CursorMoved { position } => {
            let covered_by_controls = cursor.is_levitating();
            let message = if bounds.contains(*position) && !covered_by_controls {
                let local = Point::new(position.x - bounds.x, position.y - bounds.y);
                CanvasMessage::MouseMove(to_scene(local))
            } else {
                CanvasMessage::MouseLeave
            };
            publish_canvas_event(message)
        }
        mouse::Event::CursorLeft => publish_canvas_event(CanvasMessage::MouseLeave),
        mouse::Event::ButtonPressed(button) => handle_button_pressed(*button, cursor_position()),
        mouse::Event::ButtonReleased(button) => handle_button_released(*button, cursor_position()),
        mouse::Event::WheelScrolled { delta } if scene_size.is_none() || cursor.is_over(bounds) => {
            publish_scroll_event(delta)
        }
        _ => None,
    }
}

fn handle_button_pressed(
    button: mouse::Button,
    position: Option<Point>,
) -> Option<shader::Action<Message>> {
    let position = position?;
    let message = match button {
        mouse::Button::Left => CanvasMessage::MouseDown(position),
        _ => CanvasMessage::OtherButtonDown(position, OtherButton::from_iced(button)?),
    };
    publish_canvas_event(message)
}

fn handle_button_released(
    button: mouse::Button,
    position: Option<Point>,
) -> Option<shader::Action<Message>> {
    let message = match (button, position) {
        (mouse::Button::Left, Some(position)) => CanvasMessage::MouseUp(position),
        (button, Some(position)) => {
            CanvasMessage::OtherButtonUp(position, OtherButton::from_iced(button)?)
        }
        (button, None) => CanvasMessage::mouse_up_outside(button)?,
    };
    publish_canvas_event(message)
}

fn publish_scroll_event(delta: &mouse::ScrollDelta) -> Option<shader::Action<Message>> {
    let message = match *delta {
        mouse::ScrollDelta::Lines { y, .. } => Message::Scroll(0.0, wheel_lines(y)),
        mouse::ScrollDelta::Pixels { y, .. } => Message::PixelScroll(y),
    };
    Some(shader::Action::publish(message))
}

/// macOS sends one event for each notch of a wheel and accelerates its lines: 0.1 for a slow
/// one, 5 and more for a quick one. The other systems send whole lines, or parts of one for a
/// wheel without notches.
fn wheel_lines(y: f32) -> f32 {
    if cfg!(target_os = "macos") && y != 0.0 {
        y.signum()
    } else {
        y
    }
}

fn publish_canvas_event(message: CanvasMessage) -> Option<shader::Action<Message>> {
    Some(shader::Action::publish(Message::CanvasEvent(message)))
}
