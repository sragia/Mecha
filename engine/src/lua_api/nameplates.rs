//! Nameplates: the frames that the client keeps over the units of the world.
//!
//! The client creates `NamePlate1`, `NamePlate2`... when it needs them, gives each one a unit and
//! a token, moves it with the unit and uses it again when the unit has left. What is inside comes
//! from Blizzard_NamePlates and from addons, which learn of the plates through the events and
//! `C_NamePlate`. `placement` says where a plate stands, `hit_test` where it takes the mouse.
//!
//! MEASURED (12.2.0.71601, PTR, open world; `tests/conformance/client/*-probe9.json`): the object
//! type `NamePlate`; the plate is protected and its `UnitFrame` is not; the plate has strata
//! `WORLD` and the shown plates have the levels from 100 up; an addon's child of a plate has
//! `MEDIUM` and the level above the plate, `UnitFrame` has `MEDIUM` and level 2; the health bar's
//! values are secret; `GetHitTestPoints` is refused to tainted code; a plate is shown already at
//! `NAME_PLATE_CREATED`; a new unit takes the frame that was freed last and the lowest free token.
//!
//! What is still INFERRED from the documentation and Blizzard's code, all in one list, with the
//! place to correct and the question of the probe that answers it:
//! - `IsObjectType` answers true for `Frame` and `NamePlate` (`identity.rs`).
//! - Which plate has which level: the target the highest, then the nearer the higher
//!   (`placement::levels`; `nameplate.tokens`).
//! - Why `UnitFrame` has level 2: here a frame with `useParentLevel` that `SetParent` puts on a
//!   plate gets it, and does not follow the plate's level (`nameplate_rules::PLATE_SHARED_CHILD_LEVEL`).
//! - `MEDIUM` for children holds for plates only; other children of `WorldFrame` are UNKNOWN
//!   (`nameplate_rules::child_strata`).
//! - `WorldFrame:IsProtected` stays false with plates; the client's answer is UNKNOWN
//!   (`methods_helpers::frame_blocks_protected_state`).
//! - A plate is shown still at `NAME_PLATE_UNIT_REMOVED`, and `GetNamePlateForUnit` answers at
//!   both events: Blizzard's code needs it (`add`, `remove`; `nameplate.events`). After that it is
//!   hidden.
//! - The dead have no plate. In combat everybody else has one, also a unit that does not fight. Out
//!   of combat only the target has one, unless `nameplateShowAll` is on (`shown_units`).
//! - In instances the plates of friendly units are the forbidden ones (`shown_units`;
//!   `nameplate.events`).
//! - The plate itself has the scale of `UIParent` times the one of the CVars, and the alpha. Both
//!   depend on the distance as the descriptions of the CVars say (`placement::geometry`;
//!   `nameplate.1.state`, `nameplate.tokens`). Measured in a screenshot is only the size of the bar
//!   on the target's plate: `SetNamePlateSize` times both scales.
//! - Without hit-test points a plate does not take the mouse: Blizzard's code clears them where only
//!   the name shows. Offsets and insets are in units of the plate, and the area ends at its edge
//!   (`hit_test::area`).
//! - The text of the error for a change of the points that is not permitted
//!   (`hit_test::changeable_plate`).
//! - A click with either button selects the unit, the mouse on it makes it `mouseover` and shows its
//!   tooltip (`mouseover.rs`).
//! - All enemies attack the same member of the group (`world_units::refresh_attacks`).
//! - There are 5 boss tokens (`world_units::BOSS_TOKENS`; `nameplate.boss-tokens`).

use super::frame::methods::core_state::visibility::show_or_hide;
use super::globals::create_frame::helpers_shared::create_frame_instance;
use super::globals::state_backed_queries::dispatch_event_now;
use super::globals::unit_misc::{existing_guid_for_unit, party_guid_for_index};
use super::methods::{
    borrow_state, borrow_state_mut, create_string, create_table, frame_ref, table_set_num,
};
use super::state::SimState;
use crate::lua_bridge::FromStack;
use crate::widget::WidgetType;
use rilua::vm::state::LuaState;
use rilua::{LuaResult, Val};

pub(crate) mod hit_test;
mod placement;

/// `nameplate1` to `nameplate40`.
const TOKENS: usize = 40;
/// Units with at least this reaction are friendly.
const FRIENDLY: i32 = 5;
/// Handlers of the events may change the units again.
const PASSES: usize = 4;

