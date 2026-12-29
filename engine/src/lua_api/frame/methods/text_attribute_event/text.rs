//! Text-related RustFn methods: SetText, GetText, font, color, justification, wrapping.

mod formatting;
mod measure;
mod raw_size;
mod style;
mod update;
pub(crate) use raw_size::font_string_raw_size;
#[cfg(feature = "retail-12-0-5")]
pub(super) use style::get_smooth_scaling;
#[cfg(feature = "retail-12-1-0")]
pub(super) use style::set_desaturate_embedded_textures;
pub(super) use style::{get_scale_animation_mode, set_scale_animation_mode};
pub(crate) use style::set_smooth_scaling;
use update::{store_fontstring_text, update_text_frame};

pub(super) use formatting::{
    apply_default_text, get_font, get_font_height, get_font_object, scale_text_to_fit, set_font,
    set_font_height, set_font_object, set_font_objects_to_try, set_formatted_text, set_text_height,
    set_text_to_fit, try_apply_default_text,
};
pub(super) use measure::*;
pub(super) use style::{
    can_non_space_wrap, can_word_wrap, get_hyperlinks_enabled, get_indented_word_wrap,
    get_justify_h, get_justify_v, get_shadow_color, get_shadow_offset, get_text_color,
    get_text_scale, get_word_wrap, set_fixed_color, set_hyperlinks_enabled, set_indented_word_wrap,
    set_justify_h, set_justify_v, set_non_space_wrap, set_shadow_color, set_shadow_offset,
    set_text_color, set_text_scale, set_word_wrap,
};
pub(crate) use style::{get_max_lines, set_max_lines};

use super::helpers::val_to_f32;
use crate::lua_api::callstack::is_called_by_host;
use crate::lua_api::methods::{
    borrow_state, borrow_state_mut, create_string, create_table, frame_id_from_stack, frame_ref,
    get_or_create_frame_fields, table_set,
};
use crate::lua_api::script_helpers::{
    ScriptSource, for_each_dispatch_script, get_scripts_for_dispatch, run_script_entry_from,
    run_script_state,
};
use crate::lua_api::state::SimState;
use crate::lua_bridge::stack_val;
use crate::render::glyph::Letters;
use crate::render::widget_text::{TextRoom, WidgetTextLayout};
use crate::widget::{BUTTON_TEXT, WidgetType, frame_is_button};
use rilua::vm::state::LuaState;
use rilua::{LuaResult, Val};

use crate::lua_api::frame::methods::button_anchor_hierarchy::{
    button_text_region, ensure_button_text_region,
};
use crate::lua_api::frame::methods::widgets::simple_html::{fit_contents, rewrap};

#[derive(Copy, Clone)]
struct TooltipLineValues {
    r: Val,
    g: Val,
    b: Val,
    a: Val,
    wrap: Val,
}

struct AutoTextHeightState {
    fits_page: bool,
    is_fontstring: bool,
    has_text: bool,
    blank_fontstring: bool,
    height_is_text_auto: bool,
    height: f32,
}

/// A FontString without a font takes no text: `<unnamed>:SetFormattedText(): Font not set` in
/// an error report of 2021. INFERRED: the form of today's texts. The stand-ins that Mecha makes
/// for frames of Blizzard have no fonts.
fn ensure_font(state: &LuaState, id: u64, method: &str) -> LuaResult<()> {
    let sim = borrow_state(state)?;
    let without_font = |frame: &crate::widget::Frame| {
        frame.widget_type == WidgetType::FontString && frame.font.is_none()
    };
    if !sim.widgets.get(id).is_some_and(without_font) || is_called_by_host(state) {
        return Ok(());
    }
    let label = crate::lua_api::frame::methods::core_state::identity::object_label(&sim, id);
    Err(crate::lua_api::taint::method_error(
        state,
        &label,
        method,
        "Font not set",
    ))
}

