//! The text of an EditBox in lines, with the place of every letter. Shaped and placed like a
//! FontString, which draws it.

use std::ops::Range;

<<<<<<< ce63f9166c312ce47db5a1c9aeb37959fedffe5d
use super::font::{WowFontSystem, spaced_text_height};
use crate::widget::{TextJustify, TextOutline};

/// Sizes are in screen units.
pub(crate) struct EditBoxTextRequest<'a> {
    /// The text as it shows, without its codes.
    pub text: &'a str,
    pub font_path: Option<&'a str>,
    pub font_size: f32,
    pub outline: TextOutline,
    /// The width at which lines break.
    pub wrap_width: Option<f32>,
    /// The width in which lines are aligned.
    pub width: f32,
    pub justify_h: TextJustify,
    pub spacing: f32,
    pub smooth_scaling: bool,
=======
use super::font::{LineRule, WowFontSystem, line_height, spaced_text_height};
use crate::widget::TextJustify;

pub(crate) struct EditBoxLayoutRequest<'a> {
    /// Raw logical text, before WoW markup processing.
    pub(crate) text: &'a str,
    pub(crate) font_path: Option<&'a str>,
    /// Actual pixel size; no additional UI scale is applied here.
    pub(crate) font_size: f32,
    pub(crate) content_width: f32,
    pub(crate) content_height: f32,
    pub(crate) word_wrap: bool,
    pub(crate) line_spacing: f32,
    pub(crate) rule: LineRule,
    pub(crate) justify_h: TextJustify,
    pub(crate) justify_v: TextJustify,
    pub(crate) cursor_scalar: usize,
>>>>>>> 93e99daa8cfe8803d7dfdef9794b9b8b6307e151
}

/// One line as it is drawn. Lengths are in units of the edit box.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct EditBoxLine {
    /// The bytes of the shown text in the line. A line break is in none.
    pub bytes: Range<usize>,
    pub left: f32,
    pub top: f32,
    /// For every letter its first byte and where it starts, from `left` on. At last the end.
    edges: Vec<(usize, f32)>,
}

#[derive(Debug, Default)]
pub struct EditBoxLines {
    pub lines: Vec<EditBoxLine>,
    /// The height of a letter, and so of the cursor.
    pub line_height: f32,
    /// The height of all lines with the space between them.
    pub height: f32,
}

impl EditBoxLine {
    /// Where the letter that has a byte starts, from `left` on.
    pub fn x(&self, byte: usize) -> f32 {
        let after = self.edges.partition_point(|(start, _)| *start <= byte);
        self.edges[after.saturating_sub(1)].1
    }

    pub fn width(&self) -> f32 {
        self.edges.last().map_or(0.0, |(_, end)| *end)
    }

    /// The first letter that starts at or behind a place.
    pub fn first_letter_from(&self, x: f32) -> usize {
        let index = self.edges.partition_point(|(_, start)| *start < x);
        self.edges[index.min(self.edges.len() - 1)].0
    }

    /// The last letter edge at or before a place.
    pub fn last_edge_before(&self, x: f32) -> usize {
        let after = self.edges.partition_point(|(_, start)| *start <= x);
        self.edges[after.saturating_sub(1)].0
    }

    /// The letter edge that is nearest to a place.
    pub fn nearest_edge(&self, x: f32) -> usize {
        let after = self.edges.partition_point(|(_, start)| *start < x);
        let before = self.edges[after.saturating_sub(1)];
        let after = self.edges[after.min(self.edges.len() - 1)];
        if x - before.1 < after.1 - x {
            before.0
        } else {
            after.0
        }
    }
}

impl EditBoxLines {
    /// The line that a byte is in. Where a line wraps, that is the lower one.
    pub fn line_of(&self, byte: usize) -> usize {
        let after = self.lines.partition_point(|line| line.bytes.start <= byte);
        after.saturating_sub(1)
    }

