//! What the damage meter records in the simulator's fights.
//!
//! A simulated fight has no hits of its own. So once per second every member of the group deals,
//! heals and takes an amount that follows from the role and the number of the second: a run with
//! a manual clock repeats exactly. The amounts are INFERRED, they only have to look plausible.
//!
//! Sessions and events follow Blizzard_DamageMeter (12.2.0.71601): session 0 is the overall one,
//! and each change of a type is announced twice, for the session and for the overall one.
//! INFERRED: only a fight against a boss has a name, and the last fight stays the current one.

use super::*;
use crate::lua_api::game_data::CLASS_FILES;
use crate::lua_api::globals::real::unit_roles_assignment::member_role;
use crate::lua_api::globals::state_backed_queries::dispatch_event_now;
use crate::lua_api::globals::unit_misc::party_guid_for_index;
use crate::lua_api::rot_damage::amount;
use crate::lua_api::state::{RACE_DATA, SEEDED_LOCAL_CHARACTER_GUID, SimState, TargetInfo};
use crate::specializations::{SpecInfo, specs_for_class};
use sim_data::cooldown_sets::{COOLDOWN_SETS, Source};

/// `Enum.DamageMeterType`.
mod meter {
    pub const DAMAGE_DONE: i32 = 0;
    pub const DPS: i32 = 1;
    pub const HEALING_DONE: i32 = 2;
    pub const HPS: i32 = 3;
    pub const ABSORBS: i32 = 4;
    pub const INTERRUPTS: i32 = 5;
    pub const DISPELS: i32 = 6;
    pub const DAMAGE_TAKEN: i32 = 7;
    pub const AVOIDABLE_DAMAGE_TAKEN: i32 = 8;
    pub const DEATHS: i32 = 9;
    pub const ENEMY_DAMAGE_TAKEN: i32 = 10;
    pub const ALL: std::ops::RangeInclusive<i32> = DAMAGE_DONE..=ENEMY_DAMAGE_TAKEN;
}

/// `Enum.DamageMeterSourceDisplayType`.
const DISPLAY_NONE: i32 = 0;
const DISPLAY_ALLY: i32 = 1;
const DISPLAY_ENEMY: i32 = 2;

const OVERALL_TYPE: i32 = 0;
const OVERALL_ID: i64 = 0;
const SESSIONS_KEPT: usize = 20;
/// After a jump of the clock no more than this is caught up at once.
const MOST_SECONDS: u32 = 600;

const AUTO_ATTACK: i64 = 6603;
/// What the simulated enemies cast (`world_units::casts`).
const ENEMY_SPELLS: [i64; 4] = [133, 198_590, 116, 5740];
/// By class ID, from 1.
const INTERRUPT_SPELLS: [i64; 13] = [
    6552, 96_231, 147_362, 1766, 15_487, 47_528, 57_994, 2139, 19_647, 116_705, 106_839, 183_752,
    351_338,
];

#[derive(Default)]
pub struct Recorder {
    last_id: i64,
    fight: Option<Fight>,
    /// Seconds of the fights that are over, for the overall session.
    finished: f64,
    /// GUIDs of the members who are dead, so that a death counts once.
    dead: Vec<String>,
    deaths: i64,
}

struct Fight {
    id: i64,
    /// On the clock of `GetTime`.
    started: f64,
    /// Whole seconds that are recorded.
    seconds: u32,
}

impl Recorder {
    /// Length of the overall or the current session, which grows while the fight runs.
    pub(super) fn duration(&self, session_type: i32, now: f64) -> Option<f64> {
        let running = self.fight.as_ref().map(|fight| now - fight.started);
        match session_type {
            OVERALL_TYPE if self.last_id > 0 => Some(self.finished + running.unwrap_or(0.0)),
            CURRENT_SESSION_TYPE => running,
            _ => None,
        }
    }
}

/// Empty for a creature.
fn class_file(class: i32) -> String {
    let index = usize::try_from(class - 1).ok();
    let file = index.and_then(|index| CLASS_FILES.get(index));
    file.map(|file| (*file).to_owned()).unwrap_or_default()
}

