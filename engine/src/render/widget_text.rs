//! The text of a widget as it is drawn, for the renderer and for the mouse on its links.

use std::borrow::Cow;

use iced::{Point, Rectangle, Size};

use super::font::{WowFontSystem, line_height};
use super::glyph::{GlyphStyle, InlineTextRequest, InlineTextRun, Letters, TextLayoutCacheRequest};
use super::indented_wrap::indent_in_units;
use super::shader::GLYPH_ATLAS_TEX_INDEX;
use crate::widget::{Frame, TextJustify, TextSegment, WidgetType};

pub struct WidgetTextLayout<'a> {
    pub text: Cow<'a, str>,
    pub bounds: Rectangle,
    pub justify_h: TextJustify,
    pub justify_v: TextJustify,
    pub word_wrap: bool,
    pub max_lines: u32,
    /// Whether the text ends with "..." where it does not fit the bounds.
    pub truncate: bool,
    /// Size of the letters, relative to the font of the widget.
    pub scale: f32,
    pub alpha: f32,
    /// How much an animation enlarges the font. The bounds and `scale` have it already.
    pub stretch: f32,
}

/// What limits a text, in the units of its FontString. By default nothing.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct TextRoom {
    pub width: Option<f32>,
    pub height: Option<f32>,
    pub max_lines: u32,
}

impl<'a> WidgetTextLayout<'a> {
    /// The text of a FontString.
    pub fn of_font_string(
        fonts: &WowFontSystem,
        frame: &'a Frame,
        bounds: Rectangle,
    ) -> Option<Self> {
        let scale = letter_scale(frame);
        Some(Self {
            text: Cow::Borrowed(frame.text.as_deref()?),
            bounds: one_line_at_least(fonts, frame, bounds, scale),
            justify_h: frame.justify_h,
            justify_v: frame.justify_v,
            word_wrap: frame.word_wrap,
            max_lines: frame.max_lines,
            truncate: Self::is_limited(frame),
            scale,
            alpha: 1.0,
            stretch: 1.0,
        })
    }

    /// The text of a FontString for measuring it.
    pub fn in_room(frame: &'a Frame, text: Cow<'a, str>, room: TextRoom) -> Self {
        let scale = frame.text_layout_scale();
        let size = Size::new(
            room.width.unwrap_or_default() * scale,
            room.height.map_or(f32::INFINITY, |height| height * scale),
        );
        Self {
            text,
            bounds: Rectangle::new(Point::ORIGIN, size),
            justify_h: frame.justify_h,
            justify_v: frame.justify_v,
            word_wrap: frame.word_wrap && room.width.is_some(),
            max_lines: room.max_lines,
            truncate: room.max_lines > 0 || room.height.is_some(),
            scale: scale * frame.text_scale as f32,
            alpha: 1.0,
            stretch: 1.0,
        }
    }

    /// Whether the text can lack room. A FontString as large as its text always has it.
    pub fn is_limited(frame: &Frame) -> bool {
        frame.widget_type == WidgetType::FontString
            && !frame.is_editbox_text
            && (frame.text_width_is_constrained()
                || !frame.height_is_text_auto
                || frame.max_lines > 0)
    }

    /// With all colors as `|cAARRGGBB`, and wrapped only where the widget limits the width.
    pub fn as_drawn(mut self, frame: &'a Frame) -> Self {
        if !frame.text_segments.is_empty() {
            self.text = Cow::Owned(segments_as_markup(&frame.text_segments));
        } else if let Some(written) = text_with_named_colors(frame, &self.text) {
            self.text = Cow::Borrowed(written);
        }
        self.word_wrap &= frame.text_width_is_constrained();
        self
    }

    /// The text as an animation enlarges its font. It grows from the upper left corner of the text,
    /// not of the FontString, whatever the origin of the animation, the alignment, or a scaled
    /// parent (measured in 12.2.0.71601, cells 34, 38, 39 and 54 of /animationcard).
    ///
    /// Each line starts where it does without the animation, also in a text that is centered or on
    /// the right (measured in the same build, cells 17 to 19 of /nextcard).
    pub fn enlarged(self, fonts: &mut WowFontSystem, frame: &'a Frame, factor: f32) -> Self {
        if factor == 1.0 {
            return self;
        }
        let mut text = self.as_drawn(frame);
        let mut shown = |text: &Self| Letters::Fonts(fonts).shown_text(frame, text);
        let usual = shown(&text);
        let down = (text.bounds.height - usual.height) * before(text.justify_v);
        text.bounds.width *= factor;
        text.bounds.height *= factor;
        text.scale *= factor;
        text.stretch = factor;
        // A larger font is not exactly wider and higher by the factor, so its own size counts.
        let large = shown(&text);
        text.bounds.x += (large.width / factor - usual.width) * before(text.justify_h);
        text.bounds.y += down - (text.bounds.height - large.height) * before(text.justify_v);
        text
    }

