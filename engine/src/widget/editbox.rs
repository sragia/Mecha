//! What an edit box shows. As in the client, that are regions: a FontString for the text, three
//! textures for the selection and one for the cursor (3.3.5: whoa, `CSimpleEditBox`).
//! `lua_api::editbox_update` brings them up to date. See docs/specs/editbox-regions.md.

use std::ops::Range;

use sim_render::escapes::part_with_colors;

use super::{
    Anchor, AnchorPoint, Color, DrawLayer, Frame, TextJustify, TextOutline, WidgetRegistry,
    WidgetType,
};
use crate::render::editbox_layout::{EditBoxLines, EditBoxTextRequest, justify_offset};
use crate::render::inline_markup::has_inline_icons;
use crate::render::strip_wow_markup;

/// The width of the cursor, in units of the edit box.
pub(crate) const CURSOR_WIDTH: f32 = 4.0;
const SELECTION_COLOR: f32 = 0x60 as f32 / 255.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EditBoxRegions {
    pub text: u64,
    /// For the first line of a selection, the lines between, and the last one.
    pub selection: [u64; 3],
    pub cursor: u64,
}

impl EditBoxRegions {
    /// The regions of a new edit box, in the order that `GetRegions` gives.
    pub(crate) fn create(edit_box: &Frame) -> (Self, [Frame; 5]) {
        let region = |kind| Frame::new(kind, None, Some(edit_box.id));
        let mut text = region(WidgetType::FontString);
        text.is_editbox_text = true;
        text.word_wrap = edit_box.editbox_multi_line;
        let block = |color| {
            let mut block = region(WidgetType::Texture);
            block.color_texture = Some(color);
            block.visible = false;
            block
        };
        let selection = [(); 3].map(|()| block(edit_box.editbox_highlight_color));
        let mut cursor = block(Color::new(1.0, 1.0, 1.0, 1.0));
        cursor.draw_layer = DrawLayer::Overlay;
        let regions = Self {
            text: text.id,
            selection: [selection[0].id, selection[1].id, selection[2].id],
            cursor: cursor.id,
        };
        let [first, between, last] = selection;
        (regions, [text, first, between, last, cursor])
    }
}

/// What the lines of a text depend on, besides the text and the name of its font.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct EditBoxForm {
    font_size: f32,
    outline: TextOutline,
    spacing: f32,
    smooth_scaling: bool,
    pub justify_h: TextJustify,
    word_wrap: bool,
    password: bool,
    /// The width for the text, in units of the edit box.
    pub width: f32,
    /// Screen units in a unit of the edit box, and pixels in a screen unit.
    pub scale: f32,
    raster_scale: f32,
}

impl EditBoxForm {
    /// The text is drawn by its region, which an addon may have given another font.
    pub fn of(edit_box: &Frame, text: &Frame, raster_scale: f32) -> Self {
        let scale = edit_box.text_layout_scale();
        let letters = scale * text.text_scale as f32;
        Self {
            font_size: text.font_size * letters,
            outline: text.font_outline,
            spacing: text.text_line_spacing * letters,
            smooth_scaling: text.font_string_smooth_scaling,
            justify_h: text.justify_h,
            word_wrap: text.word_wrap,
            password: edit_box.editbox_password,
            width: text.width,
            scale,
            raster_scale,
        }
    }

    pub fn request<'a>(&self, text: &'a str, font_path: &'a str) -> EditBoxTextRequest<'a> {
        let width = self.width * self.scale;
        EditBoxTextRequest {
            text,
            font_path: Some(font_path),
            font_size: self.font_size,
            outline: self.outline,
            wrap_width: (self.word_wrap && width > 0.0).then_some(width),
            width,
            justify_h: self.justify_h,
            spacing: self.spacing,
            smooth_scaling: self.smooth_scaling,
        }
    }
}

/// The cursor and the selection as letters of the text.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct EditBoxMarks {
    cursor: usize,
    selection: Option<Range<usize>>,
    is_focused: bool,
}

