//! How much room the text of a widget takes, in the lines that are drawn. The functions of a
//! FontString that measure its text ask here.

use std::borrow::Cow;

use super::inline_emit::inline_text;
use super::text_emit::{DrawnText, shape_as_drawn};
use super::{GlyphStyle, InlineTextRun, TextLayoutCacheRequest};
use crate::render::font::{LineRule, WowFontSystem, line_height};
use crate::render::inline_layout::{InlineBlock, InlineLine, layout_inline_runs, line_box_heights};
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
            return with_visible_text(frame, text, fonts.raster_scale(), |shape| {
                let drawn = shape_as_drawn(fonts, shape);
                ShownText {
                    truncated: drawn.is_truncated(),
                    lines: drawn.lines,
                    width: widest_line(fonts, &drawn, frame.font_outline),
                    height: drawn.height,
                }
            });
        }
        let Some((shown, outline)) = self.lines_with_icons(frame, text) else {
            return ShownText::default();
        };
        let widest = shown.lines.iter().map(|line| line.width);
        ShownText {
            truncated: shown.truncated,
            lines: shown.lines.len(),
            width: widest.fold(0.0, f32::max) + outline,
            height: shown.total_height(frame.text_line_spacing * text.scale),
        }
    }

    /// The width of what is shown if its words did not wrap.
    pub fn width_without_wrap(mut self, frame: &Frame, text: &WidgetTextLayout<'_>) -> f32 {
        if let Letters::Fonts(fonts) = &mut self
            && !has_inline_icons(&text.text)
        {
            return with_visible_text(frame, text, fonts.raster_scale(), |shape| {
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
        let Some((shown, outline)) = self.lines_with_icons(frame, text) else {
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

    /// The lines of any text and the room for the outline.
    fn lines_with_icons(
        self,
        frame: &Frame,
        text: &WidgetTextLayout<'_>,
    ) -> Option<(InlineBlock, f32)> {
        if text.text.is_empty() {
            return None;
        }
        let runs = [InlineTextRun {
            text: &text.text,
            color: [1.0; 4],
        }];
        match self {
            Letters::Fonts(fonts) => {
                let pixels = fonts.raster_scale();
                let request = text.inline(frame, &runs, None, pixels);
                let outline = frame.font_outline.width_in_pixels() / pixels;
                Some((inline_text(fonts, &request)?, outline))
            }
            Letters::Estimated => {
                let mut request = text.inline(frame, &runs, None, 1.0);
                request.glyph_style = GlyphStyle::default();
                let letter = estimated_letter_width(frame.font_size) * text.scale;
                let height = line_height(frame.font_size, LineRule::Exact)? * text.scale;
                let (lines, truncated) = layout_inline_runs(
                    &request.layout_spec(1.0),
                    &Default::default(),
                    height,
                    |text| text.chars().count() as f32 * letter,
                );
                let block = InlineBlock {
                    heights: line_box_heights(&lines, height),
                    lines,
                    truncated,
                    line_height: height,
                };
                Some((block, 0.0))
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
    pixels: f32,
    measure: impl FnOnce(&TextLayoutCacheRequest<'_>) -> T,
) -> T {
    let visible = crate::render::strip_wow_markup(&text.text);
    let shape = TextLayoutCacheRequest {
        text: &visible,
        ..text.shape(frame, pixels)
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
