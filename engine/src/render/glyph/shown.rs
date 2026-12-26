//! How much room the text of a widget takes, in the lines that are drawn. The functions of a
//! FontString that measure its text ask here.

use std::borrow::Cow;

use super::inline_emit::{InlineLine, InlineText, InlineTextRun, inline_text, layout_inline_runs};
use super::text_emit::{DrawnText, shape_as_drawn};
use super::{GlyphStyle, TextLayoutCacheRequest};
use crate::render::font::{WowFontSystem, line_height_for_font_size};
use crate::render::inline_markup::has_inline_icons;
use crate::render::widget_text::WidgetTextLayout;
use crate::widget::{Frame, TextOutline};

/// Where the sizes of letters come from.
pub enum Letters<'a> {
    Fonts(&'a mut WowFontSystem),
    /// All letters are equally wide, for environments without fonts, such as most tests.
    Estimated,
}

/// In the units of the bounds.
#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub struct ShownText {
    /// Whether the text ends with "..." because it has no room.
    pub truncated: bool,
    pub lines: usize,
    /// Of the widest line.
    pub width: f32,
    pub height: f32,
}

impl Letters<'_> {
    pub fn shown_text(mut self, frame: &Frame, text: &WidgetTextLayout<'_>) -> ShownText {
        if let Letters::Fonts(fonts) = &mut self
            && !has_inline_icons(&text.text)
        {
            return with_visible_text(frame, text, |shape| {
                let drawn = shape_as_drawn(fonts, shape);
                ShownText {
                    truncated: drawn.is_truncated(),
                    lines: drawn.lines,
                    width: widest_line(fonts, &drawn, frame.font_outline),
                    height: drawn.height,
                }
            });
        }
        let Some((shown, line_height, outline)) = self.lines_with_icons(frame, text) else {
            return ShownText::default();
        };
        let widest = shown.lines.iter().map(|line| line.width);
        ShownText {
            truncated: shown.truncated,
            lines: shown.lines.len(),
            width: widest.fold(0.0, f32::max) + outline,
            height: shown.height(line_height, frame.text_line_spacing * text.scale),
        }
    }

    /// The width of what is shown if its words did not wrap.
    pub fn width_without_wrap(mut self, frame: &Frame, text: &WidgetTextLayout<'_>) -> f32 {
        if let Letters::Fonts(fonts) = &mut self
            && !has_inline_icons(&text.text)
        {
            return with_visible_text(frame, text, |shape| {
                let shown = match shape.truncate {
                    Some(_) => shape_as_drawn(fonts, shape).text,
                    None => Cow::Borrowed(shape.text),
                };
                let one_line_each = TextLayoutCacheRequest {
                    text: &shown,
                    word_wrap: false,
                    max_lines: 0,
                    truncate: None,
                    ..*shape
                };
                let drawn = shape_as_drawn(fonts, &one_line_each);
                widest_line(fonts, &drawn, frame.font_outline)
            });
        }
        let Some((shown, _, outline)) = self.lines_with_icons(frame, text) else {
            return 0.0;
        };
        let mut width = 0.0;
        let widths = shown.lines.iter().map(|line: &InlineLine| {
            width += line.width;
            let unwrapped = width;
            width = match line.is_wrapped {
                true => width + line.space,
                false => 0.0,
            };
            unwrapped
        });
        widths.fold(0.0, f32::max) + outline
    }

    /// The lines of any text, the height of one and the room for the outline.
    fn lines_with_icons(
        self,
        frame: &Frame,
        text: &WidgetTextLayout<'_>,
    ) -> Option<(InlineText, f32, f32)> {
        if text.text.is_empty() {
            return None;
        }
        let runs = [InlineTextRun {
            text: &text.text,
            color: [1.0; 4],
        }];
        let mut request = text.inline(frame, &runs, None);
        match self {
            Letters::Fonts(fonts) => {
                let line_height = fonts.line_height(request.font_size, request.smooth_scaling)?;
                let outline = frame.font_outline.width_in_pixels() / fonts.raster_scale();
                Some((inline_text(fonts, &request), line_height, outline))
            }
            Letters::Estimated => {
                request.glyph_style = GlyphStyle::default();
                let letter = estimated_letter_width(frame.font_size) * text.scale;
                let line_height = line_height_for_font_size(frame.font_size)? * text.scale;
                let lines = layout_inline_runs(&request, line_height, 1.0, |text| {
                    text.chars().count() as f32 * letter
                });
                Some((lines, line_height, 0.0))
            }
        }
    }
}

fn estimated_letter_width(font_size: f32) -> f32 {
    ((font_size * 1.2).ceil() * 0.5).max(1.0)
}

/// `measure` a text without its escapes, if there is one in a font.
fn with_visible_text<T: Default>(
    frame: &Frame,
    text: &WidgetTextLayout<'_>,
    measure: impl FnOnce(&TextLayoutCacheRequest<'_>) -> T,
) -> T {
    let visible = crate::render::strip_wow_markup(&text.text);
    let shape = TextLayoutCacheRequest {
        text: &visible,
        ..text.shape(frame)
    };
    if visible.is_empty() || !shape.font_size.is_finite() || shape.font_size <= 0.0 {
        return T::default();
    }
    measure(&shape)
}

fn widest_line(fonts: &mut WowFontSystem, drawn: &DrawnText<'_>, outline: TextOutline) -> f32 {
    let pixel = 1.0 / fonts.raster_scale();
    let lines = drawn.buffer.layout_runs().take(drawn.lines);
    lines
        .filter(|run| !run.glyphs.is_empty())
        .map(|run| {
            let letters = run.glyphs.len() as f32 * outline.advance_in_pixels();
            fonts.natural_line_width(&run) + (outline.width_in_pixels() + letters) * pixel
        })
        .fold(0.0, f32::max)
}
