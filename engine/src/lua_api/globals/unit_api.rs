//! Minimal unit helpers still referenced outside the deleted mlua module.

use crate::lua_api::state::SimState;
use crate::widget::AttributeValue;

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
        feature = "client-retail",
        feature = "client-wowforever",
        feature = "client-wrath"
    ))]
    let is_raid = sim.party_is_raid.unwrap_or(sim.party_members.len() >= 6);
    #[cfg(not(any(
        feature = "client-retail",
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

/// Resolve tokens that name another token: the player's raid row, the unit of the frame under
/// the mouse, and `<unit>target` when that target has a token of its own.
pub(crate) fn canonical_unit<'a>(sim: &'a SimState, unit: &'a str) -> &'a str {
    if unit == "mouseover" {
        return hovered_unit(sim).map_or(unit, |hovered| canonical_group_unit(sim, hovered));
    }
    match unit.strip_suffix("target") {
        Some(base) if !base.is_empty() => target_token(sim, base).unwrap_or(unit),
        _ => canonical_group_unit(sim, unit),
    }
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

/// INFERRED: the `unit` attribute of the frame under the mouse is the mouseover unit.
fn hovered_unit(sim: &SimState) -> Option<&str> {
    let frame = sim.widgets.get(sim.hovered_frame?)?;
    match frame.attributes.get("unit")? {
        AttributeValue::String(unit) if unit != "mouseover" => Some(unit),
        _ => None,
    }
}

/// The supplied target GUID of a unit, under any of its group tokens.
pub(crate) fn supplied_target_guid<'a>(sim: &'a SimState, unit: &str) -> Option<&'a String> {
    if sim.unit_target_guids.is_empty() {
        return None;
    }
    sim.unit_target_guids.get(unit).or_else(|| {
        group_unit_tokens(sim, unit)
            .iter()
            .find_map(|token| sim.unit_target_guids.get(token))
    })
}

fn target_token(sim: &SimState, base: &str) -> Option<&'static str> {
    let base = canonical_unit(sim, base);
    if base == "player" {
        return Some("target");
    }
    let guid = supplied_target_guid(sim, base)?;
    let token = super::unit_misc::unit_token_for_guid(sim, guid)?;
    UNIT_TOKENS
        .into_iter()
        .find(|candidate| *candidate == token)
}

pub(crate) fn raid_roster_index(sim: &SimState, unit: &str) -> Option<usize> {
    if !is_raid_group(sim) {
        return None;
    }
    if matches!(
        canonical_unit(sim, unit),
        "player" | "pet" | "vehicle"
    ) {
        return Some(1);
    }
    active_group_member_index(sim, unit).map(|index| index + 2)
}
