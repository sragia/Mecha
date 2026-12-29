//! Casts of the units around the player. In combat one of them starts a cast now and then, because
//! cast bars are what addons for nameplates and bosses need to test.

use super::{WorldUnit, unit_argument};
use crate::lua_api::game_data::{CastTargetSnapshot, CastingState};
use crate::lua_api::globals::combat_verbs::{spell_icon, spell_name};
use crate::lua_api::globals::state_backed_queries::dispatch_event_now;
use crate::lua_api::globals::targeting_verbs::target_snapshot_for_guid;
use crate::lua_api::methods::{borrow_state, borrow_state_mut, create_string};
use crate::lua_api::spellcast_events::cast_guid;
use crate::lua_api::state::SimState;
use crate::lua_bridge::FromStack;
use rilua::vm::state::LuaState;
use rilua::{LuaResult, Val, runtime_error};

/// Seconds from the start of the fight to the first cast, and from the end of one to the next.
const FIRST_AFTER: f64 = 2.0;
const PAUSE: f64 = 4.0;

#[derive(Clone, Copy)]
struct Spell {
    id: u32,
    seconds: f64,
    channel: bool,
    interruptible: bool,
}

/// One of each kind that a cast bar shows differently.
const SPELLS: [Spell; 4] = [
    spell(133, 3.0, false, true),   // Fireball
    spell(198590, 4.0, true, true), // Drain Soul
    spell(116, 2.5, false, false),  // Frostbolt
    spell(5740, 5.0, true, false),  // Rain of Fire
];

const fn spell(id: u32, seconds: f64, channel: bool, interruptible: bool) -> Spell {
    Spell {
        id,
        seconds,
        channel,
        interruptible,
    }
}

pub(crate) struct UnitCast {
    pub(crate) cast: CastingState,
    channel: bool,
    interruptible: bool,
}

#[derive(Default)]
pub(super) struct Schedule {
    /// On the clock of `GetTime`.
    next: Option<f64>,
    started: usize,
    stopped: bool,
}

impl WorldUnit {
    /// What `UnitCastingInfo` or `UnitChannelInfo` shows, and whether it can be interrupted.
    pub(crate) fn cast(&self, channel: bool) -> Option<(&CastingState, bool)> {
        let current = self.cast.as_ref().filter(|cast| cast.channel == channel)?;
        Some((&current.cast, current.interruptible))
    }
}

pub(super) fn tick(state: &mut LuaState) -> LuaResult<()> {
    let (ended, in_combat) = {
        let sim = borrow_state(state)?;
        let now = sim.clock_elapsed().as_secs_f64();
        let ended: Vec<_> = (sim.world_units.iter())
            .filter(|unit| {
                let cast = unit.cast.as_ref();
                cast.is_some_and(|cast| !unit.is_alive() || cast.cast.end_time() <= now)
            })
            .map(|unit| unit.key.clone())
            .collect();
        (ended, sim.player.in_combat)
    };
    for key in ended {
        end(state, &key, None)?;
    }
    if !in_combat {
        borrow_state_mut(state)?.world_units.casts.next = None;
        return Ok(());
    }
    let next = take_next(&mut *borrow_state_mut(state)?);
    match next {
        Some((guid, spell)) => start(state, &guid, spell),
        None => Ok(()),
    }
}

/// The living enemies take turns.
fn take_next(sim: &mut SimState) -> Option<(String, Spell)> {
    let now = sim.clock_elapsed().as_secs_f64();
    let units = &mut sim.world_units;
    if units.casts.stopped || *units.casts.next.get_or_insert(now + FIRST_AFTER) > now {
        return None;
    }
    let turn = units.casts.started;
    let ready: Vec<_> = (units.hostile())
        .map(|unit| (unit.info.guid.clone(), unit.cast.is_none()))
        .collect();
    let (guid, idle) = ready.get(turn % ready.len().max(1))?.clone();
    let spell = SPELLS[turn % SPELLS.len()];
    units.casts.started += 1;
    units.casts.next = Some(now + spell.seconds + PAUSE);
    idle.then_some((guid, spell))
}