pub(super) fn set_text(state: &mut LuaState) -> LuaResult<u32> {
    let id = frame_id_from_stack(state, 1)?;
    ensure_font(state, id, "SetText")?;
    let (value, secret) =
        crate::lua_api::frame::methods::secret_origin::unwrap_input(state, stack_val(state, 2))?;
    if cfg!(feature = "client-wowforever") && matches!(value, Val::Userdata(_)) {
        return Err(rilua::runtime_error("expected text, not userdata"));
    }
    let text = read_text_arg(state, value);
    crate::lua_api::frame::methods::widgets::ensure_lua_text_allowed(state, id, "SetText")?;
    // INFERRED: PTR shares Retail's recorded Text-aspect model.
    if secret && crate::lua_api::frame::methods::misc::secret::uses_recorded_secret_state() {
        mark_secret_text_aspect(state, id)?;
    }
    if borrow_state(state)?
        .widgets
        .get(id)
        .is_some_and(crate::widget::Frame::uses_item45_fontstring_measurement)
    {
        if store_fontstring_text(state, id, &text, secret)? {
            refresh_text_measurements(state, id);
        }
        return Ok(0);
    }
    commit_frame_text(state, id, text, secret, ScriptSource::CallerOrStored)
}

/// The frame got a text, secret or not.
pub(crate) fn mark_secret_text(state: &LuaState, id: u64, secret: bool) -> LuaResult<()> {
    if secret && crate::lua_api::frame::methods::misc::secret::uses_recorded_secret_state() {
        mark_secret_text_aspect(state, id)?;
    }
    if let Some(frame) = borrow_state_mut(state)?.widgets.get_mut(id) {
        frame.secret_text = secret;
    }
    Ok(())
}

fn mark_secret_text_aspect(state: &LuaState, id: u64) -> LuaResult<()> {
    let mut sim = borrow_state_mut(state)?;
    let frame = sim
        .widgets
        .get_mut(id)
        .ok_or_else(|| rilua::runtime_error("invalid frame"))?;
    if frame.prevent_secret_values {
        return Err(rilua::runtime_error("object prevents secret values"));
    }
    frame.explicit_secret_aspects |=
        crate::lua_api::frame::methods::misc::secret::TEXT_SECRET_ASPECT;
    Ok(())
}

/// Text that the client writes into a FontString itself, such as the numbers of a cooldown.
pub(crate) fn write_native_text(
    state: &mut LuaState,
    id: u64,
    text: Option<String>,
    secret: bool,
) -> LuaResult<()> {
    if secret && crate::lua_api::frame::methods::misc::secret::uses_recorded_secret_state() {
        mark_secret_text_aspect(state, id)?;
    }
    if store_fontstring_text(state, id, &text, secret)? {
        refresh_text_measurements(state, id);
    }
    Ok(())
}

/// What the FontString of an edit box shows. `height` is that of its lines, if they decide
/// about the height of the FontString.
pub(crate) fn write_editbox_text(
    state: &mut LuaState,
    id: u64,
    text: String,
    secret: bool,
    height: Option<f32>,
) -> LuaResult<()> {
    if secret && crate::lua_api::frame::methods::misc::secret::uses_recorded_secret_state() {
        mark_secret_text_aspect(state, id)?;
    }
    let height = height.filter(|_| !text.is_empty());
    store_fontstring_text(state, id, &Some(text), secret)?;
    store_named_colors(state, id);
    if let Some(height) = height {
        apply_auto_text_height(state, id, height, true);
    }
    Ok(())
}

pub(crate) fn set_frame_text_value(
    state: &mut LuaState,
    id: u64,
    text: Option<String>,
    secret: bool,
) -> LuaResult<u32> {
    commit_frame_text(state, id, text, secret, ScriptSource::Stored)
}

