//! `A_Admin.SetRaidSize`: a raid group of 2 to 40 players, the same one in every run.
//!
//! Row 1 of the roster is the player. The other rows come from `ROSTER`, whose every prefix has a
//! sensible mix of roles: one healer in each subgroup and one tank in each of the first two.

use super::globals::real::unit_roles::publish_group;
use super::globals::state_backed_queries::dispatch_event_now;
use super::globals::unit_api::{is_raid_group, member_unit_token, supplied_target_guid};
use super::globals::unit_misc::party_guid_for_index;
use super::methods::{borrow_state, borrow_state_mut, create_string, val_to_string};
use super::state::{AuraIcon, AuraInfo, PartyMember, RACE_DATA, SimState};
use crate::lua_bridge::{FromStack, stack_val};
use rilua::vm::state::LuaState;
use rilua::{LuaResult, Val, runtime_error};
use std::collections::BTreeSet;

const MIN_SIZE: usize = 2;
const MAX_SIZE: usize = 40;
/// The player leads the raid; these members are its assistants.
const ASSISTANT_ROWS: [usize; 2] = [3, 6];
const DEAD_ROW: usize = 17;
const OFFLINE_ROW: usize = 19;
const OUT_OF_RANGE_ROWS: [usize; 4] = [9, 16, 25, 34];

#[cfg(feature = "unit-role-assignment")]
pub(crate) type AssignedRoles = std::collections::HashMap<
    String,
    Option<super::globals::real::unit_roles_assignment::UnitRole>,
>;

