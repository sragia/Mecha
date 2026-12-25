//! The creatures and enemy players around the player.
//!
//! In the game the server puts them there; here `A_Admin.AddWorldUnit` does. The client names such
//! a unit only by the tokens it has at the moment: `nameplateN`, `bossN`, `arenaN`, `target`,
//! `focus`. `WorldUnit::key` is the simulator's own name. Host code may send a unit event for a
//! key: the event goes out once for each real token (`raid_roster::unit_event_arguments`).

use super::game_data::{AuraIcon, AuraInfo};
use super::globals::admin::dispatch_health_events;
use super::globals::state_backed_queries::dispatch_event_now;
use super::globals::unit_api::{active_group_member_index, member_unit_token};
use super::globals::unit_misc::{existing_guid_for_unit, party_guid_for_index};
use super::methods::{
    borrow_state, borrow_state_mut, create_string, create_table, table_get, table_set,
    table_set_num, val_to_string,
};
use super::state::{SEEDED_LOCAL_CHARACTER_GUID, SimState};
use crate::c_api::c_pvp::ArenaOpponent;
#[cfg(any(feature = "retail-12-0-5", feature = "client-wowforever"))]
use crate::c_api::c_pvp_crowd_control::set_opponent;
use crate::lua_bridge::{FromStack, TableBuilder, stack_val};
use rilua::vm::state::LuaState;
use rilua::{LuaResult, Val, runtime_error};
use sim_input::TargetInfo;

pub(crate) mod casts;

/// `boss1` to `boss5`, the answer of `GetNumBossTokens`. INFERRED: warcraft.wiki.gg lists `Boss1` =
/// 257 to `Boss5` = 261 and then `Arena1` = 262 in `Enum.UnitTokenType`, and Blizzard's
/// `MAX_BOSS_FRAMES` is 5.
pub(crate) const BOSS_TOKENS: u32 = 5;
/// `arena1` to `arena5`, as Blizzard's `MAX_ARENA_ENEMIES`.
pub(crate) const ARENA_TOKENS: u32 = 5;
/// A dead creature comes back after this many seconds.
const RETURNS_AFTER: f64 = 10.0;
/// Yards from the camera to the first units, and what every further group of five adds.
const NEAREST: f64 = 15.0;
const GROUP_DEPTH: f64 = 6.0;

#[derive(Default)]
pub struct WorldUnits {
    units: Vec<WorldUnit>,
    /// GUIDs behind `nameplate1`, `nameplate2`... A group member can have a nameplate as well.
    plates: Vec<Option<String>>,
    /// GUID of the group member whom the units attack.
    attacked: Option<String>,
    added: u32,
    casts: casts::Schedule,
}

pub(crate) struct WorldUnit {
    /// `#1`, `#2`...: no token of the client looks like this.
    key: String,
    /// `boss1` or `arena2`, if the encounter or the match gives the unit one.
    token: Option<String>,
    pub(crate) info: TargetInfo,
    /// Yards from the camera.
    pub(crate) distance: f64,
    /// GUID of the unit it attacks.
    target: Option<String>,
    cast: Option<casts::UnitCast>,
    auras: Vec<AuraInfo>,
    /// On the clock of `GetTime`; a dead unit without this stays dead.
    returns_at: Option<f64>,
    /// A boss heals after a wipe instead of dying.
    recovers: bool,
    /// It is about to be removed, so its nameplate goes first.
    leaves: bool,
}

impl WorldUnit {
    pub(crate) fn key(&self) -> &str {
        &self.key
    }

    pub(crate) fn is_alive(&self) -> bool {
        self.info.health > 0 && !self.leaves
    }

    pub(crate) fn is_boss(&self) -> bool {
        self.info.classification == "worldboss"
            || (self.token.as_deref()).is_some_and(|token| token.starts_with("boss"))
    }

    pub(crate) fn auras(&self) -> &[AuraInfo] {
        &self.auras
    }

    pub(crate) fn target(&self) -> Option<&String> {
        self.target.as_ref()
    }

    fn is_hostile(&self) -> bool {
        self.info.is_enemy
    }
}

impl WorldUnits {
    pub(crate) fn iter(&self) -> impl Iterator<Item = &WorldUnit> {
        self.units.iter()
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.units.is_empty()
    }

