<<<<<<< ce63f9166c312ce47db5a1c9aeb37959fedffe5d
//! Edit boxes before a frame, before a key and after a host call: their regions show the
//! current text, then the scripts run. The order is that of the client (3.3.5: whoa,
//! `CSimpleEditBox::UpdateDirtyBits`): text, selection, cursor with `OnCursorChanged`, and
//! `OnTextChanged` at last. See docs/specs/editbox-regions.md.
=======
//! EditBox presentation and text notifications at dirty flushes and at host boundaries.
>>>>>>> 93e99daa8cfe8803d7dfdef9794b9b8b6307e151

use std::cell::RefCell;
use std::rc::Rc;

use rilua::{LuaApiMut, vm::state::LuaState};
use rilua::{LuaResult, Val};

use super::SimState;
use super::env::{WowLuaAppData, WowLuaEnv};
use super::env_events::fire_script_handler_state;
use super::frame::methods::button_anchor_hierarchy::take_font_of;
use super::frame::methods::core_state::size::set_native_height;
use super::frame::methods::text_attribute_event::write_editbox_text;
use super::methods::{borrow_state, borrow_state_mut};
use crate::render::editbox_layout::editbox_lines;
use crate::render::font::WowFontSystem;
use crate::widget::anchor_at;
use crate::widget::editbox::{EditBoxForm, ShownMarks, TextArea};
use crate::widget::{AnchorPoint, EditBoxRegions, Frame};

/// VERIFIED (Wrath 12340, `docs/wowdecomp-audit/cataclysm-15595.md`, C10; Retail, PTR,
/// Forever and Mists, clean room answer 332): the client sends `OnCursorChanged`, then
/// `OnTextChanged`, from its frame update only. INFERRED for Era and Anniversary.
/// Known deviation: all clients but Wrath also send both when the outermost Lua call returns.
const FLUSHES_TEXT_AT_HOST_BOUNDARY: bool = !matches!(
    crate::client_profile::ACTIVE,
    crate::client_profile::ClientProfile::Wrath
);

/// The arguments of `OnCursorChanged`: x, y, width and height.
type CursorGeometry = [f32; 4];

/// Where a visible edit box has room for its text.
struct EditBoxSpace {
    regions: EditBoxRegions,
    size: (f32, f32),
    /// Left, right, top, bottom.
    insets: (f32, f32, f32, f32),
    multi_line: bool,
    has_point: bool,
}

pub(crate) fn flush(env: &WowLuaEnv) -> crate::Result<()> {
    flush_state(env.rilua_mut().state_mut())
}

/// The update of all visible edit boxes. The loader may already be executing inside Lua, so
/// this takes no `WowLuaEnv`, whose owning cell it would borrow.
pub(crate) fn flush_state(state: &mut LuaState) -> crate::Result<()> {
    let ids = {
        let mut sim = borrow_state_mut(state)?;
        sim.ensure_heartbeat_layout_rects();
        visible_edit_boxes(&sim, |_| true)
    };
<<<<<<< ce63f9166c312ce47db5a1c9aeb37959fedffe5d
    ids.into_iter().try_for_each(|id| update(state, id, false))
=======
    let ids = editbox_ids(env.state());
    flush_updates(env.state(), fonts.as_ref(), ids, false, |id, name, args| {
        if name == "OnCursorChanged" {
            publish_editor_scroll_range(env.rilua_mut().state_mut(), id)?;
        }
        env.dispatch_script_handler(id, name, args).map(|_| ())
    })
>>>>>>> 93e99daa8cfe8803d7dfdef9794b9b8b6307e151
}

/// Simulator host boundary: defer user-input changes until keyboard dispatch completes.
/// R88h233 verifies the native scheduled route, not this host boundary.
pub(crate) fn flush_at_host_boundary(env: &WowLuaEnv) -> crate::Result<()> {
    let mut lua = env.rilua_mut();
    let state = lua.state_mut();
    let defer_user_input = state
        .app_data::<WowLuaAppData>()
        .ok_or_else(|| crate::Error::Other("missing WowLuaAppData".to_string()))?
        .host_input_depth
        .get()
        > 0;
    flush_state_at_host_boundary_with_mode(state, defer_user_input)
}