/// What the simulated group knows beyond its members' own records.
#[derive(Default)]
pub(crate) struct RaidState {
    /// Indices into `party_members`.
    pub(crate) out_of_range: BTreeSet<usize>,
    /// The members before `SetRaidSize`; `SetPartySize` and leaving the raid bring them back.
    party_before: Option<Vec<PartyMember>>,
    /// The roles that were assigned to them with `UnitSetRole`.
    #[cfg(feature = "unit-role-assignment")]
    roles_before: AssignedRoles,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Role {
    Tank,
    Healer,
    Damage,
}

/// Name, class index, role, power type, and race index for an Alliance and a Horde player.
type RosterRow = (&'static str, i32, Role, i32, usize, usize);

use Role::{Damage as D, Healer as H, Tank as T};
const MANA: i32 = 0;
const RAGE: i32 = 1;
const FOCUS: i32 = 2;
const ENERGY: i32 = 3;
const RUNIC: i32 = 6;
const LUNAR: i32 = 8;
const MAELSTROM: i32 = 11;
const INSANITY: i32 = 13;
const FURY: i32 = 17;

const ROSTER: [RosterRow; MAX_SIZE - 1] = [
    ("Brannoc", 1, T, RAGE, 2, 1),
    ("Elunaria", 5, H, MANA, 3, 8),
    ("Fizzwick", 8, D, MANA, 6, 11),
    ("Torvald", 3, D, FOCUS, 2, 7),
    ("Kaelith", 12, T, FURY, 3, 8),
    ("Maelis", 7, H, MANA, 9, 5),
    ("Shadrin", 4, D, ENERGY, 0, 4),
    ("Vexara", 9, D, MANA, 0, 4),
    ("Rowanna", 11, D, LUNAR, 10, 5),
    ("Aurelius", 2, D, MANA, 0, 8),
    ("Zephyrine", 13, D, MANA, 13, 13),
    ("Lumenar", 2, H, MANA, 9, 5),
    ("Grimtok", 6, D, RUNIC, 2, 1),
    ("Yunlei", 10, D, ENERGY, 12, 12),
    ("Pyrelle", 8, D, MANA, 0, 4),
    ("Odrik", 1, D, RAGE, 14, 1),
    ("Verdania", 11, H, MANA, 3, 7),
    ("Stormhild", 7, D, MAELSTROM, 2, 7),
    ("Nyxandra", 12, D, FURY, 3, 8),
    ("Corvane", 5, D, INSANITY, 10, 4),
    ("Hawkwin", 3, D, FOCUS, 0, 5),
    ("Mistwei", 10, H, MANA, 12, 12),
    ("Selwyn", 4, D, ENERGY, 6, 11),
    ("Malgrim", 9, D, MANA, 2, 1),
    ("Embrix", 13, D, MANA, 13, 13),
    ("Durnan", 6, D, RUNIC, 0, 7),
    ("Chronessa", 13, H, MANA, 13, 13),
    ("Thistle", 11, D, ENERGY, 10, 7),
    ("Ravik", 1, D, RAGE, 0, 1),
    ("Icelyn", 8, D, MANA, 6, 8),
    ("Quillon", 3, D, FOCUS, 3, 11),
    ("Benedra", 5, H, MANA, 0, 4),
    ("Sorcha", 9, D, MANA, 6, 4),
    ("Baldwin", 2, D, MANA, 2, 8),
    ("Whisper", 4, D, ENERGY, 3, 8),
    ("Kaiwen", 10, D, ENERGY, 12, 12),
    ("Tidewyn", 7, H, MANA, 9, 5),
    ("Azhara", 12, D, FURY, 3, 8),
    ("Fennick", 8, D, MANA, 6, 7),
];
/// Takes the place of the first member with the player's own role, so that a player who tanks or
/// heals does not add a third tank or a seventh healer.
const REPLACEMENT: RosterRow = ("Osric", 1, D, RAGE, 0, 1);

/// `A_Admin.SetRaidSize(total)`: `total` counts the player. 0 leaves the raid.
pub(crate) fn set_raid_size(state: &mut LuaState) -> LuaResult<u32> {
    let total = i32::from_stack(state, 1)?;
    let size = usize::try_from(total).unwrap_or(1);
    if size != 0 && !(MIN_SIZE..=MAX_SIZE).contains(&size) {
        return Err(runtime_error(format!(
            "A_Admin.SetRaidSize: expected 0 or {MIN_SIZE} to {MAX_SIZE} players, got {total}"
        )));
    }
    if size == 0 {
        let mut sim = borrow_state_mut(state)?;
        leave_raid(&mut sim);
        forget_roles(&mut sim);
    } else {
        let player_role = player_role(state);
        fill_raid(&mut *borrow_state_mut(state)?, size - 1, player_role);
    }
    publish_group(state)?;
    Ok(0)
}

fn player_role(state: &LuaState) -> Role {
    match super::globals::real::specialization_legacy::active_player_spec(state)
        .map(|spec| spec.role)
    {
        Some("TANK") => Role::Tank,
        Some("HEALER") => Role::Healer,
        _ => Role::Damage,
    }
}

fn fill_raid(sim: &mut SimState, others: usize, player_role: Role) {
    if sim.raid.party_before.is_none() {
        sim.raid.party_before = Some(std::mem::take(&mut sim.party_members));
        keep_roles(sim);
        forget_members(sim, 0);
        sim.party_leader_index = None;
    }
    sim.party_group_active = true;
    set_raid_flag(sim, Some(true));
    let present = sim.party_members.len();
    if others < present {
        sim.party_members.truncate(others);
        forget_members(sim, others);
        return;
    }
    let replaced = ROSTER
        .iter()
        .position(|row| player_role != Role::Damage && row.2 == player_role);
    for index in present..others {
        let row = if Some(index) == replaced {
            REPLACEMENT
        } else {
            ROSTER[index]
        };
        add_member(sim, index, row);
    }
    // On Retail the player has the automatic role, which follows the specialization.
    if !cfg!(any(feature = "client-retail", feature = "client-ptr")) {
        set_role(sim, super::state::SEEDED_LOCAL_CHARACTER_GUID, player_role);
    }
}

fn add_member(sim: &mut SimState, index: usize, row: RosterRow) {
    let roster_row = index + 2;
    let mut member = build_member(sim, index, row);
    if roster_row == DEAD_ROW {
        member.health = 0;
        member.power = 0;
        member.dead_since = Some(sim.clock_now());
        member.buffs.clear();
        member.debuffs.clear();
    }
    member.connected = roster_row != OFFLINE_ROW;
    if OUT_OF_RANGE_ROWS.contains(&roster_row) || !member.connected {
        sim.raid.out_of_range.insert(index);
    }
    if ASSISTANT_ROWS.contains(&roster_row) {
        add_assistant(sim, &member.name);
    }
    sim.party_members.push(member);
    set_role(sim, &party_guid_for_index(index), row.2);
}

fn build_member(sim: &SimState, index: usize, row: RosterRow) -> PartyMember {
    let (name, class_index, role, power_type, alliance, horde) = row;
    let is_horde = RACE_DATA
        .get(sim.player.race_index)
        .is_some_and(|(_, _, faction)| *faction == "Horde");
    let health_max = member_health(sim.player.health_max, role, index);
    let power_max = match power_type {
        MANA => 100_000,
        RUNIC => 125,
        FURY => 120,
        _ => 100,
    };
    let (buffs, debuffs) = member_auras(sim, index);
    PartyMember {
        raid_subgroup: None,
        map_position: None,
        faction_group: None,
        #[cfg(feature = "retail-12-1-5")]
        pvp: None,
        name: name.to_owned(),
        name_cached: true,
        connected: true,
        race_index: Some(if is_horde { horde } else { alliance }),
        class_index,
        level: sim.player.level,
        // A few members are hurt, so that health bars differ.
        health: match index % 7 {
            3 => health_max / 100 * 62,
            5 => health_max / 100 * 85,
            _ => health_max,
        },
        health_max,
        power: match power_type {
            MANA => power_max / 100 * (100 - (index as i32 * 7) % 45),
            _ => (index as i32 * 13) % power_max,
        },
        power_max,
        power_type,
        power_type_name: power_token(power_type).to_owned(),
        is_leader: false,
        dead_since: None,
        buffs,
        debuffs,
    }
}

/// Tanks have about 1.6 times the player's health; the others differ by a few percent.
fn member_health(player_max: i32, role: Role, index: usize) -> i32 {
    let base = f64::from(if player_max > 0 { player_max } else { 100_000 });
    let share = match role {
        Role::Tank => 1.6,
        Role::Healer => 0.94,
        Role::Damage => 0.96,
    };
    (base * (share + (index % 5) as f64 * 0.02)).round() as i32
}

fn power_token(power_type: i32) -> &'static str {
    match power_type {
        RAGE => "RAGE",
        FOCUS => "FOCUS",
        ENERGY => "ENERGY",
        RUNIC => "RUNIC_POWER",
        LUNAR => "LUNAR_POWER",
        MAELSTROM => "MAELSTROM",
        INSANITY => "INSANITY",
        FURY => "FURY",
        _ => "MANA",
    }
}

fn member_auras(sim: &SimState, index: usize) -> (Vec<AuraInfo>, Vec<AuraInfo>) {
    let now = sim.clock_elapsed().as_secs_f64();
    let aura = |slot: i32, name: &str, spell_id: i32, icon: i32, duration: f64, source: &str| {
        let helpful = source != "target";
        AuraInfo {
            name: name.to_owned(),
            spell_id,
            icon: AuraIcon::FileId(icon),
            duration,
            expiration_time: now + duration,
            applications: 0,
            source_unit: source.to_owned(),
            is_helpful: helpful,
            is_raid: helpful,
            is_nameplate_only: false,
            is_stealable: false,
            can_apply_aura: false,
            is_from_player_or_player_pet: false,
            dispel_type: (!helpful).then(|| "Magic".to_owned()),
            aura_instance_id: 10_000 + index as i32 * 10 + slot,
        }
    };
    let mut buffs = vec![
        aura(0, "Power Word: Fortitude", 21562, 135987, 3600.0, "raid3"),
        aura(1, "Mark of the Wild", 1126, 136078, 3600.0, "raid10"),
    ];
    if index % 6 == 1 {
        buffs.push(aura(2, "Renew", 139, 135953, 600.0, "raid3"));
    }
    let debuffs = if index % 8 == 2 {
        vec![aura(3, "Shadow Word: Pain", 589, 136207, 600.0, "target")]
    } else {
        Vec::new()
    };
    (buffs, debuffs)
}

fn leave_raid(sim: &mut SimState) {
    if let Some(members) = sim.raid.party_before.take() {
        forget_members(sim, 0);
        sim.party_members = members;
        restore_roles(sim);
    }
    sim.party_group_active = false;
    set_raid_flag(sim, None);
    sim.player_raid_subgroup = None;
    sim.party_leader_index = None;
}

/// `SetPartySize` ends a raid of `SetRaidSize` and starts from the members before it.
pub(crate) fn return_to_party(sim: &mut SimState) {
    if sim.raid.party_before.is_some() {
        leave_raid(sim);
    }
}

/// Drop what is stored per member for every member from this index on; 0 stands for the whole group.
pub(crate) fn forget_members(sim: &mut SimState, from: usize) {
    for index in from..MAX_SIZE {
        let guid = party_guid_for_index(index);
        sim.raid.out_of_range.remove(&index);
        forget_role(sim, &guid);
        sim.unit_target_guids.remove(&format!("raid{}", index + 2));
    }
    if from == 0 {
        forget_role(sim, super::state::SEEDED_LOCAL_CHARACTER_GUID);
    }
    forget_absent_assistants(sim);
    if sim.party_leader_index.is_some_and(|leader| leader >= from) {
        sim.party_leader_index = None;
    }
}

fn set_raid_flag(sim: &mut SimState, raid: Option<bool>) {
    sim.party_is_raid = raid;
}

#[cfg(feature = "unit-role-assignment")]
fn set_role(sim: &mut SimState, guid: &str, role: Role) {
    use super::globals::real::unit_roles_assignment::UnitRole;
    let role = match role {
        Role::Tank => UnitRole::Tank,
        Role::Healer => UnitRole::Healer,
        Role::Damage => UnitRole::Damage,
    };
    sim.unit_roles.insert(guid.to_owned(), Some(role));
}

#[cfg(feature = "unit-role-assignment")]
fn forget_role(sim: &mut SimState, guid: &str) {
    sim.unit_roles.remove(guid);
}

#[cfg(feature = "unit-role-assignment")]
fn keep_roles(sim: &mut SimState) {
    sim.raid.roles_before = std::mem::take(&mut sim.unit_roles);
}

#[cfg(feature = "unit-role-assignment")]
fn restore_roles(sim: &mut SimState) {
    sim.unit_roles = std::mem::take(&mut sim.raid.roles_before);
}

/// A player alone has no role.
#[cfg(feature = "unit-role-assignment")]
pub(crate) fn forget_roles(sim: &mut SimState) {
    sim.unit_roles.clear();
}

#[cfg(not(feature = "unit-role-assignment"))]
fn keep_roles(_: &mut SimState) {}

#[cfg(not(feature = "unit-role-assignment"))]
fn restore_roles(_: &mut SimState) {}

#[cfg(not(feature = "unit-role-assignment"))]
pub(crate) fn forget_roles(_: &mut SimState) {}

#[cfg(not(feature = "unit-role-assignment"))]
fn set_role(_: &mut SimState, _: &str, _: Role) {}

#[cfg(not(feature = "unit-role-assignment"))]
fn forget_role(_: &mut SimState, _: &str) {}

#[cfg(any(feature = "retail-12-0-7", feature = "client-wrath"))]
fn add_assistant(sim: &mut SimState, name: &str) {
    sim.party_assistants.insert(name.to_owned());
}

#[cfg(any(feature = "retail-12-0-7", feature = "client-wrath"))]
fn forget_absent_assistants(sim: &mut SimState) {
    let (player, members) = (&sim.player.name, &sim.party_members);
    sim.party_assistants
        .retain(|name| name == player || members.iter().any(|member| member.name == *name));
}

#[cfg(not(any(feature = "retail-12-0-7", feature = "client-wrath")))]
fn add_assistant(_: &mut SimState, _: &str) {}

#[cfg(not(any(feature = "retail-12-0-7", feature = "client-wrath")))]
fn forget_absent_assistants(_: &mut SimState) {}

/// Remove one member and move what is stored by index for the members after it.
pub(crate) fn remove_member_records(sim: &mut SimState, removed: usize) {
    sim.raid.out_of_range = std::mem::take(&mut sim.raid.out_of_range)
        .into_iter()
        .filter(|index| *index != removed)
        .map(|index| if index > removed { index - 1 } else { index })
        .collect();
    #[cfg(feature = "unit-role-assignment")]
    for index in removed..MAX_SIZE {
        match sim.unit_roles.remove(&party_guid_for_index(index + 1)) {
            Some(role) => sim.unit_roles.insert(party_guid_for_index(index), role),
            None => sim.unit_roles.remove(&party_guid_for_index(index)),
        };
    }
}

/// `A_Admin.SetPartyMemberInRange(index, inRange)`: the index `partyN` has in a party, and
/// `raidN` minus one in a raid.
pub(crate) fn set_member_in_range(state: &mut LuaState) -> LuaResult<u32> {
    let index = i32::from_stack(state, 1)?;
    let in_range = bool::from_stack(state, 2)?;
    let unit = {
        let mut sim = borrow_state_mut(state)?;
        let Some(index) = usize::try_from(index)
            .ok()
            .and_then(|index| index.checked_sub(1))
            .filter(|index| sim.party_group_active && *index < sim.party_members.len())
        else {
            return Ok(0);
        };
        let changed = if in_range {
            sim.raid.out_of_range.remove(&index)
        } else {
            sim.raid.out_of_range.insert(index)
        };
        if !changed {
            return Ok(0);
        }
        member_unit_token(&sim, index)
    };
    let unit = create_string(state, &unit);
    dispatch_event_now(state, "UNIT_IN_RANGE_UPDATE", &[unit, Val::Bool(in_range)])?;
    Ok(0)
}

/// `A_Admin.SetUnitTarget(unit, target)`: what `<unit>target` names; nil clears it.
pub(crate) fn set_unit_target(state: &mut LuaState) -> LuaResult<u32> {
    let unit = String::from_stack(state, 1)?.to_ascii_lowercase();
    let target = match stack_val(state, 2) {
        Val::Nil => None,
        value => val_to_string(state, value).map(|target| target.to_ascii_lowercase()),
    };
    let changed = {
        let mut sim = borrow_state_mut(state)?;
        let guid = target
            .and_then(|target| super::globals::unit_misc::existing_guid_for_unit(&sim, &target));
        let changed = supplied_target_guid(&sim, &unit) != guid.as_ref();
        for token in super::globals::unit_api::group_unit_tokens(&sim, &unit) {
            sim.unit_target_guids.remove(&token);
        }
        if let Some(guid) = guid {
            sim.unit_target_guids.insert(unit.clone(), guid);
        }
        changed
    };
    if changed {
        let unit = create_string(state, &unit);
        dispatch_event_now(state, "UNIT_TARGET", &[unit])?;
    }
    Ok(0)
}

/// The client sends a unit event once for each token of the unit. Returns the arguments of these
/// events.
pub(crate) fn unit_event_arguments(
    state: &mut LuaState,
    event: &str,
    args: &[Val],
) -> Vec<Vec<Val>> {
    let Some(tokens) = event_tokens(state, event, args) else {
        return vec![args.to_vec()];
    };
    tokens
        .iter()
        .map(|token| {
            let mut args = args.to_vec();
            args[0] = create_string(state, token);
            // Keep the string alive until the caller restores the stack.
            state.push(args[0]);
            args
        })
        .collect()
}

/// `None` if the event goes out as it is.
fn event_tokens(state: &LuaState, event: &str, args: &[Val]) -> Option<Vec<String>> {
    if !event.starts_with("UNIT_") {
        return None;
    }
    let sim = borrow_state(state).ok()?;
    let unit = val_to_string(state, *args.first()?)?;
    if cfg!(feature = "retail-12-2-0") || unit.starts_with('#') {
        super::globals::unit_api::unit_tokens(&sim, &unit)
    } else {
        is_raid_group(&sim).then(|| super::globals::unit_api::group_unit_tokens(&sim, &unit))
    }
}
