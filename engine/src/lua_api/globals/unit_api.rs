//! Minimal unit helpers still referenced outside the deleted mlua module.

use crate::lua_api::game_data::{CastTargetSnapshot, CastingState};
use crate::lua_api::state::{SEEDED_LOCAL_CHARACTER_GUID, SimState};
use crate::lua_api::world_units::{WorldUnit, member_index};
use sim_input::TargetInfo;

pub fn parse_party_index(unit: &str) -> Option<usize> {
    let suffix = unit.strip_prefix("party")?;
    let index: usize = suffix.parse().ok()?;
    index.checked_sub(1)
}

pub(crate) fn parse_raid_index(unit: &str) -> Option<usize> {
    let index: usize = unit.strip_prefix("raid")?.parse().ok()?;
    index.checked_sub(1)
}

pub(crate) fn is_raid_group(sim: &SimState) -> bool {
    #[cfg(any(
        feature = "retail-12-1-5",
        feature = "client-wowforever",
        feature = "client-wrath"
    ))]
    let is_raid = sim.party_is_raid.unwrap_or(sim.party_members.len() >= 6);
    #[cfg(not(any(
        feature = "retail-12-1-5",
        feature = "client-wowforever",
        feature = "client-wrath"
    )))]
    let is_raid = sim.party_members.len() >= 6;
    sim.party_group_active && is_raid
}

/// Static texts, so that an alias can resolve to a borrowed token.
const UNIT_TOKENS: [&str; 47] = [
    "player", "target", "focus", "party1", "party2", "party3", "party4", "raid1", "raid2", "raid3",
    "raid4", "raid5", "raid6", "raid7", "raid8", "raid9", "raid10", "raid11", "raid12", "raid13",
    "raid14", "raid15", "raid16", "raid17", "raid18", "raid19", "raid20", "raid21", "raid22",
    "raid23", "raid24", "raid25", "raid26", "raid27", "raid28", "raid29", "raid30", "raid31",
    "raid32", "raid33", "raid34", "raid35", "raid36", "raid37", "raid38", "raid39", "raid40",
];
const RAID_SUBGROUP_SIZE: usize = 5;

/// Subgroup (1 to 8) of a `GetRaidRosterInfo` row. Row 1 is the player; without an assigned
/// subgroup the rows fill the groups in order.
pub(crate) fn raid_row_subgroup(sim: &SimState, row: usize) -> Option<u8> {
    if row == 1 {
        return Some(sim.player_raid_subgroup.unwrap_or(1));
    }
    let member = sim.party_members.get(row.checked_sub(2)?)?;
    let default = ((row - 1) / RAID_SUBGROUP_SIZE + 1) as u8;
    Some(member.raid_subgroup.unwrap_or(default))
}

/// Indices of the members whom `party1`..`party4` name in a raid: the player's own subgroup.
pub(crate) fn own_subgroup(sim: &SimState) -> impl Iterator<Item = usize> + '_ {
    let own = raid_row_subgroup(sim, 1);
    (0..sim.party_members.len())
        .filter(move |index| raid_row_subgroup(sim, index + 2) == own)
        .take(RAID_SUBGROUP_SIZE - 1)
}

pub(crate) fn active_group_member_index(sim: &SimState, unit: &str) -> Option<usize> {
    if !sim.party_group_active {
        return None;
    }
    let raid = is_raid_group(sim);
    let index = match parse_party_index(unit) {
        Some(index) if raid => return own_subgroup(sim).nth(index),
        Some(index) => index,
        // INFERRED roster order: the player is row 1; modeled peers follow.
        None if raid => parse_raid_index(unit)?.checked_sub(1)?,
        None => return None,
    };
    (index < sim.party_members.len()).then_some(index)
}

/// Gap: a pet without a supplied name has the name of the player.
pub(crate) fn pet_name(sim: &SimState) -> String {
    sim.pet.name.as_ref().unwrap_or(&sim.player.name).clone()
}

/// The token that always names this member: `raidN` in a raid, else `partyN`.
pub(crate) fn member_unit_token(sim: &SimState, index: usize) -> String {
    if is_raid_group(sim) {
        format!("raid{}", index + 2)
    } else {
        format!("party{}", index + 1)
    }
}