/// Somebody who deals or takes damage.
#[derive(Clone)]
struct Fighter {
    guid: String,
    creature_id: Option<i64>,
    name: String,
    /// 0 for a creature.
    class: u32,
    spec: Option<&'static SpecInfo>,
    health: f64,
    is_player: bool,
    classification: String,
    display: i32,
    faction: Option<String>,
}

impl Fighter {
    fn role(&self) -> &'static str {
        self.spec.map_or("DAMAGER", |spec| spec.role)
    }

    fn class_file(&self) -> String {
        class_file(self.class as i32)
    }

    fn key(&self) -> DamageMeterSourceKey {
        DamageMeterSourceKey {
            source_guid: Some(self.guid.clone()),
            source_creature_id: self.creature_id,
        }
    }

    /// The spells of the cooldown manager that belong to the specialization.
    fn spells(&self) -> Vec<i64> {
        let spec = self.spec.map_or(0, |spec| spec.id);
        let sets = COOLDOWN_SETS
            .iter()
            .filter(|set| spec != 0 && set.spec == spec);
        let mut spells: Vec<_> = sets
            .flat_map(|set| set.entries)
            .filter(|entry| entry.category == 0)
            .filter_map(|entry| match entry.source {
                Source::Spell(spell) => Some(i64::from(spell)),
                _ => None,
            })
            .take(4)
            .collect();
        spells.push(AUTO_ATTACK);
        spells
    }
}

/// One amount in one table of the meter.
struct Hit<'a> {
    meter: i32,
    source: &'a Fighter,
    spell: i64,
    /// Whom the row of the spell names.
    unit: Option<&'a Fighter>,
    amount: f64,
    avoidable: bool,
}

/// Once per frame.
pub(crate) fn tick(state: &mut LuaState) -> LuaResult<()> {
    let (started, changed) = record(&mut *borrow_state_mut(state)?);
    if started {
        dispatch_event_now(state, "DAMAGE_METER_CURRENT_SESSION_UPDATED", &[])?;
    }
    let Some(id) = changed else {
        return Ok(());
    };
    for kind in meter::ALL {
        let recorded = borrow_state(state)?
            .damage_meter
            .sessions
            .contains_key(&(id, kind));
        if recorded {
            for session in [OVERALL_ID, id] {
                let payload = [Val::Num(f64::from(kind)), Val::Num(session as f64)];
                dispatch_event_now(state, "DAMAGE_METER_COMBAT_SESSION_UPDATED", &payload)?;
            }
        }
    }
    Ok(())
}

/// `ResetAllCombatSessions`. A fight that goes on is recorded in a new session.
pub(super) fn reset(state: &mut LuaState) -> LuaResult<()> {
    {
        let mut sim = borrow_state_mut(state)?;
        sim.damage_meter.clear_sessions();
        let last_id = sim.fight_record.last_id;
        sim.fight_record = Recorder {
            last_id,
            ..Recorder::default()
        };
    }
    dispatch_event_now(state, "DAMAGE_METER_RESET", &[])
}

/// Whether a fight started, and the session that changed.
fn record(sim: &mut SimState) -> (bool, Option<i64>) {
    let now = sim.clock_elapsed().as_secs_f64();
    if !sim.player.in_combat {
        let ended = sim.fight_record.fight.take();
        return (false, ended.map(|fight| finish(sim, &fight, now)));
    }
    let started = sim.fight_record.fight.is_none();
    if started {
        start(sim, now);
    }
    let Some(fight) = sim.fight_record.fight.as_mut() else {
        return (started, None);
    };
    let due = (now - fight.started) as u32;
    let first = (fight.seconds + 1).max(due.saturating_sub(MOST_SECONDS));
    if due < first {
        return (started, None);
    }
    fight.seconds = due;
    let (id, seconds) = (fight.id, now - fight.started);
    let (own, enemies) = (members(sim), opponents(sim));
    for second in first..=due {
        for hit in hits(&own, &enemies, second) {
            store(&mut sim.damage_meter, id, &hit);
            store(&mut sim.damage_meter, OVERALL_ID, &hit);
        }
    }
    record_deaths(sim, id, seconds);
    settle(sim, id, seconds);
    (started, Some(id))
}

