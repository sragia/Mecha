//! Links in the texts of frames: where the mouse finds them, and the scripts that hear of it.
//!
//! The mouse on a link is on no frame: `QuickJoinButtonTemplate` runs its `OnEnter` for
//! `OnHyperlinkEnter` too, and hands clicks on a link on to its own `OnClick`.

use iced::{Point, Rectangle, Size, Vector};
use rilua::vm::state::LuaState;
use rilua::{LuaApi, LuaApiMut, LuaResult, Val};
use sim_render::links;

use super::env::{WowLuaAppData, WowLuaEnv};
use super::env_events::fire_script_handler_state;
use super::methods::{
    borrow_state, borrow_state_mut, create_string, create_table_with_fields, frame_id_from_stack,
    frame_ref, table_set_num,
};
use crate::lua_bridge::FromStack;
use crate::render::font::WowFontSystem;
use crate::render::glyph::label_areas;
use crate::render::widget_text::WidgetTextLayout;
use crate::widget::{Frame, WidgetRegistry, WidgetType};

/// The part of a link that a text shows on one line.
#[derive(Debug, Clone, PartialEq)]
pub struct LinkArea {
    pub region: u64,
    /// The place of the link among the links of the text.
    index: usize,
    /// What stands between `|H` and `|h`.
    pub data: String,
    /// The link with its escape sequences.
    pub text: String,
    /// What the text shows of it.
    label: String,
    /// In the units of the region, from its top left corner, y down.
    pub bounds: Rectangle,
}

impl LinkArea {
    pub fn is_same_link(&self, other: &Self) -> bool {
        (self.region, self.index, &self.data) == (other.region, other.index, &other.data)
    }
}

#[derive(Debug, Clone, Copy)]
pub enum LinkScript<'a> {
    Enter,
    Leave,
    /// With the name of the mouse button.
    Click(&'a str),
}

impl WowLuaEnv {
    /// The link at a point in the coordinates of `Frame::layout_rect`, unless `mouse_frame`,
    /// the frame that takes the mouse there, covers it. `is_drawn` tells whether a text is
    /// not clipped at the point.
    pub fn link_at(
        &self,
        point: Point,
        mouse_frame: Option<u64>,
        is_drawn: impl Fn(&WidgetRegistry, u64) -> bool,
    ) -> Option<LinkArea> {
        let mut sim = self.state().borrow_mut();
        let texts: Vec<(u64, u64)> = texts_near(&sim.widgets, point)
            .filter(|&(_, text)| is_drawn(&sim.widgets, text))
            .collect();
        if texts.is_empty() {
            return None;
        }
        let frames = sim.get_strata_buckets()?.iter().flatten().rev().copied();
        let texts = from_the_top(frames, mouse_frame, &texts);
        let lua = self.lua.borrow();
        let fonts = lua
            .state()
            .app_data::<WowLuaAppData>()?
            .font_system
            .clone()?;
        texts.into_iter().find_map(|text| {
            let scale = sim.widgets.get(text)?.effective_scale;
            let offset = point - bounds_on_screen(&sim.widgets, text)?.position();
            let offset = Point::new(offset.x / scale, offset.y / scale);
            link_areas(&sim.widgets, text, &mut fonts.borrow_mut())
                .into_iter()
                .find(|area| area.bounds.contains(offset))
        })
    }

    pub fn run_link_script(&self, link: &LinkArea, script: LinkScript<'_>) -> crate::Result<()> {
        run_link_script(self.lua.borrow_mut().state_mut(), link, script)
    }
}

/// The texts of `frames`, which come from the top down to the one that takes the mouse. It
/// does not cover its own texts.
fn from_the_top(
    frames: impl Iterator<Item = u64>,
    mouse_frame: Option<u64>,
    texts: &[(u64, u64)],
) -> Vec<u64> {
    let mut reachable = Vec::new();
    for frame in frames {
        let own = texts.iter().rev().filter(|(owner, _)| *owner == frame);
        reachable.extend(own.map(|(_, text)| *text));
        if Some(frame) == mouse_frame {
            break;
        }
    }
    reachable
}