    /// The last byte of a line at which the cursor still stands in it.
    pub fn end_of(&self, index: usize) -> usize {
        let line = &self.lines[index];
        let wraps =
            (self.lines.get(index + 1)).is_some_and(|next| next.bytes.start == line.bytes.end);
        match line.edges.as_slice() {
            [.., last, _] if wraps => last.0,
            _ => line.bytes.end,
        }
    }

    /// The line at a height, the first or last one outside of the text.
    pub fn line_at(&self, y: f32) -> usize {
        let after = self.lines.partition_point(|line| line.top <= y);
        after.saturating_sub(1)
    }

    /// The bytes of a single line that have room, when they started at `start` so far. That
    /// changes as little as the cursor needs. INFERRED: and so that no room stays empty, as in
    /// other programs. Several lines show whole.
    pub fn visible_part(&self, start: usize, cursor: usize, room: f32) -> Option<Range<usize>> {
        let [line] = self.lines.as_slice() else {
            return None;
        };
        if line.width() <= room {
            return Some(line.bytes.clone());
        }
        let mut start = start.min(cursor);
        if line.x(cursor) - line.x(start) > room {
            start = line.first_letter_from(line.x(cursor) - room);
        }
        start = start.min(line.first_letter_from(line.width() - room));
        let end = line.last_edge_before(line.x(start) + room);
        Some(start..end.max(start))
    }

    pub fn storage_estimate_bytes(&self) -> usize {
        let edges: usize = self.lines.iter().map(|line| line.edges.capacity()).sum();
        self.lines.capacity() * std::mem::size_of::<EditBoxLine>()
            + edges * std::mem::size_of::<(usize, f32)>()
    }
}

/// `scale` is the number of screen units in a unit of the edit box.
pub(crate) fn editbox_lines(
    fonts: &mut WowFontSystem,
    request: &EditBoxTextRequest<'_>,
    scale: f32,
) -> Option<EditBoxLines> {
    let metrics = fonts.text_metrics(request.font_size, request.smooth_scaling)?;
    let buffer = fonts.text_buffer(
        request.text,
        request.font_path,
        metrics,
        request.smooth_scaling,
        (request.wrap_width, None),
    );
    let raster_scale = fonts.raster_scale();
    let whole_pixels = |size: f32| (size * raster_scale).round() / raster_scale;
    let pitch = whole_pixels(metrics.line_height) + whole_pixels(request.spacing);
    let mut lines = Vec::new();
    let mut paragraph = 0;
    let mut paragraph_start = 0;
    for run in buffer.layout_runs() {
        while paragraph < run.line_i {
            let line = &buffer.lines[paragraph];
            paragraph_start += line.text().len() + line.ending().as_str().len();
            paragraph += 1;
        }
        let edges = letter_edges(&run, paragraph_start, request.outline, raster_scale);
        let room = request.width - fonts.aligned_line_width(&run) / raster_scale;
        lines.push(EditBoxLine {
            bytes: edges[0].0..edges[edges.len() - 1].0,
            left: justify_offset(request.justify_h, room) / scale,
            top: lines.len() as f32 * pitch / scale,
            edges: edges
                .into_iter()
                .map(|(byte, x)| (byte, x / scale))
                .collect(),
        });
    }
    let without_spacing = lines.len() as f32 * metrics.line_height;
    Some(EditBoxLines {
        height: spaced_text_height(without_spacing, lines.len(), request.spacing) / scale,
        line_height: metrics.line_height / scale,
        lines,
    })
}