fn start(sim: &mut SimState, now: f64) {
    let record = &mut sim.fight_record;
    record.last_id += 1;
    let id = record.last_id;
    record.fight = Some(Fight {
        id,
        started: now,
        seconds: 0,
    });
    let boss = sim.world_units.hostile().find(|unit| unit.is_boss());
    let name = boss.map(|unit| unit.info.name.clone()).unwrap_or_default();
    let meter = &mut sim.damage_meter;
    meter
        .available_sessions
        .push(DamageMeterAvailableCombatSession {
            session_id: id,
            name,
            duration_seconds: Some(0.0),
        });
    if meter.available_sessions.len() > SESSIONS_KEPT {
        let oldest = meter.available_sessions.remove(0).session_id;
        meter.sessions.retain(|(session, _), _| *session != oldest);
        (meter.source_details).retain(|(session, _, _), _| *session != oldest);
    }
    meter.session_ids_by_type.insert(CURRENT_SESSION_TYPE, id);
    meter.session_ids_by_type.insert(OVERALL_TYPE, OVERALL_ID);
}

fn finish(sim: &mut SimState, fight: &Fight, now: f64) -> i64 {
    let seconds = now - fight.started;
    settle(sim, fight.id, seconds);
    sim.fight_record.finished += seconds;
    fight.id
}

/// The player and the living members of the group.
fn members(sim: &SimState) -> Vec<Fighter> {
    let faction = RACE_DATA
        .get(sim.player.race_index)
        .map(|(_, _, faction)| (*faction).to_owned());
    let in_match = sim.world_units.hostile().any(|unit| unit.info.is_player);
    let display = if in_match { DISPLAY_ALLY } else { DISPLAY_NONE };
    let fighter =
        |guid: String, name: &str, spec: Option<&'static SpecInfo>, class, health: i32| Fighter {
            guid,
            creature_id: None,
            name: name.to_owned(),
            class,
            spec,
            health: f64::from(health.max(1)),
            is_player: false,
            classification: "normal".to_owned(),
            display,
            faction: faction.clone(),
        };
    let mut fighters = Vec::new();
    if sim.player.health > 0 {
        let spec = sim.player_specialization();
        fighters.push(Fighter {
            is_player: true,
            ..fighter(
                SEEDED_LOCAL_CHARACTER_GUID.to_owned(),
                &sim.player.name,
                spec,
                sim.player.class_index as u32,
                sim.player.health_max,
            )
        });
    }
    if sim.party_group_active {
        for (index, member) in sim.party_members.iter().enumerate() {
            if !member.connected || member.dead_since.is_some() || member.health <= 0 {
                continue;
            }
            let class = member.class_index as u32;
            let role = member_role(sim, index);
            let spec = specs_for_class(class).find(|spec| spec.role == role);
            fighters.push(fighter(
                party_guid_for_index(index),
                &member.name,
                spec.or_else(|| specs_for_class(class).next()),
                class,
                member.health_max,
            ));
        }
    }
    fighters
}

/// The enemies around the group, else the target.
fn opponents(sim: &SimState) -> Vec<Fighter> {
    let fighter = |info: &TargetInfo| {
        let class = if info.is_player {
            info.class_index as u32
        } else {
            0
        };
        Fighter {
            guid: info.guid.clone(),
            creature_id: creature_id(&info.guid),
            name: info.name.clone(),
            class,
            spec: specs_for_class(class).next(),
            health: f64::from(info.health_max.max(1)),
            is_player: false,
            classification: info.classification.clone(),
            display: if info.is_player {
                DISPLAY_ENEMY
            } else {
                DISPLAY_NONE
            },
            faction: None,
        }
    };
    let around: Vec<_> = sim
        .world_units
        .hostile()
        .map(|unit| fighter(&unit.info))
        .collect();
    if !around.is_empty() {
        return around;
    }
    let target = sim.current_target.as_ref();
    let target = target.filter(|target| target.is_enemy && target.health > 0);
    target.map(fighter).into_iter().collect()
}

