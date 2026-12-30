//! Macro conditions about the player and their group.
//!
//! Which function each one follows is said by warcraft.wiki.gg, "Macro conditionals". `/` separates
//! alternatives. INFERRED: names match as a whole and in any case.

use crate::lua_api::SimState;
use crate::lua_api::globals::spellbook_data::player_knows_spell;
use crate::lua_api::globals::unit_api::{
    active_group_member_index, is_raid_group, own_subgroup, raid_roster_index,
};

fn alternatives(argument: &str) -> impl Iterator<Item = &str> {
    argument.split('/').map(str::trim)
}

fn same_name(wanted: &str, name: &str) -> bool {
    wanted.to_lowercase() == name.to_lowercase()
}

/// `known:6603` or `known:Smite`.
pub(super) fn knows(argument: &str, sim: &SimState) -> bool {
    alternatives(argument).any(|spell| match spell.parse() {
        Ok(id) => player_knows_spell(sim, id),
        Err(_) => knows_name(spell, sim),
    })
}

#[cfg(modern_retail_api)]
fn knows_name(name: &str, sim: &SimState) -> bool {
    crate::c_api::action_macros::known_spell::find_known_spell_of(sim, name)
        .is_some_and(|spell| player_knows_spell(sim, spell))
}

#[cfg(not(modern_retail_api))]
fn knows_name(_: &str, _: &SimState) -> bool {
    false
}

/// `pet`, or `pet:Name`. The simulator does not know the family of a pet, which matches as well in
/// the game.
pub(super) fn has_pet(argument: &str, sim: &SimState) -> bool {
    let name = sim.pet.name.as_deref().unwrap_or_default();
    sim.pet.is_present()
        && (argument.is_empty() || alternatives(argument).any(|wanted| same_name(wanted, name)))
}

/// `channeling` holds during a channel only, not during a cast (12.2.0.71601, `macro.channeling`).
/// INFERRED: a spell can be given by its ID as well.
pub(super) fn channels(argument: &str, sim: &SimState) -> bool {
    sim.channeling.as_ref().is_some_and(|channel| {
        argument.is_empty()
            || alternatives(argument).any(|spell| {
                spell.parse() == Ok(channel.spell_id) || same_name(spell, &channel.spell_name)
            })
    })
}

/// `equipped:Cloth`, as `C_Item.IsEquippedItemType`.
pub(super) fn wears(argument: &str, sim: &SimState) -> bool {
    alternatives(argument).any(|name| {
        !name.is_empty() && crate::c_api::item_spell::item_type::wears_type_named(sim, name)
    })
}

/// The player does not count, though `UnitInParty("player")` is true, and `raid` does not hold in a
/// party (measured in WoW Forever on 30 December 2026: `@player`, `@party1` and `@target`).
/// INFERRED: Retail does the same, and in a raid it is the own subgroup, as for `UnitInParty`.
///
/// The member was in another zone, where `party` holds and `help` does not. The members of the
/// simulator are always in the zone of the player. UNKNOWN: a minute before, `[@party1,party]` did
/// not hold while `UnitInParty("party1")` was true.
pub(super) fn unit_in_party(unit: &str, sim: &SimState) -> bool {
    active_group_member_index(sim, unit)
        .is_some_and(|index| !is_raid_group(sim) || own_subgroup(sim).any(|own| own == index))
}

/// As `UnitInRaid`. INFERRED: a pet is not a member.
pub(super) fn unit_in_raid(unit: &str, sim: &SimState) -> bool {
    unit != "pet" && raid_roster_index(sim, unit).is_some()
}

/// `pvpcombat`: "PvP talents are usable". INFERRED: in arenas and battlegrounds, and outside of
/// instances with War Mode.
pub(super) fn may_use_pvp_talents(sim: &SimState) -> bool {
    let in_match = matches!(sim.world.instance_type.as_str(), "arena" | "pvp");
    crate::c_api::c_pvp::war_mode::unlocked(sim)
        && if sim.world.in_instance {
            in_match
        } else {
            sim.war_mode.active
        }
}

/// `house` alone is `house:inside/plot`.
pub(super) fn in_house(argument: &str, sim: &SimState) -> bool {
    let argument = if argument.is_empty() {
        "inside/plot"
    } else {
        argument
    };
    alternatives(argument).any(|place| in_place(place, sim))
}

#[cfg(feature = "housing-host-state")]
fn in_place(place: &str, sim: &SimState) -> bool {
    use crate::c_api::c_housing::{HousingArea, editor::MODE_NONE};
    let housing = &sim.housing;
    match place {
        "inside" => housing.current_housing_area == Some(HousingArea::HouseInterior),
        "plot" => housing.location.inside_plot || housing.inside_owned_plot,
        "editor" => housing.active_house_editor_mode != MODE_NONE,
        "neighborhood" => housing.location.on_neighborhood_map,
        _ => false,
    }
}

#[cfg(not(feature = "housing-host-state"))]
fn in_place(_: &str, _: &SimState) -> bool {
    false
}