/// The visible texts with links at a point, each after its frame. A text without a size
/// still shows a line, so this looks as far around the rectangle as a letter may reach.
fn texts_near(widgets: &WidgetRegistry, point: Point) -> impl Iterator<Item = (u64, u64)> + '_ {
    let is_near = move |id: u64| {
        let around = widgets
            .get(id)
            .map_or(0.0, |text| text.font_size * text.effective_scale);
        bounds_on_screen(widgets, id).is_some_and(|bounds| bounds.expand(around).contains(point))
    };
    widgets
        .link_frames()
        .filter_map(|id| widgets.get(id))
        .flat_map(|frame| frame.children.iter().map(|text| (frame.id, *text)))
        .filter(move |&(_, text)| shows_links(widgets, text) && is_near(text))
        .filter(|&(_, text)| !listeners(widgets, text).is_empty())
}

fn shows_links(widgets: &WidgetRegistry, id: u64) -> bool {
    widgets.get(id).is_some_and(|region| {
        region.widget_type == WidgetType::FontString
            && region.visible
            && region.text.as_deref().is_some_and(links::has_links)
    }) && widgets.is_ancestor_visible(id)
}

/// The frames whose scripts hear of the links of a region.
fn listeners(widgets: &WidgetRegistry, region: u64) -> Vec<u64> {
    let owner = widgets.get(region).and_then(|region| region.parent_id);
    owner.map_or_else(Vec::new, |owner| widgets.link_listeners(owner))
}

fn bounds_on_screen(widgets: &WidgetRegistry, id: u64) -> Option<Rectangle> {
    let rect = widgets.get(id)?.layout_rect?;
    let rect = crate::layout::apply_scroll_offsets(widgets, id, rect);
    let size = Size::new(rect.width, rect.height);
    Some(Rectangle::new(Point::new(rect.x, rect.y), size))
}

/// The links that a region shows, line by line.
fn link_areas(widgets: &WidgetRegistry, id: u64, fonts: &mut WowFontSystem) -> Vec<LinkArea> {
    let Some((region, bounds)) = widgets.get(id).zip(bounds_on_screen(widgets, id)) else {
        return Vec::new();
    };
    let Some(text) = WidgetTextLayout::of_font_string(fonts, region, bounds, 1.0) else {
        return Vec::new();
    };
    let written = region.text.as_deref().unwrap_or_default();
    let (links, letters) = (links::links(written), sim_render::strip_wow_markup(written));
    let origin = bounds.position() - Point::ORIGIN;
    label_areas(fonts, region, &text.as_drawn(region))
        .into_iter()
        .filter_map(|area| {
            let link = links.get(area.link)?;
            let label = links::visible_label(written, link);
            Some(LinkArea {
                region: id,
                index: area.link,
                data: link.data.clone(),
                text: link.text.clone(),
                label: letters
                    .chars()
                    .skip(label.start)
                    .take(label.len())
                    .collect(),
                bounds: in_units_of(region, area.bounds, origin),
            })
        })
        .collect()
}

fn in_units_of(region: &Frame, bounds: Rectangle, origin: Vector) -> Rectangle {
    let corner = bounds.position() - origin;
    let scale = region.effective_scale;
    Rectangle::new(
        Point::new(corner.x / scale, corner.y / scale),
        Size::new(bounds.width / scale, bounds.height / scale),
    )
}

/// Run a link script of every frame that hears of the link.
///
/// VERIFIED (wiki, UIHANDLER_OnHyperlinkClick): the arguments, and that `left` and `bottom`
/// count from the top left corner of the region, as Blizzard's tooltips for links use them.
/// INFERRED: a secret text gives secret links.
fn run_link_script(
    state: &mut LuaState,
    link: &LinkArea,
    script: LinkScript<'_>,
) -> crate::Result<()> {
    let (frames, secret) = {
        let widgets = &borrow_state(state)?.widgets;
        let secret = widgets
            .get(link.region)
            .is_some_and(|region| region.secret_text);
        (listeners(widgets, link.region), secret)
    };
    let string = |state: &mut LuaState, text: &str| match secret {
        true => rilua::table_security::wrap_host_secret_string(state, text),
        false => create_string(state, text),
    };
    for frame in frames {
        let (name, button) = match script {
            LinkScript::Enter => ("OnHyperlinkEnter", None),
            LinkScript::Leave => ("OnHyperlinkLeave", None),
            LinkScript::Click(button) => ("OnHyperlinkClick", Some(button)),
        };
        let mut arguments = Vec::new();
        if !matches!(script, LinkScript::Leave) {
            arguments.push(string(state, &link.data));
            arguments.push(string(state, &link.text));
            arguments.extend(button.map(|button| create_string(state, button)));
            arguments.push(frame_ref(state, link.region)?);
            let Rectangle {
                x,
                y,
                width,
                height,
            } = link.bounds;
            let numbers = [x, -(y + height), width, height];
            arguments.extend(numbers.map(|number| Val::Num(f64::from(number))));
        }
        fire_script_handler_state(state, frame, name, arguments)?;
    }
    Ok(())
}