pub(crate) fn flush_state_at_host_boundary(state: &mut LuaState) -> crate::Result<()> {
    flush_state_at_host_boundary_with_mode(state, false)
}

/// After a script that runs for a key: what the script changed. What the key itself changed
/// follows when the key is done.
pub(crate) fn flush_during_input(state: &mut LuaState) -> crate::Result<()> {
    flush_state_at_host_boundary_with_mode(state, true)
}

/// Before a key that needs the lines of the text (whoa, `CSimpleEditBox::OnLayerKeyDown`).
pub(crate) fn flush_edit_box(state: &mut LuaState, id: u64) -> crate::Result<()> {
    super::rect_geometry::resolve_queryable_rect(state, id)?;
    update(state, id, true)
}

fn flush_state_at_host_boundary_with_mode(
    state: &mut LuaState,
    defer_user_input: bool,
) -> crate::Result<()> {
<<<<<<< ce63f9166c312ce47db5a1c9aeb37959fedffe5d
    if state.call_depth != 0 {
        return Ok(());
    }
    deliver_text_changes(state, defer_user_input)
}

/// A script pressed a key and waits for the result, so the client cannot report it later.
pub(crate) fn flush_scripted_input(state: &mut LuaState) -> crate::Result<()> {
    deliver_text_changes(state, false)
}

/// The client does not wait with a changed text for the next frame here, so that a host call
/// sees what it leads to. What `OnTextChanged` itself changes comes a frame later, as in the
/// client.
fn deliver_text_changes(state: &mut LuaState, defer_user_input: bool) -> crate::Result<()> {
    if !DRAINS_TEXT_AT_HOST_BOUNDARY {
        return Ok(());
    }
    let changed = visible_edit_boxes(&*borrow_state(state)?, |frame| {
        frame.has_editbox_text_change(defer_user_input)
    });
    for id in changed {
        super::rect_geometry::resolve_queryable_rect(state, id)?;
        update(state, id, defer_user_input)?;
    }
    Ok(())
}

fn visible_edit_boxes(sim: &SimState, filter: impl Fn(&Frame) -> bool) -> Vec<u64> {
    let is_wanted = |id: &u64| {
        sim.widgets.get(*id).is_some_and(&filter) && sim.widgets.is_ancestor_visible(*id)
    };
    let mut ids: Vec<_> = sim.widgets.iter_editbox_ids().filter(is_wanted).collect();
    ids.sort_unstable();
    ids
}

fn update(state: &mut LuaState, id: u64, defer_user_input: bool) -> crate::Result<()> {
    let cursor = refresh(state, id)?;
    // A change that a script below makes belongs to the next update.
    let text_change = take_visible_text_change(state, id, defer_user_input)?;
    if let Some(geometry) = cursor {
        publish_editor_scroll_range(state, id)?;
        let arguments = geometry.map(|value| Val::Num(value.into()));
        fire_script_handler_state(state, id, "OnCursorChanged", arguments.to_vec())?;
    }
    if let Some(user_input) = text_change {
        let arguments = vec![Val::Bool(user_input)];
        fire_script_handler_state(state, id, "OnTextChanged", arguments)?;
    }
    Ok(())
}

/// VERIFIED (R88h233): the native default scheduled pass requires effective visibility.
/// The simulator also uses this gate at host boundaries; other native routes are UNKNOWN.
fn take_visible_text_change(
    state: &LuaState,
    id: u64,
    defer_user_input: bool,
) -> LuaResult<Option<bool>> {
    let mut sim = borrow_state_mut(state)?;
    if !sim.widgets.is_ancestor_visible(id) {
        return Ok(None);
    }
    let frame = sim.widgets.get_mut(id);
    Ok(frame.and_then(|frame| frame.take_editbox_text_change(defer_user_input)))
}

