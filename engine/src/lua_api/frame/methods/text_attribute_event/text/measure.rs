//! The size of a FontString's text, as its methods tell it and as the FontString takes it over
//! where it has no size of its own.

use std::borrow::Cow;

use rilua::vm::state::LuaState;
use rilua::{LuaResult, Val};

use crate::lua_api::env::WowLuaAppData;
use crate::lua_api::methods::{borrow_state, frame_id_from_stack};
use crate::lua_api::state::SimState;
use crate::lua_bridge::stack_val;
use crate::render::font::line_height_for_font_size;
use crate::render::glyph::{Letters, ShownText};
use crate::render::widget_text::{TextRoom, WidgetTextLayout};
use crate::widget::Frame;

/// The room in a FontString of a size that `SetSize` or the XML gave. Without a width the client
/// does not look at the other limits (3.3.5: whoa, `CSimpleFontString::GetDisplayText`).
fn own_room(_: &SimState, frame: &Frame) -> TextRoom {
    let own = |size: f32, automatic: bool| (size > 0.0 && !automatic).then_some(size);
    match own(frame.width, frame.width_is_text_auto) {
        None => TextRoom::default(),
        width => TextRoom {
            width,
            height: own(frame.height, frame.height_is_text_auto),
            max_lines: frame.max_lines,
        },
    }
}

/// Two points on opposite sides wrap the text like a width. They don't shorten it: the spell book
/// limits `GetStringHeight()` of its names itself (Blizzard_SpellBookItem.lua, `TrimTextSpace`).
fn wrapping_room(sim: &SimState, frame: &Frame) -> TextRoom {
    let room = own_room(sim, frame);
    if room.width.is_some() || !frame.word_wrap || !frame.has_pinned_horizontal_span() {
        return room;
    }
    TextRoom {
        width: room_in_rectangle(sim, frame).width,
        ..TextRoom::default()
    }
}

fn room_in_rectangle(sim: &SimState, frame: &Frame) -> TextRoom {
    let (width, height) = (sim.screen_width, sim.screen_height);
    let rect = crate::layout::compute_frame_rect(&sim.widgets, frame.id, width, height);
    let scale = frame.effective_scale.max(1e-6);
    let positive = |size: f32| (size > 0.0).then_some(size / scale);
    TextRoom {
        width: positive(rect.width),
        height: positive(rect.height),
        max_lines: frame.max_lines,
    }
}

fn unlimited(_: &SimState, _: &Frame) -> TextRoom {
    TextRoom::default()
}

/// Ask for the text of a FontString, or of a button's, in a room.
fn measure<T: Default>(
    state: &LuaState,
    id: u64,
    text: Option<&str>,
    room: impl FnOnce(&SimState, &Frame) -> TextRoom,
    ask: impl FnOnce(Letters<'_>, &Frame, WidgetTextLayout<'_>) -> T,
) -> LuaResult<T> {
    let sim = borrow_state(state)?;
    let label = |frame| sim.widgets.button_text(frame).unwrap_or(frame);
    let Some(frame) = sim.widgets.get(id).map(label) else {
        return Ok(T::default());
    };
    let Some(text) = text.or(frame.text.as_deref()) else {
        return Ok(T::default());
    };
    let text = WidgetTextLayout::in_room(frame, Cow::Borrowed(text), room(&sim, frame));
    let fonts = state
        .app_data::<WowLuaAppData>()
        .and_then(|app| app.font_system.as_ref());
    Ok(match fonts {
        Some(fonts) => ask(Letters::Fonts(&mut fonts.borrow_mut()), frame, text),
        None => ask(Letters::Estimated, frame, text),
    })
}

fn shown_text(
    state: &LuaState,
    id: u64,
    room: impl FnOnce(&SimState, &Frame) -> TextRoom,
) -> LuaResult<ShownText> {
    measure(state, id, None, room, |letters, frame, text| {
        let shown = letters.shown_text(frame, &text);
        let scale = frame.text_layout_scale();
        ShownText {
            width: shown.width / scale,
            height: shown.height / scale,
            ..shown
        }
    })
}

/// The width that a FontString without a width takes over: that of its whole text.
pub(crate) fn measure_text_width(state: &LuaState, id: u64) -> f64 {
    shown_text(state, id, unlimited).map_or(0.0, |shown| f64::from(shown.width))
}

/// The height that a FontString without a height takes over.
pub(super) fn automatic_height(state: &LuaState, id: u64) -> LuaResult<f32> {
    let room = |sim: &SimState, frame: &Frame| TextRoom {
        height: None,
        ..wrapping_room(sim, frame)
    };
    Ok(shown_text(state, id, room)?.height)
}

