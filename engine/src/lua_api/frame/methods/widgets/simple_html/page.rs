//! The texts and pictures of a page, which are regions of its frame.
//!
//! Where they go is that of the 3.3.5 client (whoa and benilla-wotlk, `CSimpleHTML`): a text hangs
//! below the text before it, and a picture only moves the next text down.

use super::super::super::text_attribute_event::{
    MeasurementInputChange, apply_auto_text_height, refresh_after_measurement_input_change,
    write_native_text,
};
use super::super::texture::set_texture_file;
use super::fonts::font_of_new_text;
use super::with_page;
use crate::lua_api::frame::methods::button_anchor_hierarchy::{
    apply_font_source_to_frame, store_font_object_for_frame,
};
use crate::lua_api::globals::create_frame::helpers_shared::apply_addon_ownership;
use crate::lua_api::methods::{borrow_state, borrow_state_mut, forget_frame_ref};
use crate::lua_api::simple_html::markup::{Block, Image, Paragraph, read_page};
use crate::lua_api::simple_html::{HtmlBlock, HtmlContent, HtmlText, HtmlTextType, SimpleHtmlData};
use crate::lua_api::state::SimState;
use crate::widget::{
    Anchor, AnchorPoint, FontProperties, Frame, TextJustify, WidgetType, anchor_at,
};
use rilua::vm::state::LuaState;
use rilua::{LuaResult, Val};

/// `SetText`: replace the page. A source that is not a page shows as it is.
pub(super) fn show(
    state: &mut LuaState,
    id: u64,
    source: &str,
    ignore_markup: bool,
    secret: bool,
) -> LuaResult<()> {
    clear(state, id)?;
    let link_format = with_page(state, id, |page| page.hyperlink_format.clone())?;
    let blocks = link_format
        .filter(|_| !ignore_markup)
        .and_then(|link_format| read_page(source, &link_format));
    let as_it_is = || {
        vec![Block::Text(Paragraph {
            text_type: HtmlTextType::P,
            align: None,
            text: source.to_string(),
        })]
    };
    let mut page = NewPage {
        id,
        width: page_width(&*borrow_state(state)?, id),
        above: None,
        gap: 0.0,
        blocks: Vec::new(),
    };
    for block in blocks.unwrap_or_else(as_it_is) {
        match block {
            Block::Text(paragraph) => page.add_text(state, paragraph, secret)?,
            Block::Image(image) => page.add_image(state, image)?,
        }
    }
    let blocks = page.blocks;
    with_page(state, id, |page| page.blocks = blocks)?;
    borrow_state_mut(state)?.invalidate_strata_buckets();
    fit_contents(state, id);
    Ok(())
}

fn clear(state: &mut LuaState, id: u64) -> LuaResult<()> {
    let blocks = with_page(state, id, |page| std::mem::take(&mut page.blocks))?;
    let regions: Vec<u64> = blocks.iter().flatten().map(|block| block.region).collect();
    for &region in &regions {
        store_font_object_for_frame(state, region, Val::Nil)?;
        borrow_state_mut(state)?.widgets.drop_region(region);
    }
    with_page(state, id, |page| page.spare_regions.extend(regions))?;
    Ok(())
}

/// The texts are as wide as the frame is now. A later size does not change them (DBM, Total RP 3,
/// Lorekeeper and others set the text again after it). INFERRED: a width from the points of the
/// frame counts as well.
fn page_width(sim: &SimState, id: u64) -> f32 {
    let Some(frame) = sim.widgets.get(id) else {
        return 0.0;
    };
    if frame.width > 0.0 && !frame.has_pinned_horizontal_span() {
        return frame.width;
    }
    let rect =
        crate::layout::compute_frame_rect(&sim.widgets, id, sim.screen_width, sim.screen_height);
    rect.width.max(0.0) / frame.text_layout_scale()
}

/// A page while its regions are made.
struct NewPage {
    id: u64,
    width: f32,
    /// The text that the next block hangs from.
    above: Option<u64>,
    /// The distance to it.
    gap: f32,
    blocks: Vec<HtmlBlock>,
}