/// The cursor and the selection as bytes of the shown text.
#[derive(Debug)]
pub(crate) struct ShownMarks {
    pub cursor: usize,
    pub selection: Option<Range<usize>>,
    pub is_focused: bool,
}

/// A part of the text region, from its upper left corner on.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct TextArea {
    pub x: f32,
    pub top: f32,
    pub width: f32,
    pub height: f32,
}

/// What the regions of an edit box show.
#[derive(Debug, Default)]
pub struct EditBoxPresentation {
    text: String,
    font: Option<String>,
    form: Option<EditBoxForm>,
    pub(crate) lines: EditBoxLines,
    shown_bytes: usize,
    /// The bytes of the shown text that have room.
    pub(crate) visible: Range<usize>,
    /// Without them the regions of the cursor and the selection are out of date.
    pub(crate) marks: Option<EditBoxMarks>,
    /// Size and insets of the edit box when its text got its place, and whether it had a point.
    pub(crate) place: Option<((f32, f32), (f32, f32, f32, f32), bool)>,
    /// Seconds since the cursor appeared or disappeared.
    pub(crate) blink_time: f64,
}

impl EditBoxPresentation {
    pub fn storage_estimate_bytes(&self) -> usize {
        std::mem::size_of::<Self>()
            + self.text.capacity()
            + self.font.as_ref().map_or(0, String::capacity)
            + self.lines.storage_estimate_bytes()
    }

    /// Shape the text again at the next update.
    pub(crate) fn forget_lines(&mut self) {
        self.form = None;
        self.marks = None;
    }

    pub(crate) fn matches(&self, edit_box: &Frame, text: &Frame, form: &EditBoxForm) -> bool {
        self.form.as_ref() == Some(form)
            && self.font == text.font
            && self.text == edit_box.editbox_text()
    }

    pub(crate) fn set_lines(
        &mut self,
        (text, font): (String, Option<String>),
        form: EditBoxForm,
        shown_bytes: usize,
        lines: EditBoxLines,
    ) {
        (self.text, self.font, self.form) = (text, font, Some(form));
        (self.lines, self.shown_bytes) = (lines, shown_bytes);
        self.marks = None;
    }

    /// Move the visible part of a single line to the cursor. True: it has changed.
    pub(crate) fn show_cursor(&mut self, cursor: usize) -> bool {
        let width = self.form.map_or(0.0, |form| form.width);
        // The cursor needs room behind the last letter.
        let room = if width > CURSOR_WIDTH {
            width - CURSOR_WIDTH
        } else {
            width
        };
        let part = self.lines.visible_part(self.visible.start, cursor, room);
        let visible = part.unwrap_or(0..self.shown_bytes);
        let has_changed = self.visible != visible;
        self.visible = visible;
        has_changed
    }

    /// What the FontString shows: nothing without a font. INFERRED: no icons.
    pub(crate) fn visible_text(&self) -> String {
        if self.font.is_none() {
            return String::new();
        }
        if self.form.is_some_and(|form| form.password) {
            return "*".repeat(self.visible.len());
        }
        let is_all = self.visible == (0..self.shown_bytes);
        if is_all && !has_inline_icons(&self.text) {
            return self.text.clone();
        }
        part_with_colors(&self.text, self.visible.clone())
    }

    /// The line that a byte is in, and how far that is from the left edge of the text region.
    pub(super) fn place_of(&self, byte: usize) -> Option<(usize, f32)> {
        let byte = byte.clamp(self.visible.start, self.visible.end);
        let index = self.lines.line_of(byte);
        let line = self.lines.lines.get(index)?;
        if line.bytes.start >= self.visible.start && line.bytes.end <= self.visible.end {
            return Some((index, line.left + line.x(byte)));
        }
        let form = self.form.as_ref()?;
        let start = line.x(self.visible.start);
        let room = form.width - (line.x(self.visible.end) - start);
        let left = justify_offset(form.justify_h, room);
        Some((index, left + line.x(byte) - start))
    }

