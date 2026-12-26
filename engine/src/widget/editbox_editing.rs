//! How the text of an edit box changes: what is typed replaces the selection, a link stays whole,
//! and the limits cut off what is too long. The rules are those of the client 3.3.5 (whoa,
//! `CSimpleEditBox`), see docs/specs/editbox-editing.md.

use std::ops::Range;

use sim_render::cursor_stops::{cursor_stops, letter_stops, link_around, with_whole_links};

use super::Frame;
use crate::render::strip_wow_markup;

impl Frame {
    pub(crate) fn editbox_text(&self) -> &str {
        self.text.as_deref().unwrap_or_default()
    }

    pub(crate) fn editbox_cursor(&self) -> usize {
        self.editbox_cursor_pos.max(0) as usize
    }

    /// Move the cursor. With `select`, the selection grows from its other end; without it,
    /// nothing stays selected.
    pub(crate) fn move_editbox_cursor(&mut self, position: usize, select: bool) {
        let cursor = self.editbox_cursor();
        let anchor = match self.editbox_selection() {
            Some(selection) if selection.start == cursor => selection.end,
            Some(selection) => selection.start,
            None => cursor,
        };
        let selection = (anchor.min(position) as i32, anchor.max(position) as i32);
        self.editbox_highlight_range = (select && selection.0 < selection.1).then_some(selection);
        self.editbox_cursor_pos = position as i32;
    }

    /// What the selection copies. INFERRED: the text as it shows, without its codes, since
    /// lines that chat addons color arrive without them in other programs.
    pub(crate) fn selected_editbox_text(&self) -> Option<String> {
        let selection = self.editbox_selection()?;
        let text = self.editbox_text();
        (!self.editbox_password).then(|| strip_wow_markup(&text[byte_range(text, selection)]))
    }

    /// Where typing goes on in a text that has just been set.
    pub(crate) fn put_editbox_cursor_at_end(&mut self) {
        self.editbox_highlight_range = None;
        self.editbox_cursor_pos = self.editbox_text().chars().count() as i32;
    }

    /// Insert text in place of the selection. False: the edit box does not take it. `by_user`
    /// becomes the argument of `OnTextChanged`; `None` keeps that of an earlier change.
    pub(crate) fn insert_into_editbox(&mut self, text: &str, by_user: Option<bool>) -> bool {
        if self.is_editbox_cursor_in_link() {
            return false;
        }
        if let Some(selection) = self.take_editbox_selection() {
            self.delete_from_editbox(selection, by_user);
        }
        if !text.chars().all(|letter| self.takes_editbox_letter(letter)) {
            return false;
        }
        let cursor = self.editbox_cursor();
        self.replace_editbox_text(cursor..cursor, text, by_user);
        true
    }

    /// Delete a part of the text, and the links that it touches as a whole.
    pub(crate) fn delete_from_editbox(&mut self, letters: Range<usize>, by_user: Option<bool>) {
        let letters = with_whole_links(&cursor_stops(self.editbox_text()), letters);
        self.replace_editbox_text(letters, "", by_user);
    }

    /// INFERRED: the full range has negative numbers and fractions.
    pub(crate) fn takes_editbox_letter(&self, letter: char) -> bool {
        let is_sign = self.editbox_numeric_full_range && matches!(letter, '-' | '.');
        let is_numeric = self.editbox_numeric || self.editbox_numeric_full_range;
        let is_number = letter.is_ascii_digit() || is_sign;
        (!is_numeric || is_number) && (!self.editbox_alphabetic_only || letter.is_alphabetic())
    }

    /// The part of a text that the limits allow. A link that does not fit is left out.
    pub(crate) fn allowed_editbox_text<'a>(&self, text: &'a str) -> &'a str {
        let limit = |limit: i32| usize::try_from(limit).ok().filter(|limit| *limit > 0);
        // The zero at the end of a text counts as a byte (whoa, `CSimpleEditBox::LoadXML`).
        let max_bytes = limit(self.editbox_max_bytes).map_or(usize::MAX, |limit| limit - 1);
        let max_letters = limit(self.editbox_max_letters).unwrap_or(usize::MAX);
        let max_shown = limit(self.editbox_visible_text_byte_limit).unwrap_or(usize::MAX);
        if text.len() <= max_bytes.min(max_letters).min(max_shown) {
            return text;
        }
        let mut rest = text.chars();
        let (mut end, mut bytes, mut shown, mut letters) = (0, 0, 0, 0);
        for stop in letter_stops(text).iter().skip(1) {
            let step = rest.by_ref().take(stop.position - end);
            bytes += step.map(char::len_utf8).sum::<usize>();
            letters += usize::from(stop.shown > shown);
            shown = stop.shown;
            let counted = if self.editbox_count_invisible_letters {
                stop.position
            } else {
                letters
            };
            if bytes > max_bytes || counted > max_letters || shown > max_shown {
                break;
            }
            end = stop.position;
        }
        let link = link_around(&cursor_stops(text), end);
        let end = link.map_or(end, |link| link.start);
        &text[..byte_range(text, 0..end).end]
    }

    fn is_editbox_cursor_in_link(&self) -> bool {
        let text = self.editbox_text();
        text.contains("|H") && link_around(&cursor_stops(text), self.editbox_cursor()).is_some()
    }

    fn replace_editbox_text(&mut self, letters: Range<usize>, text: &str, by_user: Option<bool>) {
        if letters.is_empty() && text.is_empty() {
            return;
        }
        let mut changed = self.text.take().unwrap_or_default();
        let bytes = byte_range(&changed, letters);
        let cursor = changed[..bytes.start].chars().count() + text.chars().count();
        changed.replace_range(bytes, text);
        let allowed = self.allowed_editbox_text(&changed).len();
        changed.truncate(allowed);
        self.editbox_cursor_pos = cursor.min(changed.chars().count()) as i32;
        self.text_stripped = Some(strip_wow_markup(&changed));
        self.text_segments.clear();
        self.text = Some(changed);
        self.mark_editbox_text_changed(by_user);
    }
}