/// MEASURED: tainted code gets secrets from the health bar of a plate, also in the open world.
/// The client gets there because Blizzard's code itself receives secrets from `UnitHealth`, which
/// Mecha gives to tainted code only. So the bar is marked when Blizzard's code puts a unit frame
/// on a plate, before any addon hears of the unit. `UnitHealth` is `SecretReturns`, so this holds
/// for every unit.
pub(crate) fn mark_secret_health(
    state: &mut LuaState,
    frame: u64,
    parent: Option<u64>,
) -> LuaResult<()> {
    if !rilua::api::state_is_secure(state) {
        return Ok(());
    }
    let mut sim = borrow_state_mut(state)?;
    if !parent.is_some_and(|parent| sim.nameplates.token_of(parent).is_some()) {
        return Ok(());
    }
    let child = |id: u64, key: &str| sim.widgets.get(id)?.children_keys.get(key).copied();
    let bar = child(frame, "HealthBarsContainer").and_then(|bars| child(bars, "healthBar"));
    if let Some(bar) = bar.and_then(|bar| sim.widgets.get_mut(bar)) {
        crate::lua_api::secret_boundary::mark_secret_bar_value(bar);
    }
    Ok(())
}

#[derive(Default)]
pub struct NamePlates {
    plates: Vec<Plate>,
    /// Counts the plates that lost their unit.
    removals: u64,
    updating: bool,
    outdated: bool,
    drift: placement::Drift,
}

struct Plate {
    frame: u64,
    forbidden: bool,
    unit: Option<PlateUnit>,
    /// What the frame was last set to.
    geometry: Option<placement::Geometry>,
    hit_test: hit_test::HitTest,
    /// When it lost its unit, as a number of `NamePlates::removals`.
    freed: u64,
}

struct PlateUnit {
    guid: String,
    /// `nameplate1` is 0.
    token: usize,
    friendly: bool,
    distance: f64,
    /// Number of its place on the screen, among the friendly units or among the others.
    place: usize,
}

struct ShownUnit {
    guid: String,
    friendly: bool,
    forbidden: bool,
    distance: f64,
}

fn token_name(token: usize) -> String {
    format!("nameplate{}", token + 1)
}

fn cvar_number(sim: &SimState, name: &str) -> f64 {
    (sim.cvars.get(name))
        .and_then(|value| value.parse().ok())
        .unwrap_or_default()
}

fn cvar_is_on(sim: &SimState, name: &str) -> bool {
    sim.cvars.cached_integer_nonzero(name).unwrap_or(false)
}

impl NamePlates {
    /// GUID of the unit whose plate this frame is.
    pub(crate) fn unit_of(&self, frame: u64) -> Option<&str> {
        let plate = self.plates.iter().find(|plate| plate.frame == frame)?;
        Some(&plate.unit.as_ref()?.guid)
    }

    /// The token of the unit whose plate this frame is.
    pub(crate) fn token_of(&self, frame: u64) -> Option<String> {
        let mut plates = self.in_use();
        let (_, unit) = plates.find(|(plate, _)| plate.frame == frame)?;
        Some(token_name(unit.token))
    }

    pub(crate) fn is_plate(&self, frame: u64) -> bool {
        self.plates.iter().any(|plate| plate.frame == frame)
    }

    fn of_unit(&self, guid: &str) -> Option<&Plate> {
        let is_unit = |plate: &&Plate| plate.unit.as_ref().is_some_and(|unit| unit.guid == guid);
        self.plates.iter().find(is_unit)
    }

    fn in_use(&self) -> impl Iterator<Item = (&Plate, &PlateUnit)> {
        (self.plates.iter()).filter_map(|plate| Some((plate, plate.unit.as_ref()?)))
    }
}

fn shown_units(sim: &SimState) -> Vec<ShownUnit> {
    /// The group stands around the player.
    const MEMBER_DISTANCE: f64 = 10.0;
    let on = |name| cvar_is_on(sim, name);
    let everybody = sim.player.in_combat || on("nameplateShowAll");
    let target = sim.current_target.as_ref().map(|unit| &unit.guid);
    let (enemies, minus) = (on("nameplateShowEnemies"), on("nameplateShowEnemyMinus"));
    let friendly_npcs = on("nameplateShowFriendlyNpcs");
    let friendly_players = on("nameplateShowFriendlyPlayers");
    let reach = cvar_number(sim, "nameplateMaxDistance");
    let units = (sim.world_units.iter())
        .filter(|unit| unit.is_alive() && unit.distance <= reach)
        .filter(
            |unit| match (unit.info.reaction < FRIENDLY, unit.info.is_player) {
                (true, _) => enemies && (minus || unit.info.classification != "minus"),
                (false, true) => friendly_players,
                (false, false) => friendly_npcs,
            },
        )
        .map(|unit| {
            (
                unit.info.guid.clone(),
                unit.info.reaction >= FRIENDLY,
                unit.distance,
            )
        });
    let grouped = friendly_players && sim.party_group_active;
    let members = (sim.party_members.iter().enumerate())
        .filter(|(index, member)| {
            grouped
                && member.connected
                && member.dead_since.is_none()
                && !sim.raid.out_of_range.contains(index)
        })
        .map(|(index, _)| (party_guid_for_index(index), true, MEMBER_DISTANCE));
    units
        .chain(members)
        .filter(|(guid, ..)| everybody || target == Some(guid))
        .take(TOKENS)
        .map(|(guid, friendly, distance)| ShownUnit {
            guid,
            friendly,
            forbidden: friendly && sim.world.in_instance,
            distance,
        })
        .collect()
}