/// Every link in the texts of a region or of a frame with its children, once.
fn links_within(state: &LuaState, root: u64) -> LuaResult<Vec<LinkArea>> {
    let fonts = state
        .app_data::<WowLuaAppData>()
        .and_then(|app| app.font_system.clone());
    let sim = borrow_state(state)?;
    let mut links = Vec::new();
    let mut open = vec![root];
    while let (Some(id), Some(fonts)) = (open.pop(), &fonts) {
        let Some(frame) = sim.widgets.get(id) else {
            continue;
        };
        open.extend(frame.children.iter().rev());
        if shows_links(&sim.widgets, id) {
            links.extend(link_areas(&sim.widgets, id, &mut fonts.borrow_mut()));
        }
    }
    links.dedup_by(|next, link| next.is_same_link(link));
    Ok(links)
}

/// `A_Admin.GetLinks(frame)`: a table for each visible link in the texts of a frame and its
/// children, with `region`, `index`, `link`, `text`, `label` and whether a frame hears of it.
pub(crate) fn get_links(state: &mut LuaState) -> LuaResult<u32> {
    let root = frame_id_from_stack(state, 1)?;
    borrow_state_mut(state)?.ensure_layout_rects();
    let links = links_within(state, root)?;
    let list = state.gc.alloc_table(rilua::vm::table::Table::new());
    state.push(Val::Table(list));
    for (place, link) in links.iter().enumerate() {
        let heard = !listeners(&borrow_state(state)?.widgets, link.region).is_empty();
        let fields = [
            ("region", frame_ref(state, link.region)?),
            ("index", Val::Num(link.index as f64)),
            ("link", create_string(state, &link.data)),
            ("text", create_string(state, &link.text)),
            ("label", create_string(state, &link.label)),
            ("heard", Val::Bool(heard)),
        ];
        let entry = create_table_with_fields(state, &fields);
        table_set_num(state, list, (place + 1) as f64, entry);
    }
    Ok(1)
}

fn put_mouse_on(state: &mut LuaState, link: &LinkArea) -> LuaResult<()> {
    let mut sim = borrow_state_mut(state)?;
    let origin = bounds_on_screen(&sim.widgets, link.region).map(|bounds| bounds.position());
    let scale = (sim.widgets.get(link.region)).map_or(1.0, |region| region.effective_scale);
    let center = link.bounds.center();
    let position = origin.map(|origin| (origin.x + center.x * scale, origin.y + center.y * scale));
    sim.set_mouse_position(position);
    drop(sim);
    super::mouseover::hover(state, None)
}

/// `A_Admin.RunLinkScript(region, index, script [, button])`, with a link of `GetLinks`.
/// The mouse goes to the link for `OnHyperlinkEnter`.
pub(crate) fn run_link_script_from_lua(state: &mut LuaState) -> LuaResult<u32> {
    let region = frame_id_from_stack(state, 1)?;
    let index = f64::from_stack(state, 2)? as usize;
    let script = String::from_stack(state, 3)?;
    let button = Option::<String>::from_stack(state, 4)?;
    let links = links_within(state, region)?;
    let Some(link) = links.iter().find(|link| link.index == index) else {
        return Ok(0);
    };
    let script = match script.as_str() {
        "OnHyperlinkEnter" => {
            put_mouse_on(state, link)?;
            LinkScript::Enter
        }
        "OnHyperlinkLeave" => LinkScript::Leave,
        _ => LinkScript::Click(button.as_deref().unwrap_or("LeftButton")),
    };
    run_link_script(state, link, script)
        .map_err(|error| rilua::runtime_error(error.to_string()))?;
    Ok(0)
}