    pub(crate) fn by_guid(&self, guid: &str) -> Option<&WorldUnit> {
        self.units.iter().find(|unit| unit.info.guid == guid)
    }

    pub(crate) fn by_key(&self, key: &str) -> Option<&WorldUnit> {
        self.units.iter().find(|unit| unit.key == key)
    }

    /// The GUID behind `nameplateN`, `bossN`, `arenaN` or a key.
    pub(crate) fn guid_of_token(&self, token: &str) -> Option<&str> {
        if self.units.is_empty() && self.plates.is_empty() {
            return None;
        }
        if let Some(index) = nameplate_index(token) {
            return self.plates.get(index)?.as_deref();
        }
        let named = |unit: &&WorldUnit| {
            unit.key == token
                || (unit.token.as_deref()).is_some_and(|own| own.eq_ignore_ascii_case(token))
        };
        let unit = self.units.iter().find(named)?;
        Some(&unit.info.guid)
    }

    /// The tokens a unit has besides the ones that the player's group and selection give it.
    pub(crate) fn tokens_of(&self, guid: &str) -> impl Iterator<Item = String> {
        let own = self.by_guid(guid).and_then(|unit| unit.token.clone());
        own.into_iter().chain(self.nameplate_token(guid))
    }

    pub(crate) fn nameplate_token(&self, guid: &str) -> Option<String> {
        let index = (self.plates.iter()).position(|plate| plate.as_deref() == Some(guid))?;
        Some(format!("nameplate{}", index + 1))
    }

    pub(crate) fn set_nameplate(&mut self, index: usize, guid: Option<String>) {
        if self.plates.len() <= index {
            self.plates.resize(index + 1, None);
        }
        self.plates[index] = guid;
    }

    /// The interface was reloaded: its nameplates are gone, the units are not.
    pub(crate) fn forget_nameplates(&mut self) {
        self.plates.clear();
    }

    /// Living units that fight the player's group, in the order in which they were added.
    pub(crate) fn hostile(&self) -> impl Iterator<Item = &WorldUnit> {
        (self.units.iter()).filter(|unit| unit.is_hostile() && unit.is_alive())
    }

    pub(crate) fn units_mut(&mut self) -> impl Iterator<Item = &mut WorldUnit> {
        self.units.iter_mut()
    }

    fn unit_mut(&mut self, guid: &str) -> Option<&mut WorldUnit> {
        self.units.iter_mut().find(|unit| unit.info.guid == guid)
    }
}

/// `bossN` or `arenaN`, as far as the client has them.
fn is_numbered_token(token: &str) -> bool {
    [("boss", BOSS_TOKENS), ("arena", ARENA_TOKENS)]
        .into_iter()
        .any(|(kind, count)| (1..=count).any(|number| token == format!("{kind}{number}")))
}

/// `nameplate1` is 0. The client reads tokens without regard to case.
pub(crate) fn nameplate_index(token: &str) -> Option<usize> {
    let (name, number) = token.split_at_checked("nameplate".len())?;
    if !name.eq_ignore_ascii_case("nameplate") {
        return None;
    }
    number.parse::<usize>().ok()?.checked_sub(1)
}

/// Change every copy of a unit: the one in the world or in the pool, the target and the focus.
pub(crate) fn update_unit(sim: &mut SimState, guid: &str, change: impl Fn(&mut TargetInfo)) {
    let selected = [
        &mut sim.current_target,
        &mut sim.current_focus,
        &mut sim.previous_target,
    ];
    (selected.into_iter().flatten())
        .chain(&mut sim.enemy_pool)
        .chain((sim.world_units.units.iter_mut()).map(|unit| &mut unit.info))
        .filter(|unit| unit.guid == guid)
        .for_each(change);
}

/// Take health from an enemy; a negative amount heals. A unit of the world that dies comes back.
pub(crate) fn deal_damage(sim: &mut SimState, guid: &str, amount: i32) {
    let returns_at = sim.clock_elapsed().as_secs_f64() + RETURNS_AFTER;
    let was_alive = (sim.world_units.by_guid(guid)).is_some_and(|unit| unit.info.health > 0);
    update_unit(sim, guid, |unit| {
        unit.health = (unit.health - amount).clamp(0, unit.health_max);
    });
    if let Some(unit) = sim.world_units.unit_mut(guid)
        && was_alive
        && unit.info.health == 0
    {
        unit.returns_at = Some(returns_at);
    }
}

