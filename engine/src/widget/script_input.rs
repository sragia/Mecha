/// The input that a script of a frame listens to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScriptInput {
    Mouse,
    MouseWheel,
    Keyboard,
}

impl ScriptInput {
    pub fn of(script: &str) -> Option<Self> {
        match script {
            "OnEnter" | "OnLeave" | "OnMouseDown" | "OnMouseUp" => Some(Self::Mouse),
            "OnMouseWheel" => Some(Self::MouseWheel),
            "OnKeyDown" | "OnKeyUp" | "OnChar" => Some(Self::Keyboard),
            _ => None,
        }
    }
}