    pub(crate) fn cursor_area(&self, cursor: usize) -> Option<TextArea> {
        let (line, x) = self.place_of(cursor)?;
        Some(TextArea {
            x,
            top: self.lines.lines[line].top,
            width: CURSOR_WIDTH,
            height: self.lines.line_height,
        })
    }

    /// The areas for the three textures of a selection.
    pub(crate) fn selection_areas(&self, selection: Range<usize>) -> [Option<TextArea>; 3] {
        let ends = (self.place_of(selection.start), self.place_of(selection.end));
        let (Some((first, left)), Some((last, right))) = ends else {
            return [None; 3];
        };
        let width = self.form.map_or(0.0, |form| form.width);
        let area = |(from, x): (usize, f32), (to, end): (usize, f32)| {
            let lines = &self.lines.lines;
            let bottom = lines.get(to + 1).map(|below| below.top);
            let bottom = bottom.unwrap_or(lines[to].top + self.lines.line_height);
            let area = TextArea {
                x,
                top: lines[from].top,
                width: end - x,
                height: bottom - lines[from].top,
            };
            (area.width > 0.0).then_some(area)
        };
        if first == last {
            return [area((first, left), (last, right)), None, None];
        }
        let between = last > first + 1;
        [
            area((first, left), (first, width)),
            between
                .then(|| area((first + 1, 0.0), (last - 1, width)))
                .flatten(),
            area((last, 0.0), (last, right)),
        ]
    }

    /// The `x` of `OnCursorChanged` starts at the side to which the text is aligned (whoa,
    /// `CSimpleEditBox::UpdateVisibleCursor`).
    pub(crate) fn x_from_aligned_side(&self, x: f32) -> f32 {
        self.form
            .map_or(x, |form| x - justify_offset(form.justify_h, form.width))
    }
}

impl Frame {
    /// The text as an edit box shows it. A password has a star for every byte.
    pub(crate) fn shown_editbox_text(&self) -> String {
        if self.editbox_password {
            "*".repeat(self.editbox_text().len())
        } else {
            strip_wow_markup(self.editbox_text())
        }
    }

    /// The cursor and the selection, if they or the lines have changed since the last call.
    pub(crate) fn take_changed_editbox_marks(&mut self) -> Option<ShownMarks> {
        let marks = EditBoxMarks {
            cursor: self.editbox_cursor(),
            selection: self.editbox_selection(),
            is_focused: self.editbox_focused,
        };
        if self.editbox_presentation.as_ref()?.marks.as_ref() == Some(&marks) {
            return None;
        }
        let shown_byte = |letter: usize| self.shown_editbox_byte(letter);
        let selection = marks.selection.as_ref();
        let shown = ShownMarks {
            cursor: shown_byte(marks.cursor),
            selection: selection.map(|range| shown_byte(range.start)..shown_byte(range.end)),
            is_focused: marks.is_focused,
        };
        self.editbox_presentation_mut().marks = Some(marks);
        Some(shown)
    }

    /// The next update runs `OnCursorChanged` even if the cursor has not moved, which scrolls
    /// to it.
    pub(crate) fn report_editbox_cursor(&mut self) {
        if let Some(presentation) = &mut self.editbox_presentation {
            presentation.marks = None;
        }
    }

    pub(crate) fn editbox_presentation_mut(&mut self) -> &mut EditBoxPresentation {
        self.editbox_presentation
            .get_or_insert_with(Default::default)
    }

    pub(crate) fn mark_editbox_text_changed(&mut self, user_input: Option<bool>) {
        let origin = user_input
            .or(self.editbox_pending_text_change)
            .unwrap_or(false);
        self.editbox_pending_text_change = Some(origin);
    }