/// Every group token of a unit in a raid, the lasting one first: a member of the player's
/// subgroup is `raidN` and `partyN`, and the player is also `raid1`.
pub(crate) fn group_unit_tokens(sim: &SimState, unit: &str) -> Vec<String> {
    if !is_raid_group(sim) {
        return vec![unit.to_owned()];
    }
    if unit == "player" || parse_raid_index(unit) == Some(0) {
        return vec!["player".to_owned(), "raid1".to_owned()];
    }
    let Some(index) = active_group_member_index(sim, unit) else {
        return vec![unit.to_owned()];
    };
    let party = own_subgroup(sim)
        .position(|member| member == index)
        .map(|slot| format!("party{}", slot + 1));
    std::iter::once(member_unit_token(sim, index))
        .chain(party)
        .collect()
}

/// The token that the simulator state describes, for one that names another: the unit under the
/// pointer, the player's raid row in the order of GetRaidRosterInfo, the unit of a nameplate, an
/// encounter or an arena match, and `<unit>target`.
pub(crate) fn canonical_unit<'a>(sim: &'a SimState, unit: &'a str) -> &'a str {
    let unit = resolve_mouseover(sim, unit);
    match unit.strip_suffix("target") {
        Some(base) if !base.is_empty() => target_token(sim, base).unwrap_or(unit),
        _ => named_token(sim, unit),
    }
}

fn named_token<'a>(sim: &'a SimState, unit: &'a str) -> &'a str {
    (sim.world_units.guid_of_token(unit))
        .and_then(|guid| guid_token(sim, guid))
        .unwrap_or_else(|| canonical_group_unit(sim, unit))
}

/// The token that the unit functions resolve themselves: of the player, a group member, the
/// target, the focus or, without any of these, the simulator's own name of a unit of the world.
fn guid_token<'a>(sim: &'a SimState, guid: &str) -> Option<&'a str> {
    if guid == SEEDED_LOCAL_CHARACTER_GUID {
        return Some("player");
    }
    if let Some(index) = member_index(sim, guid) {
        let token = member_unit_token(sim, index);
        return UNIT_TOKENS.into_iter().find(|known| *known == token);
    }
    selected_tokens(sim, guid)
        .next()
        .or_else(|| sim.world_units.by_guid(guid).map(WorldUnit::key))
}

fn selected_tokens(sim: &SimState, guid: &str) -> impl Iterator<Item = &'static str> {
    let is_unit = |unit: &Option<TargetInfo>| unit.as_ref().is_some_and(|unit| unit.guid == guid);
    let target = is_unit(&sim.current_target).then_some("target");
    let focus = is_unit(&sim.current_focus).then_some("focus");
    target.into_iter().chain(focus)
}

/// What is known of a unit outside of the player's group.
pub(crate) fn unit_record<'a>(sim: &'a SimState, unit: &str) -> Option<&'a TargetInfo> {
    match canonical_unit(sim, unit) {
        "target" => sim.current_target.as_ref(),
        "focus" => sim.current_focus.as_ref(),
        key => sim.world_units.by_key(key).map(|unit| &unit.info),
    }
}

/// The unit of the world behind a token.
pub(crate) fn world_unit<'a>(sim: &'a SimState, unit: &str) -> Option<&'a WorldUnit> {
    if sim.world_units.is_empty() {
        return None;
    }
    sim.world_units.by_guid(&unit_record(sim, unit)?.guid)
}

/// What a unit casts or channels, and whether it can be interrupted. Modelled for the player and
/// for the units of the world.
pub(crate) fn unit_cast<'a>(
    sim: &'a SimState,
    unit: &str,
    channel: bool,
) -> Option<(&'a CastingState, bool)> {
    if canonical_unit(sim, unit) == "player" {
        let cast = if channel {
            &sim.channeling
        } else {
            &sim.casting
        };
        let cast = cast.as_ref()?;
        // Auto attack is kept as a cast without an end, which the client does not show.
        let hidden = cfg!(feature = "retail-12-2-0") && !cast.end_time().is_finite();
        return (!hidden).then_some((cast, true));
    }
    world_unit(sim, unit)?.cast(channel)
}