fn commit_frame_text(
    state: &mut LuaState,
    id: u64,
    text: Option<String>,
    secret: bool,
    source: ScriptSource,
) -> LuaResult<u32> {
    if borrow_state(state)?
        .widgets
        .get(id)
        .is_some_and(frame_is_button)
    {
        return write_button_text(state, id, text, secret);
    }
    let text = truncate_editbox_text(state, id, text)?;
    let tooltip = read_tooltip_line_values(state);
    let stripped_text = text.as_deref().map(crate::render::strip_wow_markup);
    let (is_tooltip, editbox_text_changed) = update_text_frame(state, id, &text, &stripped_text)?;
    if let Some(frame) = borrow_state_mut(state)?.widgets.get_mut(id) {
        frame.secret_text = secret;
    }
    refresh_text_measurements(state, id);
    if is_tooltip {
        sync_tooltip_text(state, id, text, tooltip)?;
        if secret {
            crate::lua_api::frame::methods::widgets::tooltip::set_line_secret_origin(
                state, id, false, 1, secret,
            )?;
        }
    }
    if editbox_text_changed {
        fire_editbox_text_script(state, id, "OnTextSet", &[], source)?;
    }
    Ok(0)
}

/// The client makes the FontString of a button for the first text that is not empty (3.3.5: whoa,
/// `CSimpleButton::SetText`).
fn write_button_text(
    state: &mut LuaState,
    id: u64,
    text: Option<String>,
    secret: bool,
) -> LuaResult<u32> {
    let is_empty = text.as_deref().unwrap_or_default().is_empty();
    let region = match button_text_region(state, id)? {
        None if is_empty => return Ok(0),
        None => ensure_button_text_region(state, id)?,
        Some(region) => region,
    };
    if let Some(button) = borrow_state_mut(state)?.widgets.get_mut(id) {
        button.secret_text = secret;
    }
    write_native_text(state, region, text, secret)?;
    Ok(0)
}

fn truncate_editbox_text(
    state: &LuaState,
    id: u64,
    text: Option<String>,
) -> LuaResult<Option<String>> {
    let sim = borrow_state(state)?;
    let frame = sim.widgets.get(id);
    let edit_box = frame.filter(|frame| frame.widget_type == WidgetType::EditBox);
    Ok(match (edit_box, text) {
        (Some(edit_box), Some(mut text)) => {
            text.truncate(edit_box.allowed_editbox_text(&text).len());
            Some(text)
        }
        (_, text) => text,
    })
}

pub(crate) fn fire_editbox_text_script(
    state: &mut LuaState,
    id: u64,
    handler_name: &str,
    args: &[Val],
    source: ScriptSource,
) -> LuaResult<()> {
    let handlers = get_scripts_for_dispatch(state, id, handler_name);
    if handlers.is_empty() {
        return Ok(());
    }
    let mut call_args = Vec::with_capacity(args.len() + 1);
    call_args.push(frame_ref(state, id)?);
    call_args.extend_from_slice(args);
    for_each_dispatch_script(state, &handlers, &call_args, |state, handler| {
        run_script_entry_from(state, source, handler, &call_args, run_script_state);
        Ok(())
    })
}

fn read_tooltip_line_values(state: &LuaState) -> TooltipLineValues {
    TooltipLineValues {
        r: stack_val(state, 3),
        g: stack_val(state, 4),
        b: stack_val(state, 5),
        a: stack_val(state, 6),
        wrap: stack_val(state, 7),
    }
}

fn update_auto_text_height(state: &mut LuaState, id: u64, mark_rect_dirty: bool) {
    let Some(current) = read_auto_text_height_state(state, id) else {
        return;
    };
    if current.fits_page {
        rewrap(state, id);
        return;
    }
    if current.blank_fontstring && current.height_is_text_auto {
        // No text leaves no text height; `minimum_extent` gives the region's.
        apply_auto_text_height(state, id, 0.0, mark_rect_dirty);
        return;
    }
    if !should_update_auto_text_height(&current) {
        return;
    }
    let Ok(height) = measure::automatic_height(state, id) else {
        return;
    };
    apply_auto_text_height(state, id, height, mark_rect_dirty);
}