/// Give every unit its plate and every plate its place. The client does this in each frame.
pub(crate) fn update(state: &mut LuaState) -> LuaResult<()> {
    {
        let mut sim = borrow_state_mut(state)?;
        if sim.nameplates.updating {
            sim.nameplates.outdated = true;
            return Ok(());
        }
        if !sim.is_logged_in || shown_units(&sim).is_empty() && sim.nameplates.in_use().count() == 0
        {
            return Ok(());
        }
        sim.nameplates.updating = true;
    }
    let result = update_until_settled(state);
    borrow_state_mut(state)?.nameplates.updating = false;
    result
}

fn update_until_settled(state: &mut LuaState) -> LuaResult<()> {
    for _ in 0..PASSES {
        borrow_state_mut(state)?.nameplates.outdated = false;
        update_units(state)?;
        placement::apply(state)?;
        if !borrow_state(state)?.nameplates.outdated {
            break;
        }
    }
    Ok(())
}

fn update_units(state: &mut LuaState) -> LuaResult<()> {
    let shown = shown_units(&*borrow_state(state)?);
    let is_shown = |plate: &Plate, unit: &PlateUnit| {
        (shown.iter()).any(|new| new.guid == unit.guid && new.forbidden == plate.forbidden)
    };
    let leaving: Vec<_> = (borrow_state(state)?.nameplates.plates.iter().enumerate())
        .filter(|(_, plate)| {
            plate
                .unit
                .as_ref()
                .is_some_and(|unit| !is_shown(plate, unit))
        })
        .map(|(index, _)| index)
        .collect();
    for index in leaving {
        remove(state, index)?;
    }
    for unit in shown {
        if borrow_state(state)?
            .nameplates
            .of_unit(&unit.guid)
            .is_none()
        {
            add(state, unit)?;
        }
    }
    Ok(())
}

fn fire(state: &mut LuaState, forbidden: bool, event: &str, payload: Val) -> LuaResult<()> {
    let prefix = if forbidden { "FORBIDDEN_" } else { "" };
    dispatch_event_now(state, &format!("{prefix}{event}"), &[payload])
}

fn add(state: &mut LuaState, unit: ShownUnit) -> LuaResult<()> {
    let forbidden = unit.forbidden;
    let (token, place, plate) = {
        let sim = borrow_state(state)?;
        let used = |number: &usize, number_of: fn(&PlateUnit) -> usize, any: bool| {
            (sim.nameplates.in_use()).any(|(_, other)| {
                (any || other.friendly == unit.friendly) && number_of(other) == *number
            })
        };
        let Some(token) = (0..TOKENS).find(|token| !used(token, |unit| unit.token, true)) else {
            return Ok(());
        };
        let place = (0..).find(|place| !used(place, |unit| unit.place, false));
        let is_free = |plate: &Plate| plate.forbidden == forbidden && plate.unit.is_none();
        // MEASURED: the frame that was freed last is used first.
        let plates = sim.nameplates.plates.iter().enumerate();
        let free = plates.filter(|(_, plate)| is_free(plate));
        let plate = free
            .max_by_key(|(_, plate)| plate.freed)
            .map(|(index, _)| index);
        (token, place.unwrap_or_default(), plate)
    };
    let index = match plate {
        Some(index) => index,
        None => create(state, forbidden)?,
    };
    let frame = {
        let mut sim = borrow_state_mut(state)?;
        let now = sim.clock_elapsed().as_secs_f64();
        sim.world_units
            .set_nameplate(token, Some(unit.guid.clone()));
        let plate = &mut sim.nameplates.plates[index];
        plate.hit_test.open_for_addons(now);
        plate.unit = Some(PlateUnit {
            guid: unit.guid,
            token,
            friendly: unit.friendly,
            distance: unit.distance,
            place,
        });
        plate.frame
    };
    placement::apply(state)?;
    show_or_hide(state, frame, true)?;
    let token = create_string(state, &token_name(token));
    fire(state, forbidden, "NAME_PLATE_UNIT_ADDED", token)
}

