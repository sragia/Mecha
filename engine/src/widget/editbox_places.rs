//! Where the cursor of an edit box goes with the keys for lines and with the mouse. The lines
//! are those of the last update (docs/specs/editbox-regions.md).

use sim_render::cursor_stops::cursor_stops;

use super::Frame;
use super::editbox::EditBoxPresentation;
use super::editbox_editing::byte_range;

impl Frame {
    /// The start or the end of the line with the cursor. INFERRED: as in the text fields of the
    /// system.
    pub(crate) fn editbox_line_edge(&self, start: bool) -> usize {
        let edge = self.editbox_presentation.as_ref().and_then(|presentation| {
            let lines = &presentation.lines;
            let index = lines.line_of(self.editbox_cursor_byte());
            let line = lines.lines.get(index)?;
            Some(if start {
                line.bytes.start
            } else {
                lines.end_of(index)
            })
        });
        match edge {
            Some(byte) => self.editbox_letter_at(byte),
            None if start => 0,
            None => self.editbox_text().chars().count(),
        }
    }

    /// The place in the line above or below that is nearest to the cursor. INFERRED: without
    /// such a line the cursor stays.
    pub(crate) fn editbox_letter_in_next_line(&self, above: bool) -> usize {
        let place = self.editbox_presentation.as_ref().and_then(|presentation| {
            let (line, x) = presentation.place_of(self.editbox_cursor_byte())?;
            let next = if above {
                line.checked_sub(1)?
            } else {
                line + 1
            };
            presentation.byte_in_line(next, x)
        });
        place.map_or(self.editbox_cursor(), |byte| self.editbox_letter_at(byte))
    }

    /// The letter at a place of the text region, from its upper left corner on.
    pub(crate) fn editbox_letter_under(&self, (x, y): (f32, f32)) -> usize {
        let byte = self.editbox_presentation.as_ref().and_then(|presentation| {
            let line = presentation.lines.line_at(y);
            presentation.byte_in_line(line, x)
        });
        byte.map_or(0, |byte| self.editbox_letter_at(byte))
    }

    fn editbox_cursor_byte(&self) -> usize {
        self.shown_editbox_byte(self.editbox_cursor())
    }

    /// The letter for a byte of the shown text: the nearest place where the cursor can stand.
    fn editbox_letter_at(&self, byte: usize) -> usize {
        let text = self.editbox_text();
        if self.editbox_password {
            let bytes = text.char_indices().map(|(start, _)| start);
            return bytes.take_while(|start| *start < byte).count();
        }
        let stops = cursor_stops(text);
        let after = stops.partition_point(|stop| stop.shown < byte);
        let before = stops[after.saturating_sub(1)];
        let after = stops[after.min(stops.len() - 1)];
        if byte.saturating_sub(before.shown) < after.shown.saturating_sub(byte) {
            before.position
        } else {
            after.position
        }
    }

    /// The byte of the shown text at which a letter starts.
    pub(super) fn shown_editbox_byte(&self, letter: usize) -> usize {
        let text = self.editbox_text();
        if self.editbox_password {
            byte_range(text, letter..letter).start
        } else {
            sim_render::escapes::shown_bytes_before(text, letter)
        }
    }
}

impl EditBoxPresentation {
    /// The byte of a line that is nearest to a place, which counts from the left edge of the
    /// text region.
    fn byte_in_line(&self, index: usize, x: f32) -> Option<usize> {
        let line = self.lines.lines.get(index)?;
        let (_, start) = self.place_of(line.bytes.start.max(self.visible.start))?;
        let hidden = line.x(self.visible.start.max(line.bytes.start));
        let byte = line.nearest_edge(x - start + hidden);
        let last = self.lines.end_of(index);
        Some(byte.min(last).clamp(self.visible.start, self.visible.end))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::render::editbox_layout::{EditBoxTextRequest, editbox_lines};
    use crate::render::font::WowFontSystem;
    use crate::widget::TextJustify;

    /// An edit box with this text in lines as wide as `width` letters, all of the same width.
    fn edit_box(text: &str, cursor: usize) -> Frame {
        let mut fonts = WowFontSystem::new_without_casc();
        let mut frame = Frame {
            editbox_multi_line: true,
            ..Default::default()
        };
        frame.text = Some(text.to_string());
        frame.move_editbox_cursor(cursor, false);
        let shown = frame.shown_editbox_text();
        let request = EditBoxTextRequest {
            text: &shown,
            font_path: None,
            font_size: 12.0,
            outline: Default::default(),
            width: 1000.0,
            wrap_width: None,
            justify_h: TextJustify::Left,
            spacing: 0.0,
            smooth_scaling: false,
        };
        let presentation = frame.editbox_presentation_mut();
        presentation.lines = editbox_lines(&mut fonts, &request, 1.0).unwrap();
        presentation.visible = 0..shown.len();
        frame
    }

    #[test]
    fn home_and_end_stay_in_the_line() {
        let text = "one\ntwo words\nthree";
        for (cursor, start, end) in [(0, 0, 3), (3, 0, 3), (4, 4, 13), (9, 4, 13), (19, 14, 19)] {
            let frame = edit_box(text, cursor);
            assert_eq!(frame.editbox_line_edge(true), start, "home at {cursor}");
            assert_eq!(frame.editbox_line_edge(false), end, "end at {cursor}");
        }
    }

    #[test]
    fn up_and_down_keep_the_place_in_the_line() {
        let text = "aaaa\naa\naaaa";
        for (cursor, up, down) in [(3, 3, 7), (6, 1, 9), (11, 7, 11), (0, 0, 5)] {
            let frame = edit_box(text, cursor);
            assert_eq!(
                frame.editbox_letter_in_next_line(true),
                up,
                "up at {cursor}"
            );
            assert_eq!(
                frame.editbox_letter_in_next_line(false),
                down,
                "down at {cursor}"
            );
        }
    }

    #[test]
    fn a_colored_letter_is_found_with_its_code() {
        let text = "a|cffff0000b|rc";
        let frame = edit_box(text, 0);
        let letters: Vec<_> = (0..=3).map(|byte| frame.editbox_letter_at(byte)).collect();
        assert_eq!(letters, [0, 1, 14, 15]);
    }
}
