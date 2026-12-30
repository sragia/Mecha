//! The countdown numbers of a Cooldown. The client writes them into a FontString of the frame,
//! which addons find with GetRegions or GetCountdownFontString and change like any other.
//!
//! MEASURED on 12.2.0.71601 (`cooldown.state.*` of MechaProbe): the FontString exists and is shown
//! from the start, `SetCooldown` writes the number at once, every number shows it again, and
//! `Clear` leaves the last number in it.

#[cfg(feature = "retail-12-0-5")]
use super::countdown_formatter::formatted_countdown;
use crate::lua_api::frame::methods::button_anchor_hierarchy::project_font_object_for_frame;
use crate::lua_api::frame::methods::core_state::visibility::show_or_hide;
use crate::lua_api::frame::methods::text_attribute_event::write_native_text;
use crate::lua_api::frame::methods::widgets::shared::opt_string;
use crate::lua_api::globals::create_frame::create_frame_instance;
use crate::lua_api::methods::{
    borrow_state, borrow_state_mut, frame_id_from_stack, frame_ref, table_get,
};
use crate::widget::{AnchorPoint, DrawLayer, Frame, WidgetType};
use rilua::vm::state::LuaState;
use rilua::{LuaResult, Val};

/// Not measured in the older clients, where the FontString comes with the first number.
pub(super) const NUMBERS_FROM_THE_START: bool = cfg!(any(
    feature = "retail-12-2-0",
    feature = "client-wowforever"
));
/// The Font that Blizzard chooses for icons of 50 pixels.
const DEFAULT_FONT: &str = "GameFontHighlightHugeOutline";
const MINUTE: f64 = 60.0;
const HOUR: f64 = 60.0 * MINUTE;
const DAY: f64 = 24.0 * HOUR;
const UNITS: [(f64, char); 3] = [(DAY, 'd'), (HOUR, 'h'), (MINUTE, 'm')];
/// Aura timers count in a unit from this many of it on (`SecondsToTimeAbbrev`).
const AURA_UNIT_THRESHOLD: f64 = 1.5;

/// The time as the client writes it, with the formats of its `COOLDOWN_DURATION_*` strings.
/// The larger units are rounded up like those of `GarrisonMission_GetDurationStringCompact`,
/// and the thresholds do what the API documentation says about them.
pub(super) fn countdown_text(cooldown: &Frame, seconds: f64) -> String {
    if seconds < cooldown.cooldown_countdown_milliseconds_threshold_seconds {
        return format!("{seconds:.1}");
    }
    if cooldown.cooldown_use_aura_display_time {
        return in_unit(seconds, AURA_UNIT_THRESHOLD)
            .unwrap_or_else(|| format!("{}", seconds.floor()));
    }
    let whole = seconds.ceil();
    let threshold = cooldown.cooldown_countdown_abbrev_threshold_seconds;
    if whole >= MINUTE && seconds < threshold && (MINUTE..=HOUR).contains(&threshold) {
        return format!("{}:{:02}", (whole / MINUTE).floor(), whole % MINUTE);
    }
    in_unit(whole, 1.0).unwrap_or_else(|| format!("{whole}"))
}

/// The time in the largest unit of which there are at least `at_least`.
fn in_unit(seconds: f64, at_least: f64) -> Option<String> {
    let (length, name) = UNITS
        .into_iter()
        .find(|(length, _)| seconds >= length * at_least)?;
    Some(format!("{}{name}", (seconds / length).ceil()))
}