impl NewPage {
    fn add_text(
        &mut self,
        state: &mut LuaState,
        paragraph: Paragraph,
        secret: bool,
    ) -> LuaResult<()> {
        let region = new_region(state, self.id, WidgetType::FontString)?;
        let place = self.place(AnchorPoint::TopLeft);
        if let Some(text) = borrow_state_mut(state)?.widgets.get_mut(region) {
            if self.width > 0.0 {
                text.width = self.width;
                text.width_is_text_auto = false;
            }
            if let Some(align) = paragraph.align {
                text.justify_h = align;
                text.own_font_property(FontProperties::JUSTIFY_H);
            }
        }
        borrow_state_mut(state)?
            .widgets
            .replace_anchors(region, Some(place));
        let font = font_of_new_text(state, self.id, paragraph.text_type);
        store_font_object_for_frame(state, region, font)?;
        apply_font_source_to_frame(state, region, font)?;
        let text = HtmlText {
            text: paragraph.text,
            secret,
        };
        self.blocks.push(HtmlBlock {
            region,
            gap: self.gap,
            content: HtmlContent::Text {
                text_type: paragraph.text_type,
                waiting: write_text(state, region, text)?,
            },
        });
        self.above = Some(region);
        // Not negative: 3.3.5 clamps it, and an own spacing of a font is positive.
        self.gap = text_spacing(&*borrow_state(state)?, region).max(0.0);
        Ok(())
    }

    fn add_image(&mut self, state: &mut LuaState, image: Image) -> LuaResult<()> {
        let region = new_region(state, self.id, WidgetType::Texture)?;
        let file_height = set_texture_file(state, region, &image.source)?;
        let place = image.point.map(|point| self.place(point));
        if let Some(texture) = borrow_state_mut(state)?.widgets.get_mut(region) {
            texture.width = image.width.max(0.0);
            texture.height = image.height.max(0.0);
        }
        borrow_state_mut(state)?
            .widgets
            .replace_anchors(region, place);
        let height = Some(image.height).filter(|height| *height > 0.0);
        let height = height.unwrap_or(file_height);
        self.blocks.push(HtmlBlock {
            region,
            gap: self.gap,
            content: HtmlContent::Image { height },
        });
        if !image.floats {
            self.gap += height;
        }
        Ok(())
    }

    /// Before the first text, everything starts at the top of the frame, also after a picture.
    fn place(&self, point: AnchorPoint) -> Anchor {
        let Some(above) = self.above else {
            return anchor_at(point, self.id, (0.0, 0.0));
        };
        let below = match point {
            AnchorPoint::Top => AnchorPoint::Bottom,
            AnchorPoint::TopRight => AnchorPoint::BottomRight,
            _ => AnchorPoint::BottomLeft,
        };
        // `-gap` would be -0 without a gap, and Lua shows it as such.
        Anchor {
            relative_point: below,
            ..anchor_at(point, above, (0.0, 0.0 - self.gap))
        }
    }
}

/// A region at the end of the frame's list. It takes the place of one from a former page.
fn new_region(state: &mut LuaState, page: u64, kind: WidgetType) -> LuaResult<u64> {
    let mut region = Frame::new(kind, None, Some(page));
    apply_addon_ownership(state, Some(page), &mut region)?;
    let spare = with_page(state, page, |page| page.spare_regions.pop())?.flatten();
    let id = spare.unwrap_or(region.id);
    if spare.is_some() {
        forget_frame_ref(state, id);
    }
    let mut sim = borrow_state_mut(state)?;
    if spare.is_some() {
        sim.widgets.reuse_region(id, region);
    } else {
        sim.widgets.register(region);
    }
    sim.widgets.add_child(page, id);
    Ok(id)
}

/// Without a font a text cannot show. Gives back what has to wait for one.
fn write_text(state: &mut LuaState, region: u64, text: HtmlText) -> LuaResult<Option<HtmlText>> {
    let has_font = borrow_state(state)?
        .widgets
        .get(region)
        .is_some_and(|region| region.font.is_some());
    if !has_font {
        return Ok(Some(text));
    }
    write_native_text(state, region, Some(text.text), text.secret)?;
    Ok(None)
}

/// A FontString got its first font: if it belongs to a page, its text shows now.
pub(crate) fn show_waiting_text(state: &mut LuaState, region: u64) -> LuaResult<()> {
    let waiting = {
        let mut sim = borrow_state_mut(state)?;
        let page = sim.widgets.get(region).and_then(|region| region.parent_id);
        let page = page.and_then(|id| sim.widgets.get_mut(id)?.simple_html.as_mut());
        page.and_then(|page| page.take_waiting_text(region))
    };
    waiting.map_or(Ok(()), |text| {
        write_native_text(state, region, Some(text.text), text.secret)
    })
}