pub(crate) fn apply_auto_text_height(
    state: &mut LuaState,
    id: u64,
    height: f32,
    mark_rect_dirty: bool,
) {
    if let Some(page) = store_auto_text_height(state, id, height, mark_rect_dirty) {
        fit_contents(state, page);
    }
}

/// Returns the SimpleHTML frame whose page has this text, if the height is a new one.
fn store_auto_text_height(
    state: &LuaState,
    id: u64,
    height: f32,
    mark_rect_dirty: bool,
) -> Option<u64> {
    let mut sim = borrow_state_mut(state).ok()?;
    let frame = sim.widgets.get(id)?;
    let tolerance = if frame.uses_item45_fontstring_measurement() {
        0.0
    } else {
        f32::EPSILON
    };
    if (frame.height - height).abs() <= tolerance && frame.height_is_text_auto {
        return None;
    }
    let frame = sim.widgets.get_mut_visual(id)?;
    frame.height = height;
    frame.height_is_text_auto = true;
    let parent = frame.parent_id;
    if mark_rect_dirty {
        sim.widgets.mark_rect_dirty(id);
    }
    let page = parent.and_then(|id| sim.widgets.get(id));
    page.filter(|page| page.fits_simple_html_contents())
        .map(|page| page.id)
}

fn read_auto_text_height_state(state: &LuaState, id: u64) -> Option<AutoTextHeightState> {
    let sim = borrow_state(state).ok()?;
    sim.widgets.get(id).map(|frame| AutoTextHeightState {
        fits_page: frame.fits_simple_html_contents(),
        is_fontstring: frame.widget_type == WidgetType::FontString,
        has_text: frame.text.as_ref().is_some_and(|text| !text.is_empty()),
        blank_fontstring: frame.widget_type == WidgetType::FontString && frame.has_no_text(),
        height_is_text_auto: frame.height_is_text_auto,
        height: frame.height,
    })
}

fn should_update_auto_text_height(current: &AutoTextHeightState) -> bool {
    current.is_fontstring
        && current.has_text
        && (current.height.abs() <= f32::EPSILON || current.height_is_text_auto)
}

pub(crate) fn refresh_auto_text_height_after_width_change(state: &mut LuaState, id: u64) {
    refresh_after_measurement_input_change(state, id, MeasurementInputChange::WrapWidth);
    refresh_dependent_wrap_heights(state, id, WrapDependencies::Anchors);
}

/// Fonts round to whole pixels, so every text on the screen can change its size.
pub(crate) fn remeasure_all_text(state: &mut LuaState) {
    let Ok(sim) = borrow_state(state) else {
        return;
    };
    let ids = sim.widgets.iter_ids().collect();
    let text = auto_sized_text(&sim, ids, false);
    drop(sim);
    for id in text {
        refresh_text_measurements(state, id);
    }
}

fn auto_sized_text(sim: &SimState, mut pending: Vec<u64>, descend: bool) -> Vec<u64> {
    let mut text = Vec::new();
    while let Some(id) = pending.pop() {
        let Some(frame) = sim.widgets.get(id) else {
            continue;
        };
        let sized_by_text = frame.width_is_text_auto || frame.height_is_text_auto;
        if frame.widget_type == WidgetType::FontString
            && sized_by_text
            && frame.text.as_deref().is_some_and(|text| !text.is_empty())
        {
            text.push(id);
        }
        if descend {
            pending.extend(frame.children.iter().copied());
        }
    }
    text
}

pub(crate) fn refresh_text_wrap_after_scale_change(state: &mut LuaState, id: u64) {
    let text = borrow_state(state)
        .map(|sim| auto_sized_text(&sim, vec![id], true))
        .unwrap_or_default();
    for text in text {
        refresh_text_measurements(state, text);
    }
    refresh_after_measurement_input_change(state, id, MeasurementInputChange::WrapWidth);
    refresh_dependent_wrap_heights(state, id, WrapDependencies::AnchorsAndChildren);
}

#[derive(Clone, Copy)]
enum WrapDependencies {
    Anchors,
    AnchorsAndChildren,
}