<<<<<<< ce63f9166c312ce47db5a1c9aeb37959fedffe5d
fn letter_edges(
    run: &cosmic_text::LayoutRun<'_>,
    paragraph_start: usize,
    outline: TextOutline,
    raster_scale: f32,
) -> Vec<(usize, f32)> {
    let mut edges = Vec::with_capacity(run.glyphs.len() + 1);
    let mut end = (paragraph_start, 0.0);
    for (index, glyph) in run.glyphs.iter().enumerate() {
        let extra = |glyphs: usize| glyphs as f32 * outline.advance_in_pixels() / raster_scale;
        let left = glyph.x + extra(index);
        let right = glyph.x + glyph.w + extra(index + 1);
        let sides = if glyph.level.is_rtl() {
            (right, left)
        } else {
            (left, right)
        };
        edges.push((paragraph_start + glyph.start, sides.0));
        if paragraph_start + glyph.end >= end.0 {
            end = (paragraph_start + glyph.end, sides.1);
=======
fn read_cursor_geometry(
    buffer: &mut Buffer,
    request: &EditBoxLayoutRequest<'_>,
    visible: &str,
    line_height: f32,
) -> Option<(f32, f32, f32)> {
    let prefix_bytes = visible_cursor_prefix_bytes(request, visible)?;
    let cursor = cursor_at_visible_byte(buffer, prefix_bytes)?;
    let mut editor = Editor::new(buffer);
    editor.set_cursor(cursor);
    let position = editor.cursor_position()?;
    editor.with_buffer(|buffer| positioned_caret(buffer, request, cursor, position, line_height))
}

fn valid_line_height(fonts: &WowFontSystem, request: &EditBoxLayoutRequest<'_>) -> Option<f32> {
    if fonts.font_system.db().faces().next().is_none() {
        return None;
    }
    let line_height = line_height(request.font_size, request.rule)?;
    let dimensions = [
        line_height,
        request.content_width,
        request.content_height,
        request.line_spacing,
    ];
    if line_height <= 0.0 || dimensions.iter().any(|value| !value.is_finite()) {
        return None;
    }
    Some(line_height)
}

fn visible_cursor_prefix_bytes(request: &EditBoxLayoutRequest<'_>, visible: &str) -> Option<usize> {
    let raw_boundary = request
        .text
        .char_indices()
        .nth(request.cursor_scalar)
        .map_or(request.text.len(), |(byte, _)| byte);
    let prefix = super::strip_wow_markup(&request.text[..raw_boundary]);
    visible.starts_with(&prefix).then_some(prefix.len())
}

fn shape_content(
    fonts: &mut WowFontSystem,
    request: &EditBoxLayoutRequest<'_>,
    visible: &str,
    line_height: f32,
) -> Buffer {
    let width = if request.word_wrap && request.content_width > 0.0 {
        request.content_width
    } else {
        10000.0 // Same shaping width as glyph.rs, including its default wrap mode.
    };
    let attrs = fonts.attrs_owned(request.font_path);
    let metrics = Metrics::new(request.font_size, line_height);
    let mut buffer = Buffer::new(&mut fonts.font_system, metrics);
    buffer.set_size(&mut fonts.font_system, Some(width), None);
    buffer.set_text(
        &mut fonts.font_system,
        visible,
        &attrs.as_attrs(),
        Shaping::Advanced,
        None,
    );
    buffer.shape_until_scroll(&mut fonts.font_system, true);
    buffer
}

fn cursor_at_visible_byte(buffer: &Buffer, mut byte: usize) -> Option<Cursor> {
    for (line_index, line) in buffer.lines.iter().enumerate() {
        let text_length = line.text().len();
        let ending_length = line.ending().as_str().len();
        if byte <= text_length {
            return Some(Cursor::new(line_index, byte));
>>>>>>> 93e99daa8cfe8803d7dfdef9794b9b8b6307e151
        }
    }
    edges.push(end);
    edges.sort_by_key(|(byte, _)| *byte);
    edges.dedup_by_key(|(byte, _)| *byte);
    edges
}

pub(crate) fn justify_offset(justify: TextJustify, room: f32) -> f32 {
    match justify {
        TextJustify::Left => 0.0,
        TextJustify::Center => room / 2.0,
        TextJustify::Right => room,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines_of(text: &str, wrap_width: Option<f32>) -> EditBoxLines {
        let request = EditBoxTextRequest {
            text,
            font_path: None,
            font_size: 14.0,
            outline: TextOutline::None,
            wrap_width,
            width: wrap_width.unwrap_or(100.0),
            justify_h: TextJustify::Left,
            spacing: 2.0,
            smooth_scaling: false,
        };
        editbox_lines(&mut WowFontSystem::new_without_casc(), &request, 0.5).unwrap()
    }

    #[test]
    fn every_letter_has_its_place() {
        let text = lines_of("aé b", None);
        assert_eq!(text.lines.len(), 1);
        let line = &text.lines[0];
        assert_eq!(line.bytes, 0..5);
        let places: Vec<f32> = [0, 1, 3, 4, 5].iter().map(|byte| line.x(*byte)).collect();
        assert!(
            places.is_sorted_by(|left, right| left < right),
            "{places:?}"
        );
        assert_eq!(line.x(2), line.x(1), "inside of a letter");
        assert_eq!(line.width(), line.x(5));
        let middle = (line.x(1) + line.x(3)) / 2.0;
        assert_eq!(line.nearest_edge(middle - 0.1), 1);
        assert_eq!(line.nearest_edge(middle + 0.1), 3);
        assert_eq!((line.nearest_edge(-9.0), line.nearest_edge(999.0)), (0, 5));
        assert_eq!(line.last_edge_before(middle), 1);
        assert_eq!(line.first_letter_from(middle), 3);
        assert_eq!((text.line_height, text.height), (28.0, 28.0));
    }

    #[test]
    fn an_empty_text_and_an_empty_last_line_have_a_place_for_the_cursor() {
        let text = lines_of("", None);
        assert_eq!((text.lines.len(), text.lines[0].x(0)), (1, 0.0));
        let text = lines_of("ab\n\ncd\n", None);
        let bytes: Vec<_> = text.lines.iter().map(|line| line.bytes.clone()).collect();
        assert_eq!(bytes, [0..2, 3..3, 4..6, 7..7]);
        let tops: Vec<_> = text.lines.iter().map(|line| line.top).collect();
        assert_eq!(tops, [0.0, 32.0, 64.0, 96.0]);
        assert_eq!(text.height, 124.0);
        let lines_of_bytes: Vec<_> = (0..=7).map(|byte| text.line_of(byte)).collect();
        assert_eq!(lines_of_bytes, [0, 0, 0, 1, 2, 2, 2, 3]);
        assert_eq!(
            (text.line_at(-5.0), text.line_at(33.0), text.line_at(999.0)),
            (0, 1, 3)
        );
    }

    #[test]
    fn a_line_that_is_too_long_follows_the_cursor() {
        let text = "abcdefghijklmnopqrstuvwxyz";
        let lines = lines_of(text, None);
        let line = &lines.lines[0];
        let room = line.x(10);
        let part = |start, cursor| lines.visible_part(start, cursor, room).unwrap();
        assert_eq!(part(0, 0), 0..10);
        assert_eq!(part(0, 10), 0..10);
        let moved = part(0, 20);
        assert!(moved.start > 0 && moved.end == 20, "{moved:?}");
        assert_eq!(part(moved.start, moved.start + 1).start, moved.start);
        assert_eq!(part(moved.start, 3).start, 3);
        let last = part(0, 26);
        assert_eq!(last.end, 26);
        assert_eq!(part(24, 25), last, "no empty room behind the end");
        assert_eq!(part(0, 0), 0..10);
        assert_eq!(lines.visible_part(0, 5, 0.0), Some(5..5));
        assert_eq!(lines.visible_part(0, 26, line.width()), Some(0..26));
        assert_eq!(lines_of("a\nb", None).visible_part(0, 0, 1.0), None);
    }

    #[test]
    fn a_wrapped_line_starts_with_its_next_word() {
        let text = lines_of("some words that are long", Some(60.0));
        assert!(text.lines.len() > 2);
        for pair in text.lines.windows(2) {
            assert!(pair[0].bytes.end <= pair[1].bytes.start);
            assert_eq!(
                text.line_of(pair[1].bytes.start),
                text.line_of(pair[0].bytes.start) + 1
            );
        }
        for line in &text.lines {
            assert!(!"some words that are long"[line.bytes.start..].starts_with(' '));
            assert!(line.width() * 0.5 <= 61.0);
        }
    }
}