/// Bring the regions of an edit box up to date. Gives the cursor when it has moved.
fn refresh(state: &mut LuaState, id: u64) -> LuaResult<Option<CursorGeometry>> {
    let Some(space) = read_space(&*borrow_state(state)?, id) else {
        return Ok(None);
    };
    take_font_of(state, id, space.regions.text)?;
    place_text(state, id, &space)?;
    let is_new = shape_text(state, id, &space)?;
    fit_height(state, id, &space)?;
    let marks = {
        let mut sim = borrow_state_mut(state)?;
        let frame = sim.widgets.get_mut(id);
        frame.and_then(Frame::take_changed_editbox_marks)
    };
    let Some(marks) = marks else {
        return Ok(None);
    };
    show_text(state, id, &space, &marks, is_new)?;
    place_marks(state, id, &space, &marks)
}

fn read_space(sim: &SimState, id: u64) -> Option<EditBoxSpace> {
    let frame = sim.widgets.get(id)?;
    let rect = frame.layout_rect?;
    if !sim.widgets.is_ancestor_visible(id) {
        return None;
    }
    let scale = frame.text_layout_scale();
    Some(EditBoxSpace {
        regions: frame.editbox_regions?,
        size: (rect.width / scale, rect.height / scale),
        insets: frame.editbox_text_insets,
        multi_line: frame.editbox_multi_line,
        has_point: !frame.anchors.is_empty(),
    })
}

/// The client moves the text only when the size or the insets change (whoa,
/// `CSimpleEditBox::UpdateSizes`), so that an addon can move it as well. MEASURED on Retail
/// (docs/wiki/investigations/fontstring-default-anchors.md): without a point of the box, the text
/// has none either.
fn place_text(state: &LuaState, id: u64, space: &EditBoxSpace) -> LuaResult<()> {
    let mut sim = borrow_state_mut(state)?;
    let Some(frame) = sim.widgets.get_mut(id) else {
        return Ok(());
    };
    let place = Some((space.size, space.insets, space.has_point));
    let presentation = frame.editbox_presentation_mut();
    if presentation.place == place {
        return Ok(());
    }
    presentation.place = place;
    let (left, right, top, bottom) = space.insets;
    let width = (space.size.0 - left - right).max(0.0);
    let height = (space.size.1 - top - bottom).max(0.0);
    let anchor = anchor_at(AnchorPoint::TopLeft, id, (left, -top));
    sim.widgets.place_region(
        space.regions.text,
        space.has_point.then_some(anchor),
        (width, (!space.multi_line).then_some(height)),
    );
    Ok(())
}

/// Break the text into lines, if it or its form has changed.
fn shape_text(state: &LuaState, id: u64, space: &EditBoxSpace) -> LuaResult<bool> {
    let fonts: Option<Rc<RefCell<WowFontSystem>>> = state
        .app_data::<WowLuaAppData>()
        .and_then(|data| data.font_system.clone());
    let mut sim = borrow_state_mut(state)?;
    let (Some(edit_box), Some(text)) = (sim.widgets.get(id), sim.widgets.get(space.regions.text))
    else {
        return Ok(false);
    };
    let raster_scale = fonts.as_ref().map(|fonts| fonts.borrow().raster_scale());
    let form = EditBoxForm::of(edit_box, text, raster_scale.unwrap_or(1.0));
    let presentation = edit_box.editbox_presentation.as_deref();
    if presentation.is_some_and(|presentation| presentation.matches(edit_box, text, &form)) {
        return Ok(false);
    }
    let shown = edit_box.shown_editbox_text();
    let font = text.font.clone();
    let lines = fonts.zip(font.as_deref()).and_then(|(fonts, font)| {
        editbox_lines(
            &mut fonts.borrow_mut(),
            &form.request(&shown, font),
            form.scale,
        )
    });
    let source = (edit_box.editbox_text().to_string(), font);
    if let Some(frame) = sim.widgets.get_mut(id) {
        frame.editbox_presentation_mut().set_lines(
            source,
            form,
            shown.len(),
            lines.unwrap_or_default(),
        );
    }
    Ok(true)
}