fn refresh_dependent_wrap_heights(state: &mut LuaState, id: u64, edges: WrapDependencies) {
    for dependent in constrained_text_dependents(state, id, edges) {
        refresh_after_measurement_input_change(state, dependent, MeasurementInputChange::WrapWidth);
    }
}

/// Whether an auto text height can change without a change of the frame's own
/// text or size: an anchored span sets the wrap width, and an indent in screen
/// pixels changes with the scale at any width.
fn auto_height_follows_layout(frame: &crate::widget::Frame) -> bool {
    let auto_height = frame.height_is_text_auto || frame.fits_simple_html_contents();
    auto_height && (frame.has_pinned_horizontal_span() || frame.indented_word_wrap)
}

/// Remeasure the auto text heights after a change of the UI scale or the screen
/// size. Both change anchored wrap widths and the indent in local units.
pub(crate) fn refresh_wrap_heights_after_display_change(state: &mut LuaState) {
    for id in display_dependent_text(state) {
        refresh_after_measurement_input_change(state, id, MeasurementInputChange::WrapWidth);
    }
}

fn display_dependent_text(state: &LuaState) -> Vec<u64> {
    let Ok(sim) = borrow_state(state) else {
        return Vec::new();
    };
    sim.widgets
        .iter_ids()
        .filter(|&id| sim.widgets.get(id).is_some_and(auto_height_follows_layout))
        .collect()
}

// A label can wrap against an anchor target's width in its own effective scale.
fn constrained_text_dependents(state: &LuaState, id: u64, edges: WrapDependencies) -> Vec<u64> {
    let Ok(sim) = borrow_state(state) else {
        return Vec::new();
    };
    let mut pending = Vec::new();
    append_wrap_dependencies(&sim, id, edges, &mut pending);
    if pending.is_empty() {
        return Vec::new();
    }
    let mut visited = rustc_hash::FxHashSet::from_iter([id]);
    let mut text = Vec::new();
    while let Some(next) = pending.pop() {
        if !visited.insert(next) {
            continue;
        }
        if sim
            .widgets
            .get(next)
            .is_some_and(auto_height_follows_layout)
        {
            text.push(next);
        }
        append_wrap_dependencies(&sim, next, edges, &mut pending);
    }
    text
}

fn append_wrap_dependencies(
    sim: &SimState,
    id: u64,
    edges: WrapDependencies,
    pending: &mut Vec<u64>,
) {
    if let Some(dependents) = sim.widgets.get_anchor_dependents(id) {
        pending.extend(dependents.iter().copied());
    }
    if matches!(edges, WrapDependencies::AnchorsAndChildren)
        && let Some(frame) = sim.widgets.get(id)
    {
        pending.extend(frame.children.iter().copied());
    }
}

pub(crate) fn update_auto_text_width(state: &mut LuaState, id: u64) {
    let should_update = {
        let Ok(sim) = borrow_state(state) else {
            return;
        };
        sim.widgets.get(id).is_some_and(|frame| {
            frame.widget_type == WidgetType::FontString
                && (frame.width == 0.0 || frame.width_is_text_auto)
        })
    };
    if !should_update {
        return;
    }

    let width = measure_text_width(state, id) as f32;
    if store_auto_text_width(state, id, width) {
        crate::lua_api::frame::methods::core_state::size::mark_nearest_layout_parent_dirty(
            state, id,
        );
    }
}

fn store_auto_text_width(state: &LuaState, id: u64, width: f32) -> bool {
    let Ok(mut sim) = borrow_state_mut(state) else {
        return false;
    };
    let Some(frame) = sim.widgets.get_mut(id) else {
        return false;
    };
    let tolerance = if frame.uses_item45_fontstring_measurement() {
        0.0
    } else {
        0.5
    };
    let width_changed = (frame.width - width).abs() > tolerance;
    if frame.width_is_text_auto && !width_changed {
        return false;
    }
    frame.width = width;
    frame.width_is_text_auto = true;
    sim.widgets.mark_rect_dirty(id);
    true
}