/// The damage that the simulator deals to every enemy in combat, `amount` for a maximum and a
/// number. Returns the keys of the units.
pub(crate) fn damage(sim: &mut SimState, amount: impl Fn(f64, u64) -> f64) -> Vec<String> {
    /// Where a boss turns from losing health to healing, and back.
    const FLOOR: f64 = 0.05;
    const RECOVERED: f64 = 0.95;
    const HEAL_FACTOR: f64 = 3.0;
    if !sim.player.in_combat {
        return Vec::new();
    }
    let mut hurt = Vec::new();
    for (index, unit) in sim.world_units.units.iter_mut().enumerate() {
        if !unit.is_hostile() || !unit.is_alive() {
            continue;
        }
        let max = f64::from(unit.info.health_max);
        let health = f64::from(unit.info.health);
        let mut amount = amount(max, index as u64);
        if unit.is_boss() {
            unit.recovers |= health - amount < max * FLOOR;
            unit.recovers &= health < max * RECOVERED;
            if unit.recovers {
                amount *= -HEAL_FACTOR;
            }
        }
        hurt.push((unit.info.guid.clone(), unit.key.clone(), amount as i32));
    }
    (hurt.into_iter())
        .map(|(guid, key, amount)| {
            deal_damage(sim, &guid, amount);
            key
        })
        .collect()
}

fn fire_for_unit(state: &mut LuaState, event: &str, unit: &str) -> LuaResult<()> {
    let unit = create_string(state, unit);
    dispatch_event_now(state, event, &[unit])
}

/// Once per frame. The cast of a unit that died ends while its nameplate is still there.
pub(crate) fn tick(state: &mut LuaState) -> LuaResult<()> {
    if !borrow_state(state)?.world_units.is_empty() {
        let returned = take_returning_units(&mut *borrow_state_mut(state)?);
        for key in returned {
            dispatch_health_events(state, &key, false)?;
        }
        let renewed = renew_auras(&mut *borrow_state_mut(state)?);
        for key in renewed {
            publish_auras(state, &key)?;
        }
        casts::tick(state)?;
    }
    refresh(state)
}

fn take_returning_units(sim: &mut SimState) -> Vec<String> {
    let now = sim.clock_elapsed().as_secs_f64();
    let mut back = Vec::new();
    for unit in &mut sim.world_units.units {
        if unit.info.health <= 0 && unit.returns_at.is_some_and(|due| due <= now) {
            unit.returns_at = None;
            back.push((unit.key.clone(), unit.info.guid.clone()));
        }
    }
    (back.into_iter())
        .map(|(key, guid)| {
            update_unit(sim, &guid, |unit| unit.health = unit.health_max);
            key
        })
        .collect()
}

/// Bring up to date what follows from the units, the target and the fight.
pub(crate) fn refresh(state: &mut LuaState) -> LuaResult<()> {
    #[cfg(feature = "retail-12-2-0")]
    super::nameplates::update(state)?;
    if borrow_state(state)?.world_units.is_empty() {
        return Ok(());
    }
    refresh_attacks(state)
}

/// INFERRED: all of them attack one member of the group, a tank if there is one. That member has
/// the highest threat, everybody else none.
fn refresh_attacks(state: &mut LuaState) -> LuaResult<()> {
    let attacked = attacked_member(state)?;
    let (changed, previous) = {
        let mut sim = borrow_state_mut(state)?;
        let units = &mut sim.world_units;
        let mut changed = Vec::new();
        for unit in &mut units.units {
            let fights = unit.is_hostile() && unit.is_alive();
            let target = attacked.clone().filter(|_| fights);
            if unit.target != target {
                unit.target = target;
                changed.push(unit.key.clone());
            }
        }
        let previous = std::mem::replace(&mut units.attacked, attacked.clone());
        (changed, previous)
    };
    for key in &changed {
        fire_for_unit(state, "UNIT_FLAGS", key)?;
        fire_for_unit(state, "UNIT_TARGET", key)?;
        fire_for_unit(state, "UNIT_THREAT_LIST_UPDATE", key)?;
    }
    if !changed.is_empty() {
        for guid in [
            previous.filter(|unit| Some(unit) != attacked.as_ref()),
            attacked,
        ] {
            let member = guid.and_then(|guid| {
                let sim = borrow_state(state).ok()?;
                group_token(&sim, &guid)
            });
            if let Some(member) = member {
                fire_for_unit(state, "UNIT_THREAT_SITUATION_UPDATE", &member)?;
            }
        }
    }
    Ok(())
}