/// Several lines decide about the height of their edit box, whatever an addon has set (whoa,
/// `CSimpleEditBox::UpdateVisibleText`).
fn fit_height(state: &mut LuaState, id: u64, space: &EditBoxSpace) -> LuaResult<()> {
    let height = {
        let sim = borrow_state(state)?;
        let frame = sim.widgets.get(id);
        let presentation = frame.and_then(|frame| frame.editbox_presentation.as_deref());
        presentation.map_or(0.0, |presentation| presentation.lines.height)
    };
    if !space.multi_line || height <= 0.0 {
        return Ok(());
    }
    let (_, _, top, bottom) = space.insets;
    if set_native_height(state, id, height + top + bottom)? {
        borrow_state_mut(state)?.widgets.note_content_change(id);
    }
    Ok(())
}

fn show_text(
    state: &mut LuaState,
    id: u64,
    space: &EditBoxSpace,
    marks: &ShownMarks,
    is_new: bool,
) -> LuaResult<()> {
    let (text, secret, height) = {
        let mut sim = borrow_state_mut(state)?;
        let Some(frame) = sim.widgets.get_mut(id) else {
            return Ok(());
        };
        let secret = frame.secret_text;
        let presentation = frame.editbox_presentation_mut();
        if !presentation.show_cursor(marks.cursor) && !is_new {
            return Ok(());
        }
        let height = space.multi_line.then_some(presentation.lines.height);
        (presentation.visible_text(), secret, height)
    };
    write_editbox_text(state, space.regions.text, text, secret, height)
}

/// Place the selection and the cursor on the text.
fn place_marks(
    state: &LuaState,
    id: u64,
    space: &EditBoxSpace,
    marks: &ShownMarks,
) -> LuaResult<Option<CursorGeometry>> {
    let mut sim = borrow_state_mut(state)?;
    let Some(frame) = sim.widgets.get_mut(id) else {
        return Ok(None);
    };
    let presentation = frame.editbox_presentation_mut();
    presentation.blink_time = 0.0;
    let selection = marks.selection.clone();
    let selection = selection.map_or([None; 3], |bytes| presentation.selection_areas(bytes));
    let cursor = presentation.cursor_area(marks.cursor);
    let geometry = cursor.map(|area| {
        let x = presentation.x_from_aligned_side(area.x);
        [x, 0.0 - area.top, area.width, area.height]
    });
    // The text stands in the middle of a single line, and at the top of several.
    let middle = (!space.multi_line).then_some(presentation.lines.height / 2.0);
    let EditBoxRegions {
        text,
        selection: blocks,
        cursor: cursor_id,
    } = space.regions;
    for (block, area) in blocks.into_iter().zip(selection) {
        place_area(&mut sim, block, text, middle, area);
        show_region(&mut sim, block, area.is_some());
    }
    place_area(&mut sim, cursor_id, text, middle, cursor);
    show_region(&mut sim, cursor_id, cursor.is_some() && marks.is_focused);
    Ok(geometry)
}

fn place_area(
    sim: &mut SimState,
    region: u64,
    text: u64,
    middle: Option<f32>,
    area: Option<TextArea>,
) {
    let Some(area) = area else {
        return;
    };
    let (point, y) = match middle {
        Some(middle) => (AnchorPoint::Left, middle - area.top - area.height / 2.0),
        None => (AnchorPoint::TopLeft, -area.top),
    };
    let anchor = anchor_at(point, text, (area.x, y));
    let size = (area.width, Some(area.height));
    sim.widgets.place_region(region, Some(anchor), size);
}

fn show_region(sim: &mut SimState, id: u64, shown: bool) {
    if (sim.widgets.get(id)).is_some_and(|region| region.visible != shown) {
        sim.set_frame_visible(id, shown);
    }
}