    pub(crate) fn has_editbox_text_change(&self, defer_user_input: bool) -> bool {
        self.editbox_pending_text_change
            .is_some_and(|user_input| !(defer_user_input && user_input))
    }

    pub(crate) fn take_editbox_text_change(&mut self, defer_user_input: bool) -> Option<bool> {
        if !self.has_editbox_text_change(defer_user_input) {
            return None;
        }
        self.editbox_pending_text_change.take()
    }

    pub(crate) fn initialize_editbox(&mut self) {
        // The client starts EditBox text at the left, unlike FontString.
        self.justify_h = TextJustify::Left;
        self.editbox_highlight_color =
            Color::new(SELECTION_COLOR, SELECTION_COLOR, SELECTION_COLOR, 1.0);
        // VERIFIED R88h259 (Retail 70688 and Forever 70707): pending flag 2,
        // user-input origin flag 16 clear. Delivery uses the existing queue.
        if cfg!(any(
            feature = "retail-12-1-5",
            feature = "client-wowforever"
        )) {
            self.editbox_pending_text_change = Some(false);
        }
    }
}

impl WidgetRegistry {
    /// Switch an edit box between one line and several (whoa, `CSimpleEditBox::SetMultiLine`).
    pub(crate) fn set_editbox_multi_line(&mut self, id: u64, multi_line: bool) {
        let Some(edit_box) = self.get_mut_visual(id) else {
            return;
        };
        edit_box.editbox_multi_line = multi_line;
        edit_box.own_font_property(super::FontProperties::JUSTIFY_V);
        edit_box.justify_v = if multi_line {
            TextJustify::Left
        } else {
            TextJustify::Center
        };
        if let Some(presentation) = &mut edit_box.editbox_presentation {
            presentation.place = None;
        }
        let text = edit_box.editbox_regions.map(|regions| regions.text);
        if let Some(text) = text.and_then(|text| self.get_mut_visual(text)) {
            text.word_wrap = multi_line;
        }
    }

    pub(crate) fn set_editbox_highlight_color(&mut self, id: u64, color: Color) {
        let Some(edit_box) = self.get_mut(id) else {
            return;
        };
        edit_box.editbox_highlight_color = color;
        let regions = edit_box.editbox_regions;
        for block in regions.iter().flat_map(|regions| regions.selection) {
            if let Some(block) = self.get_mut_visual(block) {
                block.color_texture = Some(color);
            }
        }
    }

    /// Give a region that the client moves itself a place: one anchor or none, and a size. The
    /// text decides about a height of `None`.
    pub(crate) fn place_region(
        &mut self,
        id: u64,
        anchor: Option<Anchor>,
        size: (f32, Option<f32>),
    ) {
        let Some(region) = self.get(id) else {
            return;
        };
        let has_size = region.width == size.0
            && !region.width_is_text_auto
            && region.height_is_text_auto == size.1.is_none()
            && size.1.is_none_or(|height| region.height == height);
        if has_size && region.anchors.as_slice() == anchor.as_slice() {
            return;
        }
        let target = anchor.as_ref().and_then(|anchor| anchor.relative_to_id);
        self.remove_all_anchor_dependents_for(id);
        if let Some(region) = self.get_mut_visual(id) {
            region.clear_all_points();
            region.anchors.extend(anchor);
            region.width = size.0;
            region.width_is_text_auto = false;
            region.height = size.1.unwrap_or(region.height);
            region.height_is_text_auto = size.1.is_none();
        }
        if let Some(target) = target {
            self.add_anchor_dependent(target as u64, id);
        }
        self.queue_geometry_change(id);
    }
}

/// The same point of a region and of another one, with a distance.
pub(crate) fn anchor_at(point: AnchorPoint, target: u64, (x, y): (f32, f32)) -> Anchor {
    Anchor {
        point,
        relative_to: None,
        relative_to_id: Some(target as usize),
        relative_point: point,
        x_offset: x,
        y_offset: y,
    }
}