/// `Creature-0-realm-server-zone-ID-spawn`.
fn creature_id(guid: &str) -> Option<i64> {
    let mut parts = guid.split('-');
    matches!(parts.next(), Some("Creature" | "Vehicle"))
        .then(|| parts.nth(4)?.parse().ok())
        .flatten()
}

/// What happens in one second of a fight.
fn hits<'a>(own: &'a [Fighter], enemies: &'a [Fighter], second: u32) -> Vec<Hit<'a>> {
    let mut hits = Vec::new();
    let turn = second as usize;
    for (index, member) in own.iter().enumerate() {
        // Between 0.5 and 1, so that the bars of equal roles differ.
        let skill = 1.0 - 0.05 * (index * 7 % 11) as f64;
        let roll = |share: f64, kind: u64| {
            let number = index as u64 * 8 + kind;
            amount(member.health * share * skill, second.into(), number)
        };
        let spells = member.spells();
        let spell = spells[[0, 1, 0, 2, 1, 0, 3, 4][(turn + index) % 8] % spells.len()];
        let hit = |meter, spell, unit, amount| Hit {
            meter,
            source: member,
            spell,
            unit,
            amount,
            avoidable: meter == meter::AVOIDABLE_DAMAGE_TAKEN,
        };
        let (damage, healing, taken) = match member.role() {
            "TANK" => (0.06, 0.03, 0.08),
            "HEALER" => (0.02, 0.15, 0.03),
            _ => (0.14, 0.005, 0.03),
        };
        // Most attack the first enemy, the boss.
        let enemy = enemies.get(if turn.is_multiple_of(3) {
            (turn + index) % enemies.len().max(1)
        } else {
            0
        });
        let dealt = roll(damage, 0);
        hits.push(hit(meter::DAMAGE_DONE, spell, None, dealt));
        if let Some(enemy) = enemy {
            hits.push(Hit {
                meter: meter::ENEMY_DAMAGE_TAKEN,
                source: enemy,
                spell: 0,
                unit: Some(member),
                amount: dealt,
                avoidable: false,
            });
        }
        let healed = roll(healing, 1);
        hits.push(hit(meter::HEALING_DONE, spell, None, healed));
        if member.role() != "DAMAGER" && turn.is_multiple_of(3) {
            hits.push(hit(meter::ABSORBS, spell, None, (healed / 3.0).round()));
        }
        if let Some(enemy) = enemy
            && (member.role() == "TANK" || (turn + index).is_multiple_of(3))
        {
            let spell = ENEMY_SPELLS[(turn / 5 + index) % ENEMY_SPELLS.len()];
            let mut meters = vec![meter::DAMAGE_TAKEN];
            let careless = member.role() != "TANK" && (turn + index * 5).is_multiple_of(21);
            if careless
                && enemies
                    .iter()
                    .any(|enemy| enemy.classification == "worldboss")
            {
                meters.push(meter::AVOIDABLE_DAMAGE_TAKEN);
            }
            let taken = roll(taken, 2);
            hits.extend(
                meters
                    .into_iter()
                    .map(|meter| hit(meter, spell, Some(enemy), taken)),
            );
        }
        let count = own.len().max(1);
        if turn.is_multiple_of(12) && turn / 12 % count == index && !enemies.is_empty() {
            let spell = INTERRUPT_SPELLS.get(member.class.wrapping_sub(1) as usize);
            hits.extend(spell.map(|spell| hit(meter::INTERRUPTS, *spell, None, 1.0)));
        }
        if turn.is_multiple_of(10) && member.role() == "HEALER" {
            let spell = dispel_spell(member.class);
            hits.extend(spell.map(|spell| hit(meter::DISPELS, spell, None, 1.0)));
        }
    }
    // In a match the other side is on the meter as well.
    for (index, enemy) in enemies
        .iter()
        .enumerate()
        .filter(|(_, enemy)| enemy.class != 0)
    {
        let number = 248 + index as u64 % 8;
        let spells = enemy.spells();
        hits.push(Hit {
            meter: meter::DAMAGE_DONE,
            source: enemy,
            spell: spells[(turn + index) % spells.len()],
            unit: None,
            amount: amount(enemy.health * 0.1, second.into(), number),
            avoidable: false,
        });
    }
    hits
}