/// Let the cursor of the focused edit box blink.
pub(crate) fn blink(state: &LuaState, elapsed: f64) -> LuaResult<()> {
    let mut sim = borrow_state_mut(state)?;
    let focused = sim.focused_frame_id;
    let Some(id) = focused.filter(|id| sim.widgets.is_ancestor_visible(*id)) else {
        return Ok(());
    };
    let Some(frame) = sim.widgets.get_mut(id) else {
        return Ok(());
    };
    let (speed, regions) = (frame.editbox_blink_speed, frame.editbox_regions);
    let (Some(regions), Some(presentation)) = (regions, &mut frame.editbox_presentation) else {
        return Ok(());
    };
    presentation.blink_time += elapsed;
    if speed <= 0.0 || presentation.blink_time <= speed {
        return Ok(());
    }
    presentation.blink_time = 0.0;
    let cursor = sim.widgets.get(regions.cursor);
    let is_shown = cursor.is_some_and(|cursor| cursor.visible);
    show_region(&mut sim, regions.cursor, !is_shown);
    Ok(())
}

fn publish_editor_scroll_range(state: &mut LuaState, editor: u64) -> LuaResult<()> {
    let scroll = multiline_scroll_parent(&*borrow_state(state)?, editor);
=======
    if !FLUSHES_TEXT_AT_HOST_BOUNDARY || state.call_depth != 0 {
        return Ok(());
    }
    let (sim, fonts) = flush_inputs(state)?;
    loop {
        let ids = pending_text_ids(&sim.borrow(), defer_user_input);
        if ids.is_empty() {
            return Ok(());
        }
        for &id in &ids {
            super::rect_geometry::resolve_queryable_targets(state, id)?;
        }
        flush_updates(
            &sim,
            fonts.as_ref(),
            ids,
            defer_user_input,
            |id, name, args| fire_update(state, id, name, args),
        )?;
    }
}

/// The visible boxes with a text change to send. Host boundaries without one must not need a
/// mutable state borrow, so callers may keep reading `SimState` across `eval`.
fn pending_text_ids(sim: &SimState, defer_user_input: bool) -> Vec<u64> {
    let is_pending = |&id: &u64| {
        sim.widgets
            .get(id)
            .is_some_and(|frame| frame.has_editbox_text_change(defer_user_input))
            && sim.widgets.is_ancestor_visible(id)
    };
    let mut ids: Vec<u64> = sim.widgets.iter_editbox_ids().filter(is_pending).collect();
    ids.sort_unstable();
    ids
}

/// The loader may already be executing inside Lua. Never borrow its owning cell.
pub(crate) fn flush_state(state: &mut LuaState) -> crate::Result<()> {
    let (sim, fonts) = flush_inputs(state)?;
    let ids = editbox_ids(&sim);
    flush_updates(&sim, fonts.as_ref(), ids, false, |id, name, args| {
        fire_update(state, id, name, args)
    })
}

type FlushInputs = (Rc<RefCell<SimState>>, Option<FontSystem>);

fn flush_inputs(state: &mut LuaState) -> crate::Result<FlushInputs> {
    let data = state
        .app_data::<WowLuaAppData>()
        .ok_or_else(|| crate::Error::Other("missing WowLuaAppData".to_string()))?;
    Ok((Rc::clone(&data.sim_state), data.font_system.clone()))
}

fn fire_update(state: &mut LuaState, id: u64, name: &str, args: Vec<Val>) -> crate::Result<()> {
    if name == "OnCursorChanged" {
        publish_editor_scroll_range(state, id)?;
    }
    super::env_events::fire_script_handler_state(state, id, name, args)
}

fn publish_editor_scroll_range(state: &mut LuaState, editor: u64) -> crate::Result<()> {
    let scroll = multiline_scroll_parent(&*super::methods::borrow_state(state)?, editor);
>>>>>>> 93e99daa8cfe8803d7dfdef9794b9b8b6307e151
    // The cursor callback clamps to its own viewport. Leave other requests
    // queued for the normal post-OnUpdate and animation range pass.
    if let Some(scroll) = scroll {
        super::frame::methods::widgets::tick_editor_scroll_range(state, scroll)?;
    }
    Ok(())
}