fn text_spacing(sim: &SimState, region: u64) -> f32 {
    let region = sim.widgets.get(region);
    region.map_or(0.0, |region| region.text_line_spacing)
}

fn page_of(sim: &SimState, id: u64) -> Option<&SimpleHtmlData> {
    sim.widgets.get(id)?.simple_html.as_deref()
}

/// A text of the page, as `GetTextData` gives it.
pub(super) struct TextNode {
    pub(super) text_type: HtmlTextType,
    pub(super) align: TextJustify,
    pub(super) text: String,
}

pub(super) fn text_nodes(sim: &SimState, id: u64) -> Vec<TextNode> {
    let blocks = page_of(sim, id).into_iter().flat_map(|page| &page.blocks);
    let nodes = blocks.filter_map(|block| {
        let HtmlContent::Text { text_type, waiting } = &block.content else {
            return None;
        };
        let region = sim.widgets.get(block.region)?;
        let waiting = waiting.as_ref().map(|waiting| &waiting.text);
        Some(TextNode {
            text_type: *text_type,
            align: region.justify_h,
            text: waiting
                .or(region.text.as_ref())
                .cloned()
                .unwrap_or_default(),
        })
    });
    nodes.collect()
}

/// INFERRED: down to the lowest end of a text or picture.
pub(super) fn content_height(sim: &SimState, id: u64) -> f32 {
    let mut above = 0.0;
    let mut lowest: f32 = 0.0;
    for block in page_of(sim, id).into_iter().flat_map(|page| &page.blocks) {
        let top = above + block.gap;
        match block.content {
            HtmlContent::Text { .. } => {
                above = top + text_height(sim, block.region);
                lowest = lowest.max(above);
            }
            HtmlContent::Image { height } => lowest = lowest.max(top + height),
        }
    }
    lowest
}

/// An empty text takes no space, although `GetHeight` gives 1 for it.
fn text_height(sim: &SimState, region: u64) -> f32 {
    let region = sim.widgets.get(region);
    let shown = region.filter(|region| region.text.as_deref().is_some_and(|text| !text.is_empty()));
    shown.map_or(0.0, |region| {
        sim.widgets.round_layout_dimension(region, region.height)
    })
}

/// `resizeToFitContents`: the frame is as high as its page.
pub(crate) fn fit_contents(state: &mut LuaState, id: u64) {
    let height = borrow_state(state).ok().and_then(|sim| {
        let frame = sim.widgets.get(id)?;
        let fits = frame.fits_simple_html_contents();
        fits.then(|| content_height(&sim, id))
    });
    if let Some(height) = height {
        apply_auto_text_height(state, id, height, true);
    }
}

/// Such a frame got another width. INFERRED: it breaks its lines again, unlike other pages.
pub(crate) fn rewrap(state: &mut LuaState, id: u64) {
    for region in fit_texts_to_width(state, id).unwrap_or_default() {
        refresh_after_measurement_input_change(state, region, MeasurementInputChange::WrapWidth);
    }
    fit_contents(state, id);
}

/// Give the texts the width of the page, and return those that had another one.
fn fit_texts_to_width(state: &LuaState, id: u64) -> LuaResult<Vec<u64>> {
    let mut sim = borrow_state_mut(state)?;
    let width = page_width(&sim, id);
    let blocks = page_of(&sim, id).into_iter().flat_map(|page| &page.blocks);
    let texts = blocks.filter(|block| matches!(block.content, HtmlContent::Text { .. }));
    let texts: Vec<u64> = texts.map(|block| block.region).collect();
    let mut changed = Vec::new();
    for region in texts {
        let Some(text) = sim.widgets.get_mut(region) else {
            continue;
        };
        if width <= 0.0 || (text.width == width && !text.width_is_text_auto) {
            continue;
        }
        text.width = width;
        text.width_is_text_auto = false;
        sim.widgets.mark_rect_dirty(region);
        sim.widgets.mark_visual_dirty(region);
        changed.push(region);
    }
    Ok(changed)
}