pub(crate) enum MeasurementInputChange {
    IntrinsicExtent,
    WrapWidth,
    HeightPreservingRect,
    FontResource,
    /// `SetTextScale`.
    TextScale,
    /// `SetSmoothScaling`.
    SmoothScaling,
}

impl MeasurementInputChange {
    fn is_font_extent(&self) -> bool {
        matches!(self, Self::FontResource | Self::TextScale)
    }

    fn changes_width(&self) -> bool {
        !matches!(self, Self::WrapWidth | Self::HeightPreservingRect)
    }
}

pub(crate) fn refresh_after_measurement_input_change(
    state: &mut LuaState,
    id: u64,
    change: MeasurementInputChange,
) {
    if change.is_font_extent() && !invalidate_font_extent(state, id) {
        return;
    }
    if change.changes_width() {
        update_auto_text_width(state, id);
    }
    let mark_rect_dirty = !matches!(change, MeasurementInputChange::HeightPreservingRect);
    update_auto_text_height(state, id, mark_rect_dirty);
}

fn invalidate_font_extent(state: &LuaState, id: u64) -> bool {
    let Ok(mut sim) = borrow_state_mut(state) else {
        return false;
    };
    sim.widgets.mark_visual_dirty(id);
    let Some(frame) = sim
        .widgets
        .get(id)
        .filter(|frame| frame.widget_type == WidgetType::FontString)
    else {
        return false;
    };
    let has_text = frame.text.as_deref().is_some_and(|text| !text.is_empty());
    sim.widgets.queue_geometry_change(id);
    has_text
}

pub(crate) fn refresh_text_measurements(state: &mut LuaState, id: u64) {
    store_named_colors(state, id);
    refresh_after_measurement_input_change(state, id, MeasurementInputChange::IntrinsicExtent);
}

/// The renderer has no Lua globals to look a `|cnNAME:` color up in.
fn store_named_colors(state: &mut LuaState, id: u64) {
    let text = {
        let Ok(sim) = borrow_state(state) else {
            return;
        };
        let text = sim.widgets.get(id).and_then(|frame| frame.text.as_deref());
        match text.filter(|text| text.contains("|cn")) {
            Some(text) => text.to_string(),
            None => return,
        }
    };
    let written = crate::lua_api::global_colors::write_out_named_colors(state, &text);
    if let Ok(mut sim) = borrow_state_mut(state)
        && let Some(frame) = sim.widgets.get_mut(id)
    {
        frame.text_with_named_colors = written.map(|written| Box::new((text, written)));
    }
}

fn mirror_tooltip_text_fields(
    state: &mut LuaState,
    id: u64,
    text: Option<String>,
    tooltip: TooltipLineValues,
) {
    let fields = get_or_create_frame_fields(state, id);
    let text_val = text.map_or(Val::Nil, |value| create_string(state, &value));
    table_set(state, fields, "text", text_val);
    table_set(state, fields, "r", tooltip.r);
    table_set(state, fields, "g", tooltip.g);
    table_set(state, fields, "b", tooltip.b);
    table_set(state, fields, "a", tooltip.a);
    table_set(state, fields, "wrap", tooltip.wrap);

    let args = create_table(state);
    if let Val::Table(args_ref) = args {
        if let Some(table) = state.gc.tables.get_mut(args_ref) {
            let _ = table.raw_set(Val::Num(1.0), text_val, &state.gc.string_arena);
            let _ = table.raw_set(Val::Num(2.0), tooltip.r, &state.gc.string_arena);
            let _ = table.raw_set(Val::Num(3.0), tooltip.g, &state.gc.string_arena);
            let _ = table.raw_set(Val::Num(4.0), tooltip.b, &state.gc.string_arena);
            let _ = table.raw_set(Val::Num(5.0), tooltip.a, &state.gc.string_arena);
            let _ = table.raw_set(Val::Num(6.0), tooltip.wrap, &state.gc.string_arena);
        }
        state.gc.barrier_back(args_ref);
    }
    table_set(state, fields, "args", args);
}