/// The bytes of a range of letters.
pub(crate) fn byte_range(text: &str, letters: Range<usize>) -> Range<usize> {
    let byte = |letter| {
        let mut letters = text.char_indices();
        letters.nth(letter).map_or(text.len(), |(byte, _)| byte)
    };
    byte(letters.start)..byte(letters.end)
}

#[cfg(test)]
mod tests {
    use super::*;

    const LINK: &str = "|cffa335ee|Hitem:19019|h[Thunderfury]|h|r";

    fn edit_box(text: &str) -> Frame {
        let mut frame = Frame::default();
        frame.text = Some(text.to_string());
        frame.put_editbox_cursor_at_end();
        frame
    }

    fn state(frame: &Frame) -> (&str, usize, Option<Range<usize>>) {
        let selection = frame.editbox_selection();
        (frame.editbox_text(), frame.editbox_cursor(), selection)
    }

    #[test]
    fn the_selection_grows_from_its_other_end() {
        let mut frame = edit_box("abcdef");
        frame.move_editbox_cursor(4, false);
        frame.move_editbox_cursor(2, true);
        assert_eq!(state(&frame), ("abcdef", 2, Some(2..4)));
        frame.move_editbox_cursor(5, true);
        assert_eq!(state(&frame), ("abcdef", 5, Some(4..5)));
        frame.move_editbox_cursor(4, true);
        assert_eq!(state(&frame), ("abcdef", 4, None));
        frame.move_editbox_cursor(6, true);
        frame.move_editbox_cursor(5, false);
        assert_eq!(state(&frame), ("abcdef", 5, None));
    }

    #[test]
    fn typed_text_replaces_the_selection() {
        let mut frame = edit_box("één");
        frame.move_editbox_cursor(1, true);
        assert!(frame.insert_into_editbox("xy", Some(true)));
        assert_eq!(state(&frame), ("éxy", 3, None));
        assert_eq!(frame.text_stripped.as_deref(), Some("éxy"));
        frame.move_editbox_cursor(0, true);
        assert!(frame.insert_into_editbox("", None));
        assert_eq!(state(&frame), ("", 0, None));
    }

    #[test]
    fn a_link_stays_whole() {
        let text = format!("a{LINK}b");
        let mut frame = edit_box(&text);
        frame.move_editbox_cursor(20, false);
        assert!(!frame.insert_into_editbox("x", Some(true)));
        assert_eq!(state(&frame), (text.as_str(), 20, None));
        frame.delete_from_editbox(19..20, Some(true));
        assert_eq!(state(&frame), ("ab", 1, None));
    }

    #[test]
    fn numbers_and_letters_only() {
        let mut frame = edit_box("1");
        frame.editbox_numeric = true;
        assert!(!frame.insert_into_editbox("-", Some(true)));
        assert!(frame.insert_into_editbox("2", Some(true)));
        frame.editbox_numeric_full_range = true;
        assert!(frame.insert_into_editbox(".5", Some(true)));
        assert_eq!(state(&frame), ("12.5", 4, None));
        let mut frame = edit_box("");
        frame.editbox_alphabetic_only = true;
        assert!(!frame.insert_into_editbox("1", Some(true)));
        assert!(frame.insert_into_editbox("é", Some(true)));
    }

    #[test]
    fn limits_cut_off_the_end() {
        let mut frame = edit_box("abcd");
        frame.editbox_max_letters = 5;
        frame.move_editbox_cursor(1, false);
        assert!(frame.insert_into_editbox("xy", Some(true)));
        assert_eq!(state(&frame), ("axybc", 3, None));
        frame.editbox_max_bytes = 4;
        assert_eq!(frame.allowed_editbox_text("ab"), "ab");
        assert_eq!(frame.allowed_editbox_text("abcé"), "abc");
        assert_eq!(frame.allowed_editbox_text("aéé"), "aé");
    }

    #[test]
    fn letters_that_do_not_show_do_not_count() {
        let mut frame = edit_box("");
        frame.editbox_max_letters = 15;
        let text = format!("a{LINK}bc");
        assert_eq!(frame.allowed_editbox_text(&text), format!("a{LINK}b"));
        frame.editbox_max_letters = 13;
        assert_eq!(frame.allowed_editbox_text(&text), "a");
        frame.editbox_max_letters = 15;
        frame.editbox_count_invisible_letters = true;
        assert_eq!(frame.allowed_editbox_text(&text), "a");
        frame.editbox_max_letters = 0;
        frame.editbox_visible_text_byte_limit = 14;
        assert_eq!(frame.allowed_editbox_text(&text), format!("a{LINK}"));
    }
}