fn push(state: &mut LuaState, value: f32) -> LuaResult<u32> {
    state.push(Val::Num(f64::from(value)));
    Ok(1)
}

/// The text after it was shortened to the size of the FontString, but without word wrap
/// (warcraft.wiki.gg, `GetStringWidth`; 3.3.5: whoa, `CSimpleFontString::GetStringWidth`).
pub(crate) fn get_string_width(state: &mut LuaState) -> LuaResult<u32> {
    let id = frame_id_from_stack(state, 1)?;
    let width = measure(state, id, None, own_room, |letters, frame, text| {
        letters.width_without_wrap(frame, &text) / frame.text_layout_scale()
    })?;
    push(state, width)
}

/// Neither shortened nor wrapped.
pub(crate) fn get_unbounded_string_width(state: &mut LuaState) -> LuaResult<u32> {
    let id = frame_id_from_stack(state, 1)?;
    let width = measure_text_width(state, id);
    state.push(Val::Num(width));
    Ok(1)
}

/// Both shortened and wrapped: the widest line.
pub(crate) fn get_wrapped_width(state: &mut LuaState) -> LuaResult<u32> {
    let id = frame_id_from_stack(state, 1)?;
    let width = shown_text(state, id, wrapping_room)?.width;
    push(state, width)
}

/// Of the lines that are shown (warcraft.wiki.gg, `GetStringHeight`).
pub(crate) fn get_string_height(state: &mut LuaState) -> LuaResult<u32> {
    let id = frame_id_from_stack(state, 1)?;
    let height = shown_text(state, id, wrapping_room)?.height;
    push(state, height)
}

/// Another text in the font of the FontString.
/// INFERRED: Lua 5.1 string arguments accept numbers in their string form.
/// Retail/PTR/Forever SimpleFontStringAPIDocumentation.lua:412.
#[cfg(any(feature = "retail-12-0-5", feature = "client-wowforever"))]
pub(crate) fn get_unbounded_string_width_for_text(state: &mut LuaState) -> LuaResult<u32> {
    let id = frame_id_from_stack(state, 1)?;
    let value = stack_val(state, 2);
    let text = match value {
        Val::Num(_) => format!("{value}"),
        _ => <String as crate::lua_bridge::FromStack>::from_stack(state, 2)?,
    };
    let width = measure(state, id, Some(&text), unlimited, |letters, frame, text| {
        letters.shown_text(frame, &text).width / frame.text_layout_scale()
    })?;
    push(state, width)
}

/// All lines, also those without room: Blizzard's `WhoFrameEditBoxMixin` compares them with
/// `GetMaxLines()`.
pub(crate) fn get_num_lines(state: &mut LuaState) -> LuaResult<u32> {
    let id = frame_id_from_stack(state, 1)?;
    let room = |sim: &SimState, frame: &Frame| TextRoom {
        width: wrapping_room(sim, frame).width,
        ..TextRoom::default()
    };
    let lines = shown_text(state, id, room)?.lines;
    state.push(Val::Num(lines as f64));
    Ok(1)
}

/// MEASURED (12.2.0.71601, `text.field-size`): the same number for a short, a long and an empty text,
/// and with or without a width.
pub(crate) fn get_field_size(state: &mut LuaState) -> LuaResult<u32> {
    state.push(Val::Num(8191.0));
    Ok(1)
}

/// Whether the text is drawn with "..." in the rectangle that the FontString has now.
pub(crate) fn is_truncated(state: &mut LuaState) -> LuaResult<u32> {
    let id = frame_id_from_stack(state, 1)?;
    let is_limited = borrow_state(state)?
        .widgets
        .get(id)
        .is_some_and(WidgetTextLayout::is_limited);
    let truncated = is_limited && shown_text(state, id, room_in_rectangle)?.truncated;
    state.push(Val::Bool(truncated));
    Ok(1)
}

/// The height of a line of the FontString's text in its units.
pub(super) fn line_height(state: &LuaState, frame: &Frame) -> f32 {
    let scale = frame.text_layout_scale();
    let font_size = frame.font_size * frame.text_scale as f32;
    let fonts = state
        .app_data::<WowLuaAppData>()
        .and_then(|app| app.font_system.as_ref());
    let height = match fonts {
        Some(fonts) => {
            let rule = frame.line_rule(fonts.borrow().raster_scale());
            crate::render::font::line_height(font_size * scale, rule).map(|height| height / scale)
        }
        None => line_height_for_font_size(font_size),
    };
    height.unwrap_or_default()
}

pub(crate) fn get_line_height(state: &mut LuaState) -> LuaResult<u32> {
    let id = frame_id_from_stack(state, 1)?;
    let height = borrow_state(state)?
        .widgets
        .get(id)
        .map_or(0.0, |frame| line_height(state, frame));
    push(state, height)
}