/// `NAME_PLATE_CREATED` comes once for each frame.
fn create(state: &mut LuaState, forbidden: bool) -> LuaResult<usize> {
    let (name, world) = {
        let sim = borrow_state(state)?;
        let plates = &sim.nameplates.plates;
        let number = plates
            .iter()
            .filter(|plate| plate.forbidden == forbidden)
            .count()
            + 1;
        let prefix = if forbidden { "Forbidden" } else { "" };
        (
            format!("{prefix}NamePlate{number}"),
            sim.widgets.get_id_by_name("WorldFrame"),
        )
    };
    let kind = hit_test::OBJECT_TYPE;
    let frame = create_frame_instance(
        state,
        WidgetType::Frame,
        kind,
        Some(name),
        world,
        true,
        None,
    )?;
    // MEASURED: the frame is shown when `NAME_PLATE_CREATED` fires, without size and points.
    let index = {
        let mut sim = borrow_state_mut(state)?;
        if let Some(widget) = sim.widgets.get_mut(frame) {
            widget.forbidden = forbidden;
            widget.owner_addon = None;
            // MEASURED: `IsProtected` answers true, true.
            widget.is_protected = true;
            // Its anchors belong to the client: what hangs on it is restricted too.
            widget.anchor_propagation = true;
            widget.anchor_propagation_guard = true;
        }
        sim.nameplates.plates.push(Plate {
            frame,
            forbidden,
            unit: None,
            geometry: None,
            hit_test: Default::default(),
            freed: 0,
        });
        sim.nameplates.plates.len() - 1
    };
    let frame = frame_ref(state, frame)?;
    fire(state, forbidden, "NAME_PLATE_CREATED", frame)?;
    Ok(index)
}

fn remove(state: &mut LuaState, index: usize) -> LuaResult<()> {
    let (frame, forbidden, token) = {
        let sim = borrow_state(state)?;
        let plate = &sim.nameplates.plates[index];
        let Some(unit) = &plate.unit else {
            return Ok(());
        };
        (plate.frame, plate.forbidden, unit.token)
    };
    let name = token_name(token);
    let payload = create_string(state, &name);
    fire(state, forbidden, "NAME_PLATE_UNIT_REMOVED", payload)?;
    {
        let mut sim = borrow_state_mut(state)?;
        sim.nameplates.removals += 1;
        let removals = sim.nameplates.removals;
        sim.nameplates.plates[index].freed = removals;
        sim.nameplates.plates[index].unit = None;
        sim.world_units.set_nameplate(token, None);
        sim.nameplate_configuration.simplified.remove(&name);
        sim.nameplate_configuration.behind_camera.remove(&name);
    }
    show_or_hide(state, frame, false)
}

// ── C_NamePlate ──────────────────────────────────────────────────────────────

/// `GetNamePlateForUnit(unitToken, includeForbidden = false)`
pub(crate) fn get_for_unit(state: &mut LuaState) -> LuaResult<u32> {
    let unit = String::from_stack(state, 1)?;
    let include_forbidden = Option::<bool>::from_stack(state, 2)?.unwrap_or(false);
    let frame = {
        let sim = borrow_state(state)?;
        existing_guid_for_unit(&sim, &unit)
            .and_then(|guid| sim.nameplates.of_unit(&guid))
            .filter(|plate| include_forbidden || !plate.forbidden)
            .map(|plate| plate.frame)
    };
    let Some(frame) = frame else { return Ok(0) };
    let frame = frame_ref(state, frame)?;
    state.push(frame);
    Ok(1)
}

/// `GetNamePlates()`: those with a unit. Blizzard's code passes `issecure()` to include the
/// forbidden ones, which the documentation does not mention.
pub(crate) fn get_all(state: &mut LuaState) -> LuaResult<u32> {
    let include_forbidden = Option::<bool>::from_stack(state, 1)?.unwrap_or(false);
    let mut frames: Vec<_> = (borrow_state(state)?.nameplates.in_use())
        .filter(|(plate, _)| include_forbidden || !plate.forbidden)
        .map(|(plate, unit)| (unit.token, plate.frame))
        .collect();
    frames.sort_unstable();
    let list = create_table(state);
    state.push(list);
    if let Val::Table(list) = list {
        for (index, (_, frame)) in frames.into_iter().enumerate() {
            let frame = frame_ref(state, frame)?;
            table_set_num(state, list, (index + 1) as f64, frame);
        }
    }
    Ok(1)
}
