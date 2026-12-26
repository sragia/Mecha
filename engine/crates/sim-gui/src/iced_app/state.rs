//! State structs for the iced application.

use iced::{Point, mouse};

use super::mouse_buttons::OtherButton;

/// Inspector panel state for editing frame properties.
#[derive(Default, Clone)]
pub struct InspectorState {
    pub width: String,
    pub height: String,
    pub alpha: String,
    pub frame_level: String,
    pub visible: bool,
    pub mouse_enabled: bool,
}

/// Canvas-specific messages.
#[derive(Debug, Clone)]
pub enum CanvasMessage {
    MouseMove(Point),
    MouseLeave,
    MouseDown(Point),
    MouseUp(Point),
    MouseUpOutside,
    OtherButtonDown(Point, OtherButton),
    OtherButtonUp(Point, OtherButton),
    OtherButtonUpOutside(OtherButton),
}

impl CanvasMessage {
    pub(super) fn mouse_up_outside(button: mouse::Button) -> Option<Self> {
        match button {
            mouse::Button::Left => Some(Self::MouseUpOutside),
            _ => OtherButton::from_iced(button).map(Self::OtherButtonUpOutside),
        }
    }
}