/// Write the time that is left at `now`, or hide the numbers when none are to be shown.
pub(super) fn update_numbers(state: &mut LuaState, cooldown_id: u64, now: f64) -> LuaResult<()> {
    let (seconds, secret, font_string, hidden) = {
        let sim = borrow_state(state)?;
        let Some(cooldown) = sim.widgets.get(cooldown_id) else {
            return Ok(());
        };
        (
            cooldown.cooldown_countdown_seconds(now),
            cooldown.secret_timing,
            cooldown.cooldown_countdown_font_string_id,
            cooldown.cooldown_hide_countdown,
        )
    };
    let text = match seconds {
        Some(seconds) => text_of(state, cooldown_id, seconds, secret)?,
        None => None,
    };
    match (text, font_string) {
        (Some(text), _) => {
            let id = font_string_of(state, cooldown_id)?;
            write_native_text(state, id, Some(text), secret)?;
            show_or_hide(state, id, true)
        }
        (None, Some(id)) if NUMBERS_FROM_THE_START && !hidden => {
            write_native_text(state, id, None, secret)?;
            Ok(())
        }
        (None, Some(id)) => show_or_hide(state, id, false),
        (None, None) => Ok(()),
    }
}

fn text_of(
    state: &mut LuaState,
    cooldown_id: u64,
    seconds: f64,
    secret: bool,
) -> LuaResult<Option<String>> {
    let own_text = {
        let sim = borrow_state(state)?;
        let cooldown = sim.widgets.get(cooldown_id);
        let without_formatter = cooldown.filter(|frame| !frame.cooldown_has_countdown_formatter);
        without_formatter.map(|cooldown| countdown_text(cooldown, seconds))
    };
    #[cfg(feature = "retail-12-0-5")]
    if own_text.is_none() {
        return Ok(formatted_countdown(state, cooldown_id, seconds, secret));
    }
    Ok(own_text)
}

/// What a new Cooldown brings along.
pub(super) fn begin(state: &mut LuaState, cooldown_id: u64) -> LuaResult<()> {
    if NUMBERS_FROM_THE_START {
        font_string_of(state, cooldown_id)?;
        borrow_state_mut(state)?.widgets.arm_cooldown(cooldown_id);
    }
    Ok(())
}

fn font_string_of(state: &mut LuaState, cooldown_id: u64) -> LuaResult<u64> {
    let existing = borrow_state(state)?
        .widgets
        .get(cooldown_id)
        .and_then(|cooldown| cooldown.cooldown_countdown_font_string_id);
    if let Some(id) = existing {
        return Ok(id);
    }
    let id = create_frame_instance(
        state,
        WidgetType::FontString,
        "FontString",
        None,
        Some(cooldown_id),
        true,
        None,
    )?;
    {
        let mut sim = borrow_state_mut(state)?;
        if let Some(font_string) = sim.widgets.get_mut_visual(id) {
            font_string.draw_layer = DrawLayer::Overlay;
            let center = AnchorPoint::Center;
            font_string.set_point(center, Some(cooldown_id as usize), center, 0.0, 0.0);
        }
        if let Some(cooldown) = sim.widgets.get_mut_visual(cooldown_id) {
            cooldown.cooldown_countdown_font_string_id = Some(id);
        }
    }
    set_font(state, id, DEFAULT_FONT)?;
    Ok(id)
}

fn set_font(state: &mut LuaState, font_string_id: u64, name: &str) -> LuaResult<()> {
    let font = table_get(state, Val::Table(state.global), name);
    if !matches!(font, Val::Table(_)) {
        return Ok(());
    }
    project_font_object_for_frame(state, font_string_id, font)
}

pub(super) fn set_countdown_font(state: &mut LuaState) -> LuaResult<u32> {
    let cooldown_id = frame_id_from_stack(state, 1)?;
    if let Some(name) = opt_string(state, 2) {
        let id = font_string_of(state, cooldown_id)?;
        set_font(state, id, &name)?;
    }
    Ok(0)
}

pub(super) fn get_countdown_font_string(state: &mut LuaState) -> LuaResult<u32> {
    let cooldown_id = frame_id_from_stack(state, 1)?;
    let id = font_string_of(state, cooldown_id)?;
    let font_string = frame_ref(state, id)?;
    state.push(font_string);
    Ok(1)
}