fn attacked_member(state: &LuaState) -> LuaResult<Option<String>> {
    let members = {
        let sim = borrow_state(state)?;
        if !sim.player.in_combat || sim.world_units.hostile().next().is_none() {
            return Ok(None);
        }
        if let Some(current) = sim.world_units.attacked.as_deref()
            && is_living_member(&sim, current)
        {
            return Ok(Some(current.to_owned()));
        }
        let others = if sim.party_group_active {
            sim.party_members.len()
        } else {
            0
        };
        (0..others)
            .map(|index| (member_unit_token(&sim, index), party_guid_for_index(index)))
            .filter(|(_, guid)| is_living_member(&sim, guid))
            .collect::<Vec<_>>()
    };
    let player = ("player".to_owned(), SEEDED_LOCAL_CHARACTER_GUID.to_owned());
    let alive = borrow_state(state)?.player.health > 0;
    let members: Vec<_> = (alive.then_some(player).into_iter())
        .chain(members)
        .collect();
    for (unit, guid) in &members {
        if super::globals::real::unit_roles::read_role(state, unit)?.0 == "TANK" {
            return Ok(Some(guid.clone()));
        }
    }
    Ok(members.into_iter().next().map(|(_, guid)| guid))
}

fn is_living_member(sim: &SimState, guid: &str) -> bool {
    if guid == SEEDED_LOCAL_CHARACTER_GUID {
        return sim.player.health > 0;
    }
    member_index(sim, guid).is_some_and(|index| {
        let member = &sim.party_members[index];
        member.connected && member.dead_since.is_none()
    })
}

/// Index of an active group member.
pub(crate) fn member_index(sim: &SimState, guid: &str) -> Option<usize> {
    if !sim.party_group_active {
        return None;
    }
    (0..sim.party_members.len()).find(|index| party_guid_for_index(*index) == guid)
}

fn group_token(sim: &SimState, guid: &str) -> Option<String> {
    if guid == SEEDED_LOCAL_CHARACTER_GUID {
        return Some("player".to_owned());
    }
    member_index(sim, guid).map(|index| member_unit_token(sim, index))
}

/// The unit that attacks `unit`, for the threat functions: whether it attacks this member.
/// `None` without a fight between the two.
pub(crate) fn is_attacked_by(sim: &SimState, unit: &str, mob: Option<&str>) -> Option<bool> {
    let guid = existing_guid_for_unit(sim, unit)?;
    if guid != SEEDED_LOCAL_CHARACTER_GUID && active_group_member_index(sim, unit).is_none() {
        return None;
    }
    let attacks = |attacker: &WorldUnit| Some(attacker.target.as_deref()? == guid);
    match mob {
        Some(mob) => {
            let mob = existing_guid_for_unit(sim, mob)?;
            attacks(sim.world_units.by_guid(&mob)?)
        }
        None => sim.world_units.iter().filter_map(attacks).max(),
    }
}

// ── Auras ────────────────────────────────────────────────────────────────────

/// An aura that ran out is cast again, so that one of each kind stays on the unit.
fn renew_auras(sim: &mut SimState) -> Vec<String> {
    let now = sim.clock_elapsed().as_secs_f64();
    let mut renewed = Vec::new();
    for unit in &mut sim.world_units.units {
        let mut changed = false;
        for aura in &mut unit.auras {
            if aura.duration > 0.0 && aura.expiration_time <= now {
                aura.expiration_time = now + aura.duration;
                changed = true;
            }
        }
        if changed {
            renewed.push(unit.key.clone());
        }
    }
    renewed
}

fn publish_auras(state: &mut LuaState, key: &str) -> LuaResult<()> {
    let info = crate::c_api::unit_aura_access::full_update_payload(state, key)?;
    let unit = create_string(state, key);
    dispatch_event_now(state, "UNIT_AURA", &[unit, info])
}