<<<<<<< ce63f9166c312ce47db5a1c9aeb37959fedffe5d
fn multiline_scroll_parent(sim: &SimState, id: u64) -> Option<u64> {
    let editor = sim.widgets.get(id)?;
    editor.editbox_multi_line.then_some(())?;
    sim.widgets.scroll_frame_around(id)
=======
fn flush_updates(
    sim: &Rc<RefCell<SimState>>,
    fonts: Option<&FontSystem>,
    ids: Vec<u64>,
    defer_user_input: bool,
    mut dispatch: impl FnMut(u64, &str, Vec<Val>) -> crate::Result<()>,
) -> crate::Result<()> {
    for id in ids {
        let Some(update) = refresh_editbox(sim, id, fonts, defer_user_input) else {
            continue;
        };
        // Preparation and commit have released every state/font borrow here.
        if let Some((x, y, width, height)) = update.cursor {
            dispatch(
                id,
                "OnCursorChanged",
                vec![
                    Val::Num(x.into()),
                    Val::Num(y.into()),
                    Val::Num(width.into()),
                    Val::Num(height.into()),
                ],
            )?;
        }
        if let Some(user_input) = update.text_changed {
            dispatch(id, "OnTextChanged", vec![Val::Bool(user_input)])?;
        }
    }
    Ok(())
}

fn editbox_ids(sim: &Rc<RefCell<SimState>>) -> Vec<u64> {
    let mut sim = sim.borrow_mut();
    sim.ensure_heartbeat_layout_rects();
    let mut ids = sim.widgets.iter_editbox_ids().collect::<Vec<_>>();
    ids.sort_unstable();
    ids
}

fn read_layout_refresh(sim: &Rc<RefCell<SimState>>, id: u64) -> LayoutRefresh {
    let sim = sim.borrow();
    let Some(frame) = sim.widgets.get(id) else {
        return LayoutRefresh::Unavailable;
    };
    let pristine = frame.editbox_presentation.is_none()
        && frame.text.as_deref().unwrap_or_default().is_empty()
        && frame.editbox_cursor_pos == 0;
    if pristine && !sim.widgets.is_ancestor_visible(id) {
        return LayoutRefresh::Unavailable;
    }
    let Some(rect) = frame.layout_rect else {
        return LayoutRefresh::Unavailable;
    };
    let size = (rect.width, rect.height);
    let unchanged = frame
        .editbox_presentation
        .as_ref()
        .and_then(|presentation| presentation.input.as_ref())
        .is_some_and(|input| input.matches_frame(frame, size, sim.px_per_unit()));
    if unchanged {
        LayoutRefresh::Unchanged
    } else {
        LayoutRefresh::Changed(EditBoxLayoutInput::from_frame(
            frame,
            size,
            sim.px_per_unit(),
        ))
    }
}

fn refresh_editbox(
    sim: &Rc<RefCell<SimState>>,
    id: u64,
    fonts: Option<&FontSystem>,
    defer_user_input: bool,
) -> Option<EditBoxUpdate> {
    match read_layout_refresh(sim, id) {
        LayoutRefresh::Unavailable | LayoutRefresh::Unchanged => {
            take_text_change(sim, id, defer_user_input)
        }
        LayoutRefresh::Changed(mut input) => {
            let scroll = multiline_scroll_parent(&sim.borrow(), id);
            let layout = prepare_layout(fonts, &input, scroll.is_some());
            update_scroll_content_height(sim, id, scroll, &mut input, layout.as_ref());
            commit_presentation(sim, id, input, layout, defer_user_input)
        }
    }
}

fn prepare_layout(
    fonts: Option<&FontSystem>,
    input: &EditBoxLayoutInput,
    grow_scroll_content: bool,
) -> Option<PreparedEditBoxLayout> {
    let scale = input.settings.scale;
    if !scale.is_finite() || scale <= 0.0 {
        return None;
    }
    prepare_editbox_layout(
        &mut fonts?.borrow_mut(),
        layout_request(input),
        grow_scroll_content,
    )
}

fn multiline_scroll_parent(sim: &SimState, id: u64) -> Option<u64> {
    let editor = sim.widgets.get(id)?;
    if !editor.editbox_multi_line {
        return None;
    }
    let mut child = id;
    let mut parent = editor.parent_id;
    while let Some(id) = parent {
        let frame = sim.widgets.get(id)?;
        if frame.scroll_child_id == Some(child) {
            return Some(id);
        }
        child = id;
        parent = frame.parent_id;
    }
    None
}

fn update_scroll_content_height(
    sim: &Rc<RefCell<SimState>>,
    id: u64,
    scroll: Option<u64>,
    input: &mut EditBoxLayoutInput,
    layout: Option<&PreparedEditBoxLayout>,
) {
    let height = layout
        .and_then(|layout| layout.scroll_text_height)
        .map(|height| {
            let (_, _, top, bottom) = input.settings.insets;
            let full = height + top + bottom;
            input.settings.height = input.settings.height.max(full);
            full / input.settings.scale
        });
    let mut sim = sim.borrow_mut();
    let Some(frame) = sim.widgets.get_mut(id) else {
        return;
    };
    let presentation = frame.editbox_presentation_mut();
    if presentation.scroll_content_height == height {
        return;
    }
    presentation.scroll_content_height = height;
    sim.invalidate_layout(id);
    if let Some(scroll) = scroll {
        sim.pending_scroll_range_updates.insert(scroll);
    }
}

fn layout_request(input: &EditBoxLayoutInput) -> EditBoxLayoutRequest<'_> {
    let settings = input.settings;
    let (_, _, width, height) = settings.content_bounds();
    EditBoxLayoutRequest {
        text: input.text.as_deref().unwrap_or_default(),
        font_path: input.font.as_deref(),
        font_size: settings.font_size,
        content_width: width,
        content_height: height,
        word_wrap: settings.word_wrap,
        line_spacing: settings.spacing,
        rule: settings.rule,
        justify_h: settings.justify_h,
        justify_v: settings.justify_v,
        cursor_scalar: input.cursor,
    }
}

