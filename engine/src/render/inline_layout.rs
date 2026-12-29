//! Line breaking of text with inline texture and atlas escapes. Measurement,
//! drawing and hit tests lay out by these functions, so they break lines at the
//! same places.

use crate::render::font::{LineRule, WowFontSystem, line_height};
use crate::render::indented_wrap::{drawn_line_count, wrap_limit};
use crate::render::inline_markup::{InlineIcon, InlinePiece, split_inline_markup_with_colors};
use crate::widget::TextOutline;
use sim_render::links;
use sim_render::wow_markup::{InlineColorChange, QualityOverrides};

/// Text in one color, escapes included.
pub struct InlineTextRun<'a> {
    pub text: &'a str,
    pub color: [f32; 4],
}

/// The inputs that decide where the lines of runs break.
pub(crate) struct InlineLayoutSpec<'a> {
    pub(crate) runs: &'a [InlineTextRun<'a>],
    pub(crate) font_path: Option<&'a str>,
    pub(crate) font_size: f32,
    /// Units of `font_size` per UI unit, for the icon sizes of the escapes.
    pub(crate) icon_scale: f32,
    /// Width that word wrap breaks at, in the units of `font_size`.
    pub(crate) wrap_width: f32,
    pub(crate) word_wrap: bool,
    pub(crate) max_lines: u32,
    pub(crate) rule: LineRule,
    /// Indented-wrap offset in the units of `font_size`, or zero.
    pub(crate) indent: f32,
    /// End text that does not fit with "..." instead of letting it overflow.
    pub(crate) truncate: Option<Room>,
    /// Whether text goes on at a whole pixel after an icon.
    pub(crate) snap_icon_edge: bool,
    pub(crate) outline: TextOutline,
    /// The width of a physical pixel in the units of `font_size`.
    pub(crate) pixel: f32,
}

/// The height that shortened text has, and the space between its lines.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Room {
    pub(crate) height: f32,
    pub(crate) spacing: f32,
}

impl InlineLayoutSpec<'_> {
    /// The offset of line `index`; the first line has none.
    pub(crate) fn line_indent(&self, index: usize) -> f32 {
        if index == 0 { 0.0 } else { self.indent }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum InlineItem {
    Text(InlineText),
    Icon(InlineIcon),
}

/// Escape-free text of a line: the color of its run, and the `|c`/`|r`
/// changes inside it, counted in characters from its start.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct InlineText {
    pub(crate) text: String,
    pub(crate) color: [f32; 4],
    pub(crate) colors: Vec<InlineColorChange>,
    /// Its first character in the visible text of all runs.
    pub(crate) position: usize,
}

/// A laid-out item: its x within the line and its size in screen pixels.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct PlacedItem {
    pub(crate) item: InlineItem,
    /// The link whose label the item belongs to.
    pub(crate) link: Option<usize>,
    pub(crate) x: f32,
    pub(crate) width: f32,
    pub(crate) height: f32,
}

#[derive(Debug, Default, Clone, PartialEq)]
pub(crate) struct InlineLine {
    pub(crate) items: Vec<PlacedItem>,
    /// Without the space at which the line was wrapped.
    pub(crate) width: f32,
    /// The width of the space at the end of the items.
    pub(crate) space: f32,
    /// Whether the next line goes on with the same line of the text.
    pub(crate) is_wrapped: bool,
}

/// The laid-out lines of runs and their heights.
pub(crate) struct InlineBlock {
    pub(crate) lines: Vec<InlineLine>,
    pub(crate) heights: Vec<f32>,
    /// Whether it ends with "..." because it has no room.
    pub(crate) truncated: bool,
    /// Height of a line of text, without icons.
    #[cfg(feature = "gui")]
    pub(crate) line_height: f32,
}

impl InlineBlock {
    pub(crate) fn total_height(&self, spacing: f32) -> f32 {
        self.heights.iter().sum::<f32>() + self.lines.len().saturating_sub(1) as f32 * spacing
    }
}

