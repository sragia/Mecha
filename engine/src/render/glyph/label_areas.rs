//! Where the labels of the links of a text are drawn, for the mouse.

use iced::{Point, Rectangle, Size};
use sim_render::links;

use super::InlineTextRun;
use super::inline_emit::drawn_items;
use super::text_emit::{shape_as_drawn, vertical_text_offset};
use super::{TextLayoutCacheRequest, line_x_offset, next_pixel, scalar_positions_by_line};
use crate::render::font::WowFontSystem;
use crate::render::inline_markup::has_inline_icons;
use crate::render::widget_text::WidgetTextLayout;
use crate::widget::Frame;

/// One line of the label of a link.
#[derive(Debug, Clone, PartialEq)]
pub struct LabelArea {
    /// The place of the link among the links of the text.
    pub link: usize,
    pub bounds: Rectangle,
}

/// Where a widget draws the labels of the links in its text, in the units of the bounds.
pub fn label_areas(
    fonts: &mut WowFontSystem,
    frame: &Frame,
    text: &WidgetTextLayout<'_>,
) -> Vec<LabelArea> {
    let pieces = if has_inline_icons(&text.text) {
        pieces_between_icons(fonts, frame, text)
    } else {
        pieces_of_plain_text(fonts, frame, text)
    };
    let mut areas: Vec<LabelArea> = Vec::new();
    let mut last_line = None;
    for (line, piece) in pieces {
        match areas.last_mut() {
            Some(area) if last_line == Some(line) && area.link == piece.link => {
                area.bounds = area.bounds.union(&piece.bounds);
            }
            _ => areas.push(piece),
        }
        last_line = Some(line);
    }
    areas
}

/// Each letter or picture of a label with its line.
fn pieces_between_icons(
    fonts: &mut WowFontSystem,
    frame: &Frame,
    text: &WidgetTextLayout<'_>,
) -> Vec<(usize, LabelArea)> {
    let runs = [InlineTextRun {
        text: &text.text,
        color: [1.0; 4],
    }];
    let request = text.inline(frame, &runs, None, fonts.raster_scale());
    drawn_items(fonts, &request)
        .into_iter()
        .filter_map(|item| {
            let link = item.link?;
            let bounds = item.bounds;
            Some((item.line, LabelArea { link, bounds }))
        })
        .collect()
}

fn pieces_of_plain_text(
    fonts: &mut WowFontSystem,
    frame: &Frame,
    text: &WidgetTextLayout<'_>,
) -> Vec<(usize, LabelArea)> {
    let labels: Vec<_> = links::links(&text.text)
        .iter()
        .map(|link| links::visible_label(&text.text, link))
        .collect();
    let visible = sim_render::strip_wow_markup(&text.text);
    let shape = TextLayoutCacheRequest {
        text: &visible,
        ..text.shape(frame, fonts.raster_scale())
    };
    let drawn = shape_as_drawn(fonts, &shape);
    let bounds = text.bounds;
    let pixels = fonts.raster_scale();
    let outline = frame.font_outline;
    let top = bounds.y + vertical_text_offset(text.justify_v, bounds.height, drawn.height);
    let top = next_pixel(top * pixels);
    let positions = scalar_positions_by_line(&drawn.buffer);
    let mut pieces = Vec::new();
    for (line, run) in drawn.buffer.layout_runs().take(drawn.lines).enumerate() {
        let height = (run.line_height * pixels).round();
        let pitch = height + (shape.line_spacing() * pixels).round();
        let width = (fonts.aligned_line_width(&run), run.glyphs.len());
        let justify = (text.justify_h, text.stretch);
        let left = line_x_offset(bounds, justify, outline, width, 0.0, pixels);
        for (index, glyph) in run.glyphs.iter().enumerate() {
            let letter = positions[run.line_i][glyph.start];
            let Some(link) = labels.iter().position(|label| label.contains(&letter)) else {
                continue;
            };
            let x = left + glyph.x * pixels + index as f32 * outline.advance_in_pixels();
            let bounds = Rectangle::new(
                Point::new(x / pixels, (top + line as f32 * pitch) / pixels),
                Size::new(glyph.w, height / pixels),
            );
            pieces.push((line, LabelArea { link, bounds }));
        }
    }
    pieces
}