/// `A_Admin.AddWorldUnitAura(unit, {spell, name, icon, duration, stacks, helpful, mine, dispel})`
fn add_aura(state: &mut LuaState) -> LuaResult<u32> {
    let guid = unit_argument(state, "AddWorldUnitAura")?;
    let def = stack_val(state, 2);
    let spell_id = number(state, def, "spell").unwrap_or_default() as u32;
    let spell = crate::spell_lookup::get_spell(spell_id);
    let icon = (number(state, def, "icon").map(|icon| icon as i32))
        .or_else(|| spell.map(|spell| spell.icon_file_data_id as i32));
    let name = text(state, def, "name")
        .or_else(|| spell.map(|spell| spell.name.to_owned()))
        .ok_or_else(|| runtime_error(format!("AddWorldUnitAura: spell {spell_id} has no name")))?;
    let duration = number(state, def, "duration").unwrap_or_default();
    let applications = number(state, def, "stacks").unwrap_or_default() as i32;
    let is_helpful = flag(state, def, "helpful").unwrap_or(false);
    let mine = flag(state, def, "mine").unwrap_or(!is_helpful);
    let dispel_type = text(state, def, "dispel");
    let key = {
        let mut sim = borrow_state_mut(state)?;
        let now = sim.clock_elapsed().as_secs_f64();
        let unit = sim.world_units.unit_mut(&guid).expect("the unit was found");
        let last = unit.auras.last().map_or(0, |aura| aura.aura_instance_id);
        unit.auras.push(AuraInfo {
            name,
            spell_id: spell_id as i32,
            icon: AuraIcon::FileId(icon.unwrap_or_default()),
            duration,
            expiration_time: if duration > 0.0 { now + duration } else { 0.0 },
            applications,
            source_unit: if mine { "player" } else { "" }.to_owned(),
            is_helpful,
            is_raid: false,
            is_nameplate_only: false,
            is_stealable: is_helpful && dispel_type.as_deref() == Some("Magic"),
            can_apply_aura: mine,
            is_from_player_or_player_pet: mine,
            dispel_type,
            aura_instance_id: last + 1,
        });
        unit.key.clone()
    };
    publish_auras(state, &key)?;
    Ok(0)
}

/// The other clients have no data for an arena match here.
#[cfg(not(any(feature = "retail-12-0-5", feature = "client-wowforever")))]
fn set_opponent(_: &mut LuaState, _: &str, _: Option<ArenaOpponent>) -> LuaResult<()> {
    Ok(())
}

// ── A_Admin ──────────────────────────────────────────────────────────────────

pub(crate) fn register_admin(builder: TableBuilder) -> LuaResult<TableBuilder> {
    builder
        .set_function("AddWorldUnit", add)?
        .set_function("RemoveWorldUnit", remove)?
        .set_function("ClearWorldUnits", clear)?
        .set_function("GetWorldUnits", list)?
        .set_function("TargetWorldUnit", target)?
        .set_function("SetWorldUnitHealth", set_health)?
        .set_function("AddWorldUnitAura", add_aura)?
        .set_function("StartWorldUnitCast", casts::start_from_lua)?
        .set_function("StopWorldUnitCast", casts::stop_from_lua)?
        .set_function("SetWorldUnitCasts", casts::set_running)
}

fn text(state: &mut LuaState, table: Val, key: &str) -> Option<String> {
    match table_get(state, table, key) {
        value @ Val::Str(_) => val_to_string(state, value),
        _ => None,
    }
}

fn number(state: &mut LuaState, table: Val, key: &str) -> Option<f64> {
    match table_get(state, table, key) {
        Val::Num(value) => Some(value),
        _ => None,
    }
}

fn flag(state: &mut LuaState, table: Val, key: &str) -> Option<bool> {
    match table_get(state, table, key) {
        Val::Bool(value) => Some(value),
        _ => None,
    }
}

/// The GUID of the unit that the first argument names by token or GUID.
fn unit_argument(state: &LuaState, function: &str) -> LuaResult<String> {
    let unit = String::from_stack(state, 1)?;
    let sim = borrow_state(state)?;
    let guid = existing_guid_for_unit(&sim, &unit).unwrap_or_else(|| unit.clone());
    match sim.world_units.by_guid(&guid) {
        Some(_) => Ok(guid),
        None => Err(runtime_error(format!(
            "{function}: no unit of the world is \"{unit}\""
        ))),
    }
}