fn start(state: &mut LuaState, guid: &str, spell: Spell) -> LuaResult<()> {
    let name = spell_name(spell.id);
    let icon_path = spell_icon(spell.id);
    let started = {
        let mut sim = borrow_state_mut(state)?;
        let cast_id = sim.next_cast_id;
        sim.next_cast_id = cast_id.wrapping_add(1);
        let start_time = sim.clock_elapsed().as_secs_f64();
        let target = (sim.world_units.by_guid(guid))
            .and_then(|unit| unit.target())
            .and_then(|target| target_snapshot_for_guid(&sim, target))
            .map(|target| CastTargetSnapshot {
                guid: target.guid,
                name: target.name,
                is_player: target.is_player,
            });
        sim.world_units.unit_mut(guid).map(|unit| {
            unit.cast = Some(UnitCast {
                cast: CastingState {
                    spell_id: spell.id,
                    spell_name: name,
                    icon_path,
                    start_time,
                    duration: spell.seconds,
                    cast_id,
                    target,
                    empower: None,
                    delay_time: 0.0,
                    item: None,
                },
                channel: spell.channel,
                interruptible: spell.interruptible,
            });
            (unit.key.clone(), cast_id)
        })
    };
    let Some((key, cast_id)) = started else {
        return Ok(());
    };
    let event = if spell.channel {
        "UNIT_SPELLCAST_CHANNEL_START"
    } else {
        "UNIT_SPELLCAST_START"
    };
    fire(state, event, &key, (cast_id, spell.id), None)
}

/// The end of the unit's cast, if it has one: complete, or interrupted by a GUID.
pub(super) fn end(state: &mut LuaState, unit: &str, interrupted: Option<&str>) -> LuaResult<()> {
    let ended = {
        let mut sim = borrow_state_mut(state)?;
        let guid = sim.world_units.guid_of_token(unit).map(str::to_owned);
        let unit = guid.and_then(|guid| sim.world_units.unit_mut(&guid));
        unit.and_then(|unit| {
            let alive = unit.is_alive();
            unit.cast.take().map(|cast| (unit.key.clone(), cast, alive))
        })
    };
    let Some((key, UnitCast { cast, channel, .. }, alive)) = ended else {
        return Ok(());
    };
    let ids = (cast.cast_id, cast.spell_id);
    let interrupter = interrupted
        .map(|guid| create_string(state, guid))
        .unwrap_or(Val::Nil);
    if channel {
        return fire(
            state,
            "UNIT_SPELLCAST_CHANNEL_STOP",
            &key,
            ids,
            Some(interrupter),
        );
    }
    if interrupted.is_some() {
        fire(
            state,
            "UNIT_SPELLCAST_INTERRUPTED",
            &key,
            ids,
            Some(interrupter),
        )?;
    }
    fire(state, "UNIT_SPELLCAST_STOP", &key, ids, None)?;
    if interrupted.is_none() && alive {
        fire(state, "UNIT_SPELLCAST_SUCCEEDED", &key, ids, None)?;
    }
    Ok(())
}

/// The payload is unit, cast GUID and spell ID, for some events the interrupter, and the bar ID.
fn fire(
    state: &mut LuaState,
    event: &str,
    unit: &str,
    (cast_id, spell_id): (u32, u32),
    interrupter: Option<Val>,
) -> LuaResult<()> {
    let mut args = vec![
        create_string(state, unit),
        create_string(state, &cast_guid(cast_id)),
        Val::Num(f64::from(spell_id)),
    ];
    args.extend(interrupter);
    args.push(Val::Num(f64::from(cast_id)));
    dispatch_event_now(state, event, &args)
}

/// `A_Admin.StartWorldUnitCast(unit, spellID, seconds[, channel[, interruptible]])`
pub(super) fn start_from_lua(state: &mut LuaState) -> LuaResult<u32> {
    let guid = unit_argument(state, "StartWorldUnitCast")?;
    let id = u32::from_stack(state, 2)?;
    let seconds = f64::from_stack(state, 3)?;
    if !seconds.is_finite() || seconds <= 0.0 {
        return Err(runtime_error(
            "StartWorldUnitCast: seconds must be positive",
        ));
    }
    let channel = Option::<bool>::from_stack(state, 4)?.unwrap_or(false);
    let interruptible = Option::<bool>::from_stack(state, 5)?.unwrap_or(true);
    end(state, &key_of(state, &guid)?, None)?;
    start(state, &guid, spell(id, seconds, channel, interruptible))?;
    Ok(0)
}

/// `A_Admin.StopWorldUnitCast(unit[, interrupterGUID])`
pub(super) fn stop_from_lua(state: &mut LuaState) -> LuaResult<u32> {
    let guid = unit_argument(state, "StopWorldUnitCast")?;
    let interrupter = Option::<String>::from_stack(state, 2)?;
    end(state, &key_of(state, &guid)?, interrupter.as_deref())?;
    Ok(0)
}

fn key_of(state: &LuaState, guid: &str) -> LuaResult<String> {
    let sim = borrow_state(state)?;
    Ok(sim
        .world_units
        .by_guid(guid)
        .map(|unit| unit.key.clone())
        .unwrap_or_default())
}

/// `A_Admin.SetWorldUnitCasts(running)`: whether the units cast by themselves.
pub(super) fn set_running(state: &mut LuaState) -> LuaResult<u32> {
    let running = bool::from_stack(state, 1)?;
    borrow_state_mut(state)?.world_units.casts.stopped = !running;
    Ok(0)
}