    /// `px_per_unit` is the screen pixels per unit of the bounds.
    pub fn shape<'s>(&'s self, frame: &'s Frame, px_per_unit: f32) -> TextLayoutCacheRequest<'s> {
        TextLayoutCacheRequest {
            text: &self.text,
            bounds: self.bounds,
            font_path: frame.font.as_deref(),
            font_size: frame.font_size * self.scale,
            word_wrap: self.word_wrap,
            max_lines: self.max_lines,
            spacing: frame.text_line_spacing * self.scale,
            rule: frame.line_rule(px_per_unit),
            indent: indent_in_units(frame.indented_word_wrap, px_per_unit),
            truncate: self.truncate.then_some(frame.font_outline),
        }
    }

    /// The text with its `|T` and `|A` pictures, which take room in the line.
    pub fn inline<'s>(
        &'s self,
        frame: &'s Frame,
        runs: &'s [InlineTextRun<'s>],
        shadow_color: Option<[f32; 4]>,
        px_per_unit: f32,
    ) -> InlineTextRequest<'s> {
        InlineTextRequest {
            runs,
            bounds: self.bounds,
            font_path: frame.font.as_deref(),
            font_size: frame.font_size * self.scale,
            icon_scale: self.scale,
            justify_h: self.justify_h,
            justify_v: self.justify_v,
            line_stretch: self.stretch,
            word_wrap: self.word_wrap,
            max_lines: self.max_lines,
            truncate: self.truncate,
            snap_icon_edge: true,
            spacing: frame.text_line_spacing * self.scale,
            rule: frame.line_rule(px_per_unit),
            indent: indent_in_units(frame.indented_word_wrap, px_per_unit),
            glyph_tex_index: GLYPH_ATLAS_TEX_INDEX,
            shadow_color,
            shadow_offset: shadow_offset_in_pixels(frame),
            glyph_style: GlyphStyle::of(frame),
            alpha: self.alpha,
        }
    }
}

/// The part of the free room that lies before a text.
fn before(justify: TextJustify) -> f32 {
    match justify {
        TextJustify::Left => 0.0,
        TextJustify::Center => 0.5,
        TextJustify::Right => 1.0,
    }
}

/// INFERRED: `SetTextScale` scales the letters as it scales their measured size.
pub fn letter_scale(frame: &Frame) -> f32 {
    frame.effective_scale * frame.text_scale as f32
}

/// `SetShadowOffset(1, -1)` moves the shadow right and DOWN; the text renderer
/// takes y pointing down.
///
/// MEASURED on 12.2.0.71601 (tests/render/reference): offsets of 1 and 2 are 1
/// and 2 physical pixels where a unit is 1.64 pixels. INFERRED: the same at
/// every scale.
pub fn shadow_offset_in_pixels(frame: &Frame) -> (f32, f32) {
    (frame.shadow_offset.0, -frame.shadow_offset.1)
}

/// A FontString with an explicit sub-line height still paints one full line,
/// aligned to its declared rectangle. The layout/API rectangle stays unchanged.
fn one_line_at_least(
    fonts: &WowFontSystem,
    frame: &Frame,
    mut bounds: Rectangle,
    scale: f32,
) -> Rectangle {
    let font_size = frame.font_size * scale;
    let rule = frame.line_rule(fonts.raster_scale());
    let Some(line_height) = line_height(font_size, rule) else {
        return bounds;
    };
    if bounds.height <= 0.0 || bounds.height >= line_height {
        return bounds;
    }
    let extra = line_height - bounds.height;
    bounds.y -= match frame.justify_v {
        TextJustify::Left => 0.0,
        TextJustify::Center => extra / 2.0,
        TextJustify::Right => extra,
    };
    bounds.height = line_height;
    bounds
}

/// `text` with its `|cnNAME:` colors written out, unless it changed since.
fn text_with_named_colors<'a>(frame: &'a Frame, text: &str) -> Option<&'a str> {
    let (source, written) = frame.text_with_named_colors.as_deref()?;
    (source == text).then_some(written)
}

/// The colored segments of a widget as one text with color escapes.
fn segments_as_markup(segments: &[TextSegment]) -> String {
    let mut markup = String::new();
    for segment in segments {
        let [r, g, b] = [segment.color.r, segment.color.g, segment.color.b]
            .map(|channel| (channel.clamp(0.0, 1.0) * 255.0).round() as u8);
        markup.push_str(&format!("|cff{r:02x}{g:02x}{b:02x}{}|r", segment.text));
    }
    markup
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Whether a FontString of a width, or of the width of its text, wraps when drawn.
    fn wraps(width: Option<f32>) -> bool {
        let mut frame = Frame::new(WidgetType::FontString, None, None);
        frame.text = Some("Some words".to_string());
        frame.word_wrap = true;
        frame.width = width.unwrap_or_default();
        frame.width_is_text_auto = width.is_none();
        let bounds = Rectangle::new(iced::Point::ORIGIN, iced::Size::new(40.0, 20.0));
        let fonts = WowFontSystem::new_without_casc();
        let text = WidgetTextLayout::of_font_string(&fonts, &frame, bounds).unwrap();
        text.as_drawn(&frame).word_wrap
    }

    #[test]
    fn only_a_limited_width_wraps_a_text() {
        assert!(wraps(Some(40.0)));
        assert!(!wraps(None));
    }
}