pub(crate) fn lay_out_block(
    font_system: &mut WowFontSystem,
    overrides: &QualityOverrides,
    spec: &InlineLayoutSpec<'_>,
) -> Option<InlineBlock> {
    let line_height = line_height(spec.font_size, spec.rule)?;
    let letter = spec.outline.advance_in_pixels() * spec.pixel;
    let (lines, truncated) = layout_inline_runs(spec, overrides, line_height, |text| {
        font_system.measure_text_advance(text, spec.font_path, spec.font_size)
            + text.chars().count() as f32 * letter
    });
    let heights = line_box_heights(&lines, line_height);
    Some(InlineBlock {
        lines,
        heights,
        truncated,
        #[cfg(feature = "gui")]
        line_height,
    })
}

/// Height of each laid-out line: the text's line height, or its tallest
/// icon when that is taller. R88e.6 verifies this height increase. The
/// centering here is simulator policy; the native default vertical mode is UNKNOWN.
pub(crate) fn line_box_heights(lines: &[InlineLine], line_height: f32) -> Vec<f32> {
    lines
        .iter()
        .map(|line| {
            line.items
                .iter()
                .filter(|placed| matches!(placed.item, InlineItem::Icon(_)))
                .fold(line_height, |height, placed| height.max(placed.height))
        })
        .collect()
}

/// Lines from the first on that start inside a region of a height, at least one.
pub(crate) fn lines_that_start_inside(
    heights: impl IntoIterator<Item = f32>,
    spacing: f32,
    height: f32,
) -> usize {
    const ROUNDING_ERROR: f32 = 0.01;
    let mut start = 0.0;
    heights
        .into_iter()
        .take_while(|line| {
            let is_inside = start == 0.0 || start < height - ROUNDING_ERROR;
            start += line + spacing;
            is_inside
        })
        .count()
}

/// Break the runs into lines and shorten them where the spec asks for it, and
/// tell whether it did. A line ends at a line break and, with word wrap, before
/// a word or icon that would cross the right edge of the bounds. R88e.6 verifies
/// that accepted icon width enters the wrap check. `measure` gives the width of
/// escape-free text.
pub(crate) fn layout_inline_runs(
    spec: &InlineLayoutSpec<'_>,
    overrides: &QualityOverrides,
    line_height: f32,
    mut measure: impl FnMut(&str) -> f32,
) -> (Vec<InlineLine>, bool) {
    let mut lines = break_runs(spec, overrides, line_height, &mut measure);
    let Some(room) = spec.truncate else {
        lines.truncate(drawn_line_count(lines.len(), spec.max_lines));
        return (lines, false);
    };
    let truncated = shorten(&mut lines, spec, room, line_height, measure);
    let heights = line_box_heights(&lines, line_height);
    let inside = lines_that_start_inside(heights, room.spacing, room.height);
    lines.truncate(inside);
    (lines, truncated)
}

fn break_runs(
    spec: &InlineLayoutSpec<'_>,
    overrides: &QualityOverrides,
    line_height: f32,
    measure: &mut impl FnMut(&str) -> f32,
) -> Vec<InlineLine> {
    let mut lines = vec![InlineLine::default()];
    let mut run_start = 0;
    for run in spec.runs {
        // Colors are of the whole run: they may open before a link and close inside it.
        let (_, colors) = split_inline_markup_with_colors(run.text, overrides);
        let mut position = 0;
        for part in links::split(run.text, &links::links(run.text)) {
            for piece in split_inline_markup_with_colors(part.text, overrides).0 {
                match piece {
                    InlinePiece::Text(text) => {
                        let piece = RunPiece {
                            text: &text,
                            link: part.link,
                            position,
                            run_start,
                            color: run.color,
                            colors: &colors,
                        };
                        place_text(&mut lines, spec, piece, measure);
                        position += text.chars().count();
                    }
                    InlinePiece::Icon(icon) => {
                        place_icon(&mut lines, spec, line_height, (icon, part.link));
                    }
                }
            }
        }
        run_start += position;
    }
    lines
}