fn frame_cursor_geometry(
    input: &EditBoxLayoutInput,
    (x, y, height): (f32, f32, f32),
) -> CursorGeometry {
    let settings = input.settings;
    let (left, top, _, _) = settings.content_bounds();
    (
        (left + x) / settings.scale,
        -(top + y) / settings.scale,
        1.5,
        height / settings.scale,
    )
}

fn commit_presentation(
    sim: &Rc<RefCell<SimState>>,
    id: u64,
    input: EditBoxLayoutInput,
    layout: Option<PreparedEditBoxLayout>,
    defer_user_input: bool,
) -> Option<EditBoxUpdate> {
    let cursor = layout
        .as_ref()
        .and_then(|layout| layout.cursor)
        .map(|cursor| frame_cursor_geometry(&input, cursor));
    let mut sim = sim.borrow_mut();
    let visible = sim.widgets.is_ancestor_visible(id);
    let frame = sim.widgets.get_mut(id)?;
    let presentation = frame.editbox_presentation_mut();
    presentation.input = Some(input);
    presentation.shaped_text = layout.map(|layout| layout.buffer);
    presentation.cursor_geometry = cursor;
    let text_changed = if visible {
        frame.take_editbox_text_change(defer_user_input)
    } else {
        None
    };
    sim.widgets.mark_visual_dirty(id);
    Some(EditBoxUpdate {
        cursor,
        text_changed,
    })
}

fn take_text_change(
    sim: &Rc<RefCell<SimState>>,
    id: u64,
    defer_user_input: bool,
) -> Option<EditBoxUpdate> {
    let text_changed = {
        let mut sim = sim.borrow_mut();
        take_visible_text_change(&mut sim, id, defer_user_input)
    };
    Some(EditBoxUpdate {
        cursor: None,
        text_changed,
    })
}

/// VERIFIED (R88h233): the native default scheduled pass requires effective visibility.
/// The simulator also uses this gate at host boundaries; other native routes are UNKNOWN.
fn take_visible_text_change(sim: &mut SimState, id: u64, defer_user_input: bool) -> Option<bool> {
    if !sim.widgets.is_ancestor_visible(id) {
        return None;
    }
    sim.widgets
        .get_mut(id)?
        .take_editbox_text_change(defer_user_input)
>>>>>>> 93e99daa8cfe8803d7dfdef9794b9b8b6307e151
}
