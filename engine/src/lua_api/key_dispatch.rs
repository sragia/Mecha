//! Keys: `routing` finds out who gets a key, `edit_box` types into edit boxes. The rules of
//! edit boxes that were compared with clients are in `docs/specs/editbox-keys.md`.

pub(crate) mod admin;
mod edit_box;
mod routing;
mod wrath;

use super::env::WowLuaEnv;
use super::script_helpers::call_error_handler_state;
use crate::Result;
use crate::key_names::KeyChord;
use rilua::LuaApiMut;
use routing::{press_key, release_key, release_keys, repeat_key};

pub(crate) fn normalized_key_name(key: &str) -> String {
    if let Some(control_key) = crate::key_names::ascii_control_key_to_letter(key) {
        return format!("CTRL-{control_key}");
    }
    key.to_ascii_uppercase()
}

impl WowLuaEnv {
    /// Press and release a key. `text` is what the key types. Without it, a letter, a digit
    /// or a sign types itself.
    pub fn send_key_press(&self, key: &str, text: Option<&str>) -> Result<()> {
        self.with_host_input_operation(|| {
            let result = self.send_key_down(key, text);
            self.send_key_up(key);
            result
        })
    }

    /// Press a key, which stays down until `send_key_up`. Its name may carry modifiers, such
    /// as `SHIFT-1`: those that are not held yet go down and up with the key.
    pub fn send_key_down(&self, key: &str, text: Option<&str>) -> Result<()> {
        self.with_host_input_operation(|| press_key(self.lua.borrow_mut().state_mut(), key, text))
    }

    /// The repeat of a held key. INFERRED: it edits the text of the edit box that took the
    /// key and does nothing else.
    pub fn send_key_repeat(&self, key: &str, text: Option<&str>) -> Result<()> {
        self.with_host_input_operation(|| repeat_key(self.lua.borrow_mut().state_mut(), key, text))
    }

    /// Whether a key pastes into the edit box that has the focus.
    pub fn key_pastes(&self, key: &str) -> bool {
        let chord = KeyChord::parse(&normalized_key_name(key));
        let sim = self.state().borrow();
        edit_box::pastes(&chord) && routing::focused_edit_box(&sim).is_some()
    }

    /// What `key_pastes` keys paste from now on.
    pub fn set_clipboard(&self, text: Option<String>) {
        self.state().borrow_mut().clipboard.last_text = text;
    }

    /// What the client copied since the last call.
    pub fn take_copied_text(&self) -> Option<String> {
        let is_new = self.state().borrow().clipboard.is_new;
        is_new.then(|| self.state().borrow_mut().clipboard.take_new())?
    }

    /// Let go of all keys that are down.
    pub fn release_keys(&self) -> Result<()> {
        self.with_host_input_operation(|| release_keys(self.lua.borrow_mut().state_mut()))
    }

    /// Let go of a key.
    pub fn send_key_up(&self, key: &str) {
        let released =
            self.with_host_input_operation(|| release_key(self.lua.borrow_mut().state_mut(), key));
        if let Err(error) = released {
            let mut lua = self.lua.borrow_mut();
            call_error_handler_state(lua.state_mut(), &error.to_string());
        }
    }
}