/// A text piece of a run: `position` is its first character in the run's
/// visible text, which the run's color changes count in.
struct RunPiece<'a> {
    text: &'a str,
    link: Option<usize>,
    position: usize,
    /// Visible characters of the runs before this one.
    run_start: usize,
    color: [f32; 4],
    colors: &'a [InlineColorChange],
}

fn place_text(
    lines: &mut Vec<InlineLine>,
    spec: &InlineLayoutSpec<'_>,
    piece: RunPiece<'_>,
    measure: &mut impl FnMut(&str) -> f32,
) {
    let mut position = piece.position;
    for (index, paragraph) in piece.text.split('\n').enumerate() {
        if index > 0 {
            lines.push(InlineLine::default());
            position += 1;
        }
        for chunk in text_chunks(paragraph, spec, measure) {
            let length = chunk.chars().count();
            let item = PlacedItem {
                item: InlineItem::Text(InlineText {
                    text: chunk.to_string(),
                    color: piece.color,
                    colors: span_colors(piece.colors, position, length),
                    position: piece.run_start + position,
                }),
                link: piece.link,
                x: 0.0,
                width: measure(chunk),
                height: 0.0,
            };
            let word = chunk.trim_end();
            let space = match chunk.len() - word.len() {
                0 => 0.0,
                _ => item.width - measure(word),
            };
            place(lines, spec, item, space);
            position += length;
        }
    }
}

/// The changes that paint `length` characters from `start`, counted from
/// `start`. A color already in force there opens the list.
fn span_colors(
    changes: &[InlineColorChange],
    start: usize,
    length: usize,
) -> Vec<InlineColorChange> {
    let first = changes.partition_point(|change| change.scalar_position <= start);
    let carried = changes[..first].last().map(|change| InlineColorChange {
        scalar_position: 0,
        rgba: change.rgba,
    });
    let within = changes[first..]
        .iter()
        .take_while(|change| change.scalar_position < start + length)
        .map(|change| InlineColorChange {
            scalar_position: change.scalar_position - start,
            rgba: change.rgba,
        });
    carried.into_iter().chain(within).collect()
}

/// An icon that gives no size is as large as a line of text is high.
fn place_icon(
    lines: &mut Vec<InlineLine>,
    spec: &InlineLayoutSpec<'_>,
    line_height: f32,
    (icon, link): (InlineIcon, Option<usize>),
) {
    let (width, height) = icon.size(line_height / spec.icon_scale);
    let item = PlacedItem {
        item: InlineItem::Icon(icon),
        link,
        x: 0.0,
        width: width * spec.icon_scale,
        height: height * spec.icon_scale,
    };
    place(lines, spec, item, 0.0);
    if spec.snap_icon_edge {
        let line = lines.last_mut().expect("layout keeps one line");
        // The nearest whole pixel, with halves up.
        line.width = (line.width / spec.pixel + 0.5).floor() * spec.pixel;
    }
}

/// The parts of a line that stay together: words, or letters where a word is too wide for a line
/// of its own.
fn text_chunks<'t>(
    text: &'t str,
    spec: &InlineLayoutSpec<'_>,
    measure: &mut impl FnMut(&str) -> f32,
) -> Vec<&'t str> {
    if text.is_empty() {
        return Vec::new();
    }
    if !spec.word_wrap || spec.wrap_width <= 0.0 {
        return vec![text];
    }
    let mut chunks = Vec::new();
    for mut word in text.split_inclusive(char::is_whitespace) {
        while measure(word.trim_end()) > wrap_limit(spec.wrap_width) {
            let fits = |&(start, letter): &(usize, char)| {
                let end = start + letter.len_utf8();
                start == 0 || measure(&word[..end]) <= spec.wrap_width
            };
            let end = word
                .char_indices()
                .take_while(fits)
                .last()
                .map_or(word.len(), |(start, letter)| start + letter.len_utf8());
            let (start, rest) = word.split_at(end);
            chunks.push(start);
            word = rest;
        }
        if !word.is_empty() {
            chunks.push(word);
        }
    }
    chunks
}