fn replace_tooltip_lines(
    state: &mut LuaState,
    id: u64,
    text: Option<String>,
    tooltip: TooltipLineValues,
) -> LuaResult<bool> {
    let mut sim = borrow_state_mut(state)?;
    crate::lua_api::frame::methods::widgets::release_tooltip_attachments(&mut sim, id);
    let td = sim.tooltips.entry(id).or_default();
    td.lines.clear();
    td.anchored_left_lines = 0;
    td.spell_id = None;
    td.item_link = None;
    let Some(text) = text else { return Ok(false) };
    let show = !text.is_empty() && td.owner_id.is_some();
    // WM84 section 3: SetText passes explicit row inset zero.
    let inset = td.extra_inset;
    td.lines.push(tooltip_text_line(text, tooltip, inset));
    Ok(show)
}

fn tooltip_text_line(
    text: String,
    tooltip: TooltipLineValues,
    inset: f32,
) -> crate::lua_api::tooltip::TooltipLine {
    crate::lua_api::tooltip::TooltipLine {
        left_text: text,
        left_color: (
            val_to_f32(tooltip.r, 1.0),
            val_to_f32(tooltip.g, 1.0),
            val_to_f32(tooltip.b, 1.0),
        ),
        left_segments: Vec::new(),
        right_text: None,
        right_color: (1.0, 1.0, 1.0),
        right_segments: Vec::new(),
        wrap: matches!(tooltip.wrap, Val::Bool(true)),
        texture: None,
        inset,
    }
}

fn sync_tooltip_text(
    state: &mut LuaState,
    id: u64,
    text: Option<String>,
    tooltip: TooltipLineValues,
) -> LuaResult<()> {
    mirror_tooltip_text_fields(state, id, text.clone(), tooltip);
    let show = replace_tooltip_lines(state, id, text, tooltip)?;
    crate::lua_api::frame::methods::widgets::tooltip::sync_tooltip_title(state, id)?;
    if show {
        show_tooltip_from_set_text(state, id)?;
    }
    Ok(())
}

fn show_tooltip_from_set_text(state: &mut LuaState, id: u64) -> LuaResult<()> {
    // VERIFIED (R88h200, Retail 70688 and Forever 70707): SetText adds the row,
    // then Show synchronously lays out the owned tooltip.
    crate::lua_api::frame::methods::core_state::visibility::show_or_hide(state, id, true)
}

fn read_text_arg(state: &LuaState, value: Val) -> Option<String> {
    match value {
        Val::Str(s) => state
            .gc
            .string_arena
            .get(s)
            .map(|ls| String::from_utf8_lossy(ls.data()).to_string()),
        Val::Num(n) => Some(n.to_string()),
        _ => None,
    }
}

pub(super) fn get_text(state: &mut LuaState) -> LuaResult<u32> {
    let id = frame_id_from_stack(state, 1)?;
    if cfg!(feature = "retail-12-2-0") && is_closed_tooltip(state, id)? {
        let sim = borrow_state(state)?;
        let text = sim.widgets.get(id).and_then(|frame| frame.text.clone());
        drop(sim);
        let text = rilua::table_security::wrap_host_secret_string(state, &text.unwrap_or_default());
        state.push(text);
        return Ok(1);
    }
    crate::lua_api::frame::methods::secret_origin::require_text_readable(state, id)?;
    let sim = borrow_state(state)?;
    let frame = sim.widgets.get(id);
    if let Some(child) = frame.and_then(|frame| frame.native_regions.get(BUTTON_TEXT)) {
        crate::lua_api::frame::methods::secret_origin::require_text_readable(state, child)?;
    }
    let is_editbox = frame
        .map(|f| f.widget_type == WidgetType::EditBox)
        .unwrap_or(false);
    let text = frame.and_then(|f| frame_text_value(&sim, f, false));
    drop(sim);
    push_text_result(state, text, is_editbox)
}