/// `A_Admin.AddWorldUnit(def)` returns the GUID. `def` has `name` and, where the default does not
/// fit: `npc` (creature ID), `player`, `hostile`, `level`, `class`, `health`, `healthMax`, `power`,
/// `powerMax`, `powerType`, `classification`, `creatureType`, `reaction`, `token` (`bossN` or
/// `arenaN`), `distance` in yards and `guid`. A unit with an `arenaN` is an opponent of the match,
/// with `spec` as its specialization; without it the spec is not known yet.
fn add(state: &mut LuaState) -> LuaResult<u32> {
    let def = stack_val(state, 1);
    if !matches!(def, Val::Table(_)) {
        return Err(runtime_error("AddWorldUnit: a table is required"));
    }
    let name = text(state, def, "name")
        .ok_or_else(|| runtime_error("AddWorldUnit: the unit needs a name"))?;
    let is_player = flag(state, def, "player").unwrap_or(false);
    let hostile = flag(state, def, "hostile").unwrap_or(true);
    let class_index = number(state, def, "class").map_or(1, |class| class as i32);
    let (power_type, power_name, power_max) =
        super::game_data::non_mana_class_power(class_index).unwrap_or((0, "MANA", 250_000));
    let health_max = number(state, def, "healthMax").map_or(4_000_000, |health| health as i32);
    let power_max = number(state, def, "powerMax").map_or(power_max, |power| power as i32);
    let full_power = if power_type == 1 { 0 } else { power_max };
    let level = number(state, def, "level");
    let level = level.map_or(borrow_state(state)?.player.level, |level| level as i32);
    let mut info = TargetInfo {
        unit_id: String::new(),
        name,
        class_index,
        level,
        health: number(state, def, "health").map_or(health_max, |health| health as i32),
        health_max,
        power: number(state, def, "power").map_or(full_power, |power| power as i32),
        power_max,
        power_type: number(state, def, "powerType").map_or(power_type, |kind| kind as i32),
        power_type_name: power_name.to_owned(),
        is_player,
        is_enemy: hostile,
        has_vehicle_ui: false,
        guid: String::new(),
        classification: text(state, def, "classification").unwrap_or("normal".to_owned()),
        creature_type: text(state, def, "creatureType").unwrap_or("Humanoid".to_owned()),
        reaction: number(state, def, "reaction").map_or(if hostile { 2 } else { 5 }, |r| r as i32),
        interaction: Default::default(),
    };
    let npc = number(state, def, "npc").unwrap_or_default() as u32;
    let token = text(state, def, "token");
    if token
        .as_deref()
        .is_some_and(|token| !is_numbered_token(token))
    {
        return Err(runtime_error(
            "AddWorldUnit: a token is boss1 to boss5 or arena1 to arena5",
        ));
    }
    let opponent = token.clone().filter(|token| token.starts_with("arena"));
    let spec_id = number(state, def, "spec").unwrap_or_default() as u32;
    let guid = text(state, def, "guid");
    let distance = number(state, def, "distance");
    {
        let mut sim = borrow_state_mut(state)?;
        let units = &mut sim.world_units;
        units.added += 1;
        info.unit_id = format!("#{}", units.added);
        info.guid = guid.unwrap_or_else(|| match is_player {
            true => format!("Player-9999-{:08X}", units.added),
            false => format!("Creature-0-0-0-0-{npc}-{:010X}", units.added),
        });
        if units.by_guid(&info.guid).is_some() {
            return Err(runtime_error("AddWorldUnit: this GUID is there already"));
        }
        let group = (units.units.len() / 5) as f64;
        units.units.push(WorldUnit {
            key: info.unit_id.clone(),
            token,
            distance: distance.unwrap_or(NEAREST + GROUP_DEPTH * group),
            target: None,
            cast: None,
            auras: Vec::new(),
            returns_at: None,
            recovers: false,
            leaves: false,
            info: info.clone(),
        });
    }
    if let Some(token) = opponent {
        let guid = info.guid.clone();
        set_opponent(
            state,
            &token,
            Some(ArenaOpponent {
                guid,
                class_index,
                spec_id,
            }),
        )?;
    }
    refresh(state)?;
    let guid = create_string(state, &info.guid);
    state.push(guid);
    Ok(1)
}

fn remove(state: &mut LuaState) -> LuaResult<u32> {
    let guid = unit_argument(state, "RemoveWorldUnit")?;
    remove_units(state, &[guid])?;
    Ok(0)
}