/// The healers' dispel by class ID.
fn dispel_spell(class: u32) -> Option<i64> {
    Some(match class {
        2 => 4987,
        5 => 527,
        7 => 77_130,
        10 => 115_450,
        11 => 88_423,
        13 => 360_823,
        _ => return None,
    })
}

fn store(input: &mut DamageMeterInput, session: i64, hit: &Hit) {
    let rows = &mut input
        .sessions
        .entry((session, hit.meter))
        .or_default()
        .combat_sources;
    let row = match rows
        .iter()
        .position(|row| row.source_guid.as_ref() == Some(&hit.source.guid))
    {
        Some(row) => row,
        None => {
            rows.push(source_row(hit.source));
            rows.len() - 1
        }
    };
    rows[row].total_amount += hit.amount;
    let key = (session, hit.meter, hit.source.key());
    let spells = &mut input.source_details.entry(key).or_default().combat_spells;
    let unit = hit.unit.map_or("", |unit| unit.name.as_str());
    let same = |row: &DamageMeterCombatSpell| {
        row.spell_id == hit.spell && row.combat_spell_details.unit_name == unit
    };
    let row = match spells.iter().position(same) {
        Some(row) => row,
        None => {
            spells.push(spell_row(hit));
            spells.len() - 1
        }
    };
    spells[row].total_amount += hit.amount;
    spells[row].combat_spell_details.amount += hit.amount;
}

fn source_row(source: &Fighter) -> DamageMeterCombatSource {
    DamageMeterCombatSource {
        source_guid: Some(source.guid.clone()),
        source_creature_id: source.creature_id,
        name: source.name.clone(),
        class_filename: source.class_file(),
        spec_icon_id: source.spec.map_or(0, |spec| spec.icon_file_data_id.into()),
        total_amount: 0.0,
        amount_per_second: 0.0,
        is_local_player: source.is_player,
        death_recap_id: 0,
        death_time_seconds: 0.0,
        classification: source.classification.clone(),
        source_display_type: source.display,
        faction_group: source.faction.clone(),
    }
}

fn spell_row(hit: &Hit) -> DamageMeterCombatSpell {
    let unit = hit.unit;
    DamageMeterCombatSpell {
        spell_id: hit.spell,
        total_amount: 0.0,
        amount_per_second: 0.0,
        creature_name: String::new(),
        overkill_amount: 0.0,
        is_avoidable: hit.avoidable,
        is_deadly: false,
        combat_spell_details: DamageMeterCombatSpellUnitDetails {
            unit_name: unit.map(|unit| unit.name.clone()).unwrap_or_default(),
            unit_class_filename: unit.map(Fighter::class_file).unwrap_or_default(),
            classification: unit
                .map(|unit| unit.classification.clone())
                .unwrap_or_default(),
            is_pet: false,
            is_mob: unit.is_some_and(|unit| unit.class == 0),
            amount: 0.0,
            spec_icon_id: unit
                .and_then(|unit| unit.spec)
                .map_or(0, |spec| spec.icon_file_data_id.into()),
        },
    }
}