/// The documentation does not list `GameTooltip:GetText`, so the API boundary does not make
/// its result secret.
fn is_closed_tooltip(state: &LuaState, id: u64) -> LuaResult<bool> {
    let tooltip = borrow_state(state)?
        .widgets
        .get(id)
        .is_some_and(|frame| frame.widget_type == WidgetType::GameTooltip);
    Ok(tooltip
        && !rilua::table_security::can_access_secrets(state)
        && crate::lua_api::frame::methods::widgets::tooltip::has_secret_text(state, id)?)
}

fn push_text_result(
    state: &mut LuaState,
    text: Option<String>,
    is_editbox: bool,
) -> LuaResult<u32> {
    match text {
        Some(t) => {
            let s = create_string(state, &t);
            state.push(s);
        }
        None if is_editbox => {
            let s = create_string(state, "");
            state.push(s);
        }
        None => state.push(Val::Nil),
    }
    Ok(1)
}

pub(crate) fn clear_text(state: &mut LuaState) -> LuaResult<u32> {
    let id = frame_id_from_stack(state, 1)?;
    let mut sim = borrow_state_mut(state)?;
    let frame = sim.widgets.get(id);
    let text = frame.and_then(|frame| frame.native_regions.get(BUTTON_TEXT));
    let target = text.unwrap_or(id);
    clear_frame_text(&mut sim, target);
    drop(sim);
    // `ClearText` is `SetText("")` for the automatic size.
    refresh_text_measurements(state, target);
    Ok(0)
}

fn clear_frame_text(sim: &mut SimState, id: u64) {
    if let Some(frame) = sim.widgets.get_mut_visual(id) {
        frame.secret_text_size = frame.has_secret_text_size();
        frame.secret_text = false;
        // `Blizzard_RaidWarning` relies on `ClearText` to remove the Text aspect.
        #[cfg(feature = "retail-12-2-0")]
        {
            frame.explicit_secret_aspects &=
                !crate::lua_api::frame::methods::misc::secret::TEXT_SECRET_ASPECT;
        }
        frame.text = Some(String::new());
        frame.text_stripped = Some(String::new());
        frame.text_segments.clear();
    }
}

/// The text of a button is that of its FontString.
pub(super) fn frame_text_value(
    sim: &SimState,
    frame: &crate::widget::Frame,
    stripped: bool,
) -> Option<String> {
    let frame = if frame_is_button(frame) {
        sim.widgets.button_text(frame)?
    } else {
        frame
    };
    let stripped = frame.text_stripped.as_ref().filter(|_| stripped);
    stripped.or(frame.text.as_ref()).cloned()
}

/// The height of all of the text laid out in `wrap_width`, in FontString units.
fn measure_text_height(state: &LuaState, id: u64, wrap_width: Option<f32>) -> f64 {
    let Ok(sim) = borrow_state(state) else {
        return 0.0;
    };
    let Some(frame) = sim.widgets.get(id) else {
        return 0.0;
    };
    let Some(text) = frame.text.as_deref() else {
        return 0.0;
    };
    let room = TextRoom {
        width: wrap_width,
        ..TextRoom::default()
    };
    let layout = WidgetTextLayout::in_room(frame, std::borrow::Cow::Borrowed(text), room);
    let fonts = state
        .app_data::<crate::lua_api::env::WowLuaAppData>()
        .and_then(|app| app.font_system.as_ref());
    let shown = match fonts {
        Some(fonts) => Letters::Fonts(&mut fonts.borrow_mut()).shown_text(frame, &layout),
        None => Letters::Estimated.shown_text(frame, &layout),
    };
    f64::from(shown.height / frame.text_layout_scale())
}

pub(super) fn get_text_width(state: &mut LuaState) -> LuaResult<u32> {
    get_string_width(state)
}

pub(super) fn get_text_height(state: &mut LuaState) -> LuaResult<u32> {
    get_string_height(state)
}

#[cfg(test)]
mod tests;