fn clear(state: &mut LuaState) -> LuaResult<u32> {
    let all: Vec<_> = (borrow_state(state)?.world_units.iter())
        .map(|unit| unit.info.guid.clone())
        .collect();
    remove_units(state, &all)?;
    Ok(0)
}

fn remove_units(state: &mut LuaState, guids: &[String]) -> LuaResult<()> {
    let mut opponents = Vec::new();
    for unit in borrow_state_mut(state)?.world_units.units_mut() {
        if guids.contains(&unit.info.guid) {
            unit.leaves = true;
            opponents.extend(
                unit.token
                    .clone()
                    .filter(|token| token.starts_with("arena")),
            );
        }
    }
    refresh(state)?;
    let (had_target, had_focus) = {
        let mut sim = borrow_state_mut(state)?;
        let is_gone = |unit: &TargetInfo| guids.contains(&unit.guid);
        let had_target = sim.current_target.as_ref().is_some_and(is_gone);
        let had_focus = sim.current_focus.as_ref().is_some_and(is_gone);
        if had_target {
            super::globals::targeting_verbs::replace_target(&mut sim, None);
        }
        if had_focus {
            sim.current_focus = None;
        }
        sim.previous_target = sim.previous_target.take().filter(|unit| !is_gone(unit));
        sim.unit_raid_target_icons
            .retain(|guid, _| !guids.contains(guid));
        sim.world_units.units.retain(|unit| !unit.leaves);
        (had_target, had_focus)
    };
    if had_target {
        dispatch_event_now(state, "PLAYER_TARGET_CHANGED", &[])?;
    }
    if had_focus {
        dispatch_event_now(state, "PLAYER_FOCUS_CHANGED", &[])?;
    }
    // The last one first: then the number of opponents and their specs fit together at each event.
    opponents.sort();
    for token in opponents.iter().rev() {
        set_opponent(state, token, None)?;
    }
    Ok(())
}

/// `A_Admin.GetWorldUnits()`: `{ guid, token, hostile }` of each unit, in the order in which they
/// were added. `token` is `bossN` or `arenaN`, if the unit has one.
fn list(state: &mut LuaState) -> LuaResult<u32> {
    let units: Vec<_> = (borrow_state(state)?.world_units.iter())
        .map(|unit| {
            (
                unit.info.guid.clone(),
                unit.token.clone(),
                unit.is_hostile(),
            )
        })
        .collect();
    let list = create_table(state);
    state.push(list);
    let Val::Table(list) = list else { return Ok(1) };
    for (index, (guid, token, hostile)) in units.into_iter().enumerate() {
        let entry = create_table(state);
        table_set_num(state, list, (index + 1) as f64, entry);
        let guid = create_string(state, &guid);
        table_set(state, entry, "guid", guid);
        table_set(state, entry, "hostile", Val::Bool(hostile));
        if let Some(token) = token {
            let token = create_string(state, &token);
            table_set(state, entry, "token", token);
        }
    }
    Ok(1)
}

fn target(state: &mut LuaState) -> LuaResult<u32> {
    let guid = unit_argument(state, "TargetWorldUnit")?;
    let unit = (borrow_state(state)?.world_units.by_guid(&guid)).map(|unit| unit.info.clone());
    super::globals::targeting_verbs::select_target(state, unit)
}

/// `A_Admin.SetWorldUnitHealth(unit, health[, healthMax])`. A unit that this kills stays dead.
fn set_health(state: &mut LuaState) -> LuaResult<u32> {
    let guid = unit_argument(state, "SetWorldUnitHealth")?;
    let health = i32::from_stack(state, 2)?;
    let max = Option::<i32>::from_stack(state, 3)?;
    let (key, max_changed) = {
        let mut sim = borrow_state_mut(state)?;
        let unit = sim.world_units.unit_mut(&guid).expect("the unit was found");
        unit.returns_at = None;
        let key = unit.key.clone();
        let max_changed = max.is_some_and(|max| max != unit.info.health_max);
        update_unit(&mut sim, &guid, |unit| {
            unit.health_max = max.unwrap_or(unit.health_max);
            unit.health = health.clamp(0, unit.health_max);
        });
        (key, max_changed)
    };
    dispatch_health_events(state, &key, max_changed)?;
    refresh(state)?;
    Ok(0)
}