/// The target of the spell that a unit casts. INFERRED: not of one that it channels.
pub(crate) fn cast_target<'a>(sim: &'a SimState, unit: &str) -> Option<&'a CastTargetSnapshot> {
    unit_cast(sim, unit, false)?.0.target.as_ref()
}

/// Every token of the unit behind one of them. `None` for a token that is no lasting name, like
/// `pet` or `mouseover`. INFERRED: their order.
pub(crate) fn unit_tokens(sim: &SimState, unit: &str) -> Option<Vec<String>> {
    let guid = super::unit_misc::existing_guid_for_unit(sim, unit)?;
    let mut tokens = if guid == SEEDED_LOCAL_CHARACTER_GUID {
        group_unit_tokens(sim, "player")
    } else {
        member_index(sim, &guid).map_or_else(Vec::new, |index| {
            group_unit_tokens(sim, &member_unit_token(sim, index))
        })
    };
    tokens.extend(selected_tokens(sim, &guid).map(str::to_owned));
    tokens.extend(sim.world_units.tokens_of(&guid));
    let is_known = |token: &String| token.eq_ignore_ascii_case(unit);
    (unit.starts_with('#') || tokens.iter().any(is_known)).then_some(tokens)
}

fn canonical_group_unit<'a>(sim: &SimState, unit: &'a str) -> &'a str {
    if parse_raid_index(unit) == Some(0) && is_raid_group(sim) {
        return "player";
    }
    if !unit.bytes().any(|byte| byte.is_ascii_uppercase()) {
        return unit;
    }
    UNIT_TOKENS
        .into_iter()
        .find(|token| token.eq_ignore_ascii_case(unit))
        .or_else(|| named_unit(sim, unit))
        .unwrap_or(unit)
}

/// The name of the player or of a group member stands for that unit too.
fn named_unit(sim: &SimState, name: &str) -> Option<&'static str> {
    if sim.player.name.eq_ignore_ascii_case(name) {
        return Some("player");
    }
    if !sim.party_group_active {
        return None;
    }
    let index = (sim.party_members.iter()).position(|m| m.name.eq_ignore_ascii_case(name))?;
    let token = member_unit_token(sim, index);
    UNIT_TOKENS.into_iter().find(|known| *known == token)
}

/// A token that stands for nobody. The 12.2 client has no name, class or level for it.
pub(crate) fn is_absent(sim: &SimState, unit: &str) -> bool {
    crate::client_profile::is_active_retail_12_2_0()
        && !super::group_queries::unit_exists_in_state(sim, unit)
}

/// The supplied target GUID of a unit, under any of its group tokens, or whom it attacks.
pub(crate) fn supplied_target_guid<'a>(sim: &'a SimState, unit: &str) -> Option<&'a String> {
    let supplied = if sim.unit_target_guids.is_empty() {
        None
    } else {
        sim.unit_target_guids.get(unit).or_else(|| {
            group_unit_tokens(sim, unit)
                .iter()
                .find_map(|token| sim.unit_target_guids.get(token))
        })
    };
    supplied.or_else(|| world_unit(sim, unit)?.target())
}

fn target_token<'a>(sim: &'a SimState, base: &str) -> Option<&'a str> {
    let base = canonical_unit(sim, base);
    if base == "player" {
        return Some("target");
    }
    guid_token(sim, supplied_target_guid(sim, base)?)
}

pub(crate) fn raid_roster_index(sim: &SimState, unit: &str) -> Option<usize> {
    if !is_raid_group(sim) {
        return None;
    }
    if matches!(canonical_unit(sim, unit), "player" | "pet" | "vehicle") {
        return Some(1);
    }
    active_group_member_index(sim, unit).map(|index| index + 2)
}

/// The unit that `mouseover` names now. It stays `mouseover`, a token with no unit, when the last
/// scan found no unit under the pointer, or only a frame for `mouseovertarget`, which would name
/// itself. Other tokens do not change.
pub(crate) fn resolve_mouseover<'a>(sim: &'a SimState, unit: &'a str) -> &'a str {
    if !unit.eq_ignore_ascii_case("mouseover") {
        return unit;
    }
    let found = sim.mouseover.unit();
    found
        .filter(|unit| !unit.to_ascii_lowercase().starts_with("mouseover"))
        .unwrap_or(unit)
}