/// Every death is a row of its own. Blizzard's meter shows no time for one in the overall
/// session (`deathTimeSeconds` is -1 there).
fn record_deaths(sim: &mut SimState, session: i64, seconds: f64) {
    let mut dead = Vec::new();
    if sim.player.health <= 0 {
        dead.push((SEEDED_LOCAL_CHARACTER_GUID.to_owned(), None));
    }
    if sim.party_group_active {
        let members = sim.party_members.iter().enumerate();
        dead.extend(
            members
                .filter(|(_, member)| member.dead_since.is_some())
                .map(|(index, _)| (party_guid_for_index(index), Some(index))),
        );
    }
    let guids = dead.iter().map(|(guid, _)| guid.clone()).collect();
    let known = std::mem::replace(&mut sim.fight_record.dead, guids);
    for (guid, member) in dead {
        if known.contains(&guid) {
            continue;
        }
        sim.fight_record.deaths += 1;
        let (name, class) = match member.map(|index| &sim.party_members[index]) {
            Some(member) => (member.name.clone(), member.class_index),
            None => (sim.player.name.clone(), sim.player.class_index),
        };
        let row = DamageMeterCombatSource {
            source_guid: Some(guid),
            source_creature_id: None,
            name,
            class_filename: class_file(class),
            spec_icon_id: 0,
            total_amount: 1.0,
            amount_per_second: 0.0,
            is_local_player: member.is_none(),
            death_recap_id: sim.fight_record.deaths,
            death_time_seconds: seconds,
            classification: "normal".to_owned(),
            source_display_type: DISPLAY_NONE,
            faction_group: None,
        };
        let sessions = &mut sim.damage_meter.sessions;
        let overall = DamageMeterCombatSource {
            death_time_seconds: -1.0,
            ..row.clone()
        };
        for (id, row) in [(session, row), (OVERALL_ID, overall)] {
            let session = sessions.entry((id, meter::DEATHS)).or_default();
            session.combat_sources.push(row);
        }
    }
}

/// Totals, order and the amounts per second of both sessions.
fn settle(sim: &mut SimState, id: i64, seconds: f64) {
    let overall = sim.fight_record.finished + seconds;
    let input = &mut sim.damage_meter;
    let listed = input
        .available_sessions
        .iter_mut()
        .find(|entry| entry.session_id == id);
    if let Some(entry) = listed {
        entry.duration_seconds = Some(seconds);
    }
    for (session, seconds) in [(id, seconds), (OVERALL_ID, overall)] {
        for kind in meter::ALL {
            settle_session(input, session, kind, seconds.max(1.0));
        }
        for (total, per_second) in [
            (meter::DAMAGE_DONE, meter::DPS),
            (meter::HEALING_DONE, meter::HPS),
        ] {
            copy_table(input, session, total, per_second);
        }
    }
}

fn settle_session(input: &mut DamageMeterInput, session: i64, kind: i32, seconds: f64) {
    let Some(table) = input.sessions.get_mut(&(session, kind)) else {
        return;
    };
    table.duration_seconds = Some(seconds);
    if kind != meter::DEATHS {
        for row in &mut table.combat_sources {
            row.amount_per_second = row.total_amount / seconds;
        }
        (table.combat_sources).sort_by(|a, b| b.total_amount.total_cmp(&a.total_amount));
    }
    let amounts = || table.combat_sources.iter().map(|row| row.total_amount);
    table.max_amount = amounts().fold(0.0, f64::max);
    table.total_amount = amounts().sum();
    let details = (input.source_details.iter_mut())
        .filter(|((id, meter, _), _)| *id == session && *meter == kind);
    for (_, details) in details {
        for row in &mut details.combat_spells {
            row.amount_per_second = row.total_amount / seconds;
        }
        (details.combat_spells).sort_by(|a, b| b.total_amount.total_cmp(&a.total_amount));
        let amounts = || details.combat_spells.iter().map(|row| row.total_amount);
        details.max_amount = amounts().fold(0.0, f64::max);
        details.total_amount = amounts().sum();
    }
}

/// The tables per second have the same rows; the window shows their other number first.
fn copy_table(input: &mut DamageMeterInput, session: i64, from: i32, to: i32) {
    if let Some(table) = input.sessions.get(&(session, from)).cloned() {
        input.sessions.insert((session, to), table);
    }
    let details: Vec<_> = (input.source_details.iter())
        .filter(|((id, kind, _), _)| *id == session && *kind == from)
        .map(|((_, _, key), details)| (key.clone(), details.clone()))
        .collect();
    for (key, details) in details {
        input.source_details.insert((session, to, key), details);
    }
}
