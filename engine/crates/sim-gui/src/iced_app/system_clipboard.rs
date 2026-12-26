//! The clipboard of the system, which the client shares while somebody sees its window.

use iced::Task;

use super::app::App;
use super::{Message, hidden_window};

impl App {
    /// A key that pastes into an edit box needs the text from the system first.
    pub(super) fn read_clipboard_for(&self, key: &str) -> Option<Task<Message>> {
        if hidden_window::is_wanted() || !self.env.borrow().key_pastes(key) {
            return None;
        }
        let key = key.to_string();
        Some(iced::clipboard::read().map(move |text| Message::Paste(key.clone(), text)))
    }

    /// The key may be up again by now, so it goes down and up at once.
    pub(super) fn paste(&mut self, key: &str, text: Option<String>) -> Task<Message> {
        self.send_keys(|env| {
            env.set_clipboard(text);
            env.send_key_press(key, None)
        })
    }

    /// Give the system what the client copied.
    pub(super) fn share_copied_text(&self) -> Task<Message> {
        if hidden_window::is_wanted() {
            return Task::none();
        }
        let copied = self.env.borrow().take_copied_text();
        copied.map_or_else(Task::none, iced::clipboard::write)
    }
}