/// Put an item, which ends with a space of the given width, at the end of the text.
fn place(
    lines: &mut Vec<InlineLine>,
    spec: &InlineLayoutSpec<'_>,
    mut item: PlacedItem,
    space: f32,
) {
    let wrap_width = wrap_limit(spec.wrap_width) - spec.line_indent(lines.len() - 1);
    let line = lines.last_mut().expect("layout keeps one line");
    let is_space = space >= item.width;
    let too_wide = line.width + item.width - space > wrap_width;
    if spec.word_wrap && !is_space && line.width > 0.0 && too_wide {
        line.is_wrapped = true;
        line.width -= line.space;
        lines.push(InlineLine::default());
    }
    let line = lines.last_mut().expect("layout keeps one line");
    line.space = if is_space { line.space + space } else { space };
    item.x = line.width;
    line.width += item.width;
    line.items.push(item);
}

/// End the text with "..." where it leaves the bounds or the line limit, and tell whether it does.
fn shorten(
    lines: &mut Vec<InlineLine>,
    spec: &InlineLayoutSpec<'_>,
    room: Room,
    line_height: f32,
    mut measure: impl FnMut(&str) -> f32,
) -> bool {
    // As in a text without icons: up to a pixel outside after rounding to pixels.
    let outline = spec.outline.width_in_pixels() * spec.pixel;
    let width = match spec.wrap_width {
        width if width <= 0.0 => f32::INFINITY,
        width if spec.word_wrap => wrap_limit(width),
        width => width - outline + spec.pixel,
    };
    let mut needed = -room.spacing;
    let mut last = None;
    let heights = line_box_heights(lines, line_height);
    for (index, (line, height)) in lines.iter().zip(heights).enumerate() {
        needed += height + room.spacing;
        let too_many = if spec.max_lines > 0 {
            index >= spec.max_lines as usize
        } else {
            index > 0 && needed > room.height + (index + 1) as f32 * spec.pixel
        };
        if too_many {
            last = Some(index - 1);
            break;
        }
        if !spec.word_wrap && line.width > width {
            last = Some(index);
            break;
        }
    }
    let Some(last) = last else {
        return false;
    };
    lines.truncate(last + 1);
    end_with_dots(&mut lines[last], width, &mut measure);
    true
}

/// Drop letters and icons from the end of a line until the rest and three dots have room.
fn end_with_dots(line: &mut InlineLine, room: f32, measure: &mut impl FnMut(&str) -> f32) {
    const DOTS: &str = "...";
    line.is_wrapped = false;
    line.space = 0.0;
    let mut paint = InlineText {
        text: DOTS.to_string(),
        color: [1.0; 4],
        colors: Vec::new(),
        position: 0,
    };
    let mut dots = None;
    while let Some(last) = line.items.last_mut() {
        let end = last.x + last.width;
        match &mut last.item {
            InlineItem::Text(span) => {
                paint.color = span.color;
                paint.colors = span_colors(&span.colors, span.text.chars().count(), 0);
                paint.position = span.position;
                let shortened = format!("{}{DOTS}", span.text);
                let width = measure(&shortened);
                if last.x + width <= room {
                    span.text = shortened;
                    last.width = width;
                    line.width = last.x + width;
                    return;
                }
                if span.text.pop().is_none() {
                    line.items.pop();
                }
            }
            InlineItem::Icon(_) => {
                let width = measure(DOTS);
                if end + width <= room {
                    dots = Some((end, width, last.link));
                    break;
                }
                line.items.pop();
            }
        }
    }
    let (x, width, link) = dots.unwrap_or_else(|| (0.0, measure(DOTS), None));
    line.items.push(PlacedItem {
        item: InlineItem::Text(paint),
        link,
        x,
        width,
        height: 0.0,
    });
    line.width = x + width;
}
