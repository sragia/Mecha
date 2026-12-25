//! The entries of the cooldown manager for the player's character, from the client's own table
//! (`sim_data::cooldown_sets`).
//!
//! In the game the server says which entries a character knows. INFERRED here: an entry with a
//! condition is known when the condition holds, any other one when the character knows its spell.

use super::c_cooldown_viewer::{CooldownViewerCooldown, GroupBuffItem};
use super::character_spells::{self, CharacterSpells};
use crate::lua_api::SimState;
use sim_data::cooldown_sets::{Aura, COOLDOWN_SETS, CooldownEntry, CooldownSet, Needs, Source};

/// `Enum.CooldownViewerCategory.GroupBuff`.
const GROUP_BUFF: u8 = 4;
/// `Enum.CooldownSetSpellFlags.HideByDefault`.
const HIDE_BY_DEFAULT: u8 = 2;

/// `Enum.CooldownViewerAlertEventType`.
mod alert {
    pub const AVAILABLE: u8 = 1;
    pub const PANDEMIC_TIME: u8 = 2;
    pub const ON_COOLDOWN: u8 = 3;
    pub const CHARGE_GAINED: u8 = 4;
    pub const AURA_APPLIED: u8 = 5;
    pub const AURA_REMOVED: u8 = 6;
}

/// Entries of the character's specialization, then those of every specialization.
fn entries(sim: &SimState) -> impl Iterator<Item = (&'static CooldownSet, &'static CooldownEntry)> {
    let spec = sim.player_specialization();
    let spec_id = spec.map_or(0, |spec| spec.id);
    let class = spec.map_or(0, |spec| 1 << (spec.class_id.max(1) - 1));
    let races = character_spells::race_bits(sim.player.race_index);
    let sets = move |all_specs: bool| {
        COOLDOWN_SETS.iter().filter(move |set| {
            let wanted = if all_specs { 0 } else { spec_id };
            set.spec == wanted
                && (set.races == 0 || set.races & races != 0)
                && (set.classes == 0 || set.classes & class != 0)
        })
    };
    let own = sets(false).filter(move |_| spec_id != 0);
    own.chain(sets(true))
        .flat_map(|set| set.entries.iter().map(move |entry| (set, entry)))
}

/// IDs of one category; `only_known` leaves out what the character has not learned.
pub(super) fn category(sim: &SimState, category: i32, only_known: bool) -> Vec<i32> {
    let spells = character_spells::of(sim);
    entries(sim)
        .filter(|(_, entry)| i32::from(entry.category) == category)
        .filter(|(set, entry)| !only_known || is_known(spells, set, entry))
        .map(|(_, entry)| entry.id as i32)
        .collect()
}

pub(super) fn cooldown(sim: &SimState, id: i32) -> Option<CooldownViewerCooldown> {
    let (set, entry) = entries(sim).find(|(_, entry)| entry.id as i32 == id)?;
    let spells = character_spells::of(sim);
    let spell = match entry.source {
        Source::Spell(spell) => Some(spell),
        _ => None,
    };
    let shown = spell.map(|spell| spells.shown(spell));
    let spell_category_id = match entry.source {
        Source::Category(category) => Some(category as i32),
        _ => None,
    };
    let (equip_slot, buff_slot) = match entry.source {
        Source::Slot(slot, buff) => (Some(slot.into()), Some(buff.into())),
        _ => (None, None),
    };
    let charges = spell.is_some_and(|spell| has_charges(spells, spell));
    Some(CooldownViewerCooldown {
        cooldown_id: id,
        spell_id: spell.map(|spell| spell as i32),
        spell_category_id,
        override_spell_id: shown.filter(|_| shown != spell).map(|shown| shown as i32),
        override_tooltip_spell_id: (entry.tooltip != 0).then_some(entry.tooltip as i32),
        equip_slot,
        buff_slot,
        linked_spell_ids: entry.linked.iter().map(|spell| *spell as i32).collect(),
        self_aura: entry.aura == Aura::Player,
        has_aura: entry.aura != Aura::None,
        charges,
        is_known: is_known(spells, set, entry),
        is_invisible: false,
        flags: entry.flags.into(),
        category: entry.category.into(),
        valid_alert_types: alerts(entry, charges),
    })
}

/// The buffs for a group (`GetGroupBuffItems`).
pub(super) fn group_buffs(sim: &SimState) -> Vec<GroupBuffItem> {
    let spells = character_spells::of(sim);
    entries(sim)
        .filter(|(_, entry)| entry.category == GROUP_BUFF)
        .filter_map(|(set, entry)| {
            let Source::Spell(spell) = entry.source else {
                return None;
            };
            let info = crate::spells::get_spell(spell)?;
            Some(GroupBuffItem {
                spell_id: spell as i32,
                display_spell_id: None,
                name: info.name.to_owned(),
                icon_id: info.icon_file_data_id,
                flags: i32::from(entry.flags & HIDE_BY_DEFAULT != 0),
                is_known: is_known(spells, set, entry),
            })
        })
        .collect()
}

fn has_charges(spells: &CharacterSpells, spell: u32) -> bool {
    spells
        .charges(spells.shown(spell))
        .is_some_and(|(maximum, _)| maximum > 1)
}

/// INFERRED: what can be cast has alerts for its cooldown, what has an aura those of the aura.
fn alerts(entry: &CooldownEntry, charges: bool) -> Vec<u8> {
    let mut alerts = Vec::new();
    if matches!(entry.category, 0 | 1 | 5 | 7) {
        alerts.extend([alert::AVAILABLE, alert::ON_COOLDOWN]);
        if charges {
            alerts.push(alert::CHARGE_GAINED);
        }
    }
    if entry.aura == Aura::Target {
        alerts.push(alert::PANDEMIC_TIME);
    }
    if entry.aura != Aura::None {
        alerts.extend([alert::AURA_APPLIED, alert::AURA_REMOVED]);
    }
    alerts.sort_unstable();
    alerts
}

fn is_known(spells: &CharacterSpells, set: &CooldownSet, entry: &CooldownEntry) -> bool {
    match (&entry.needs, entry.source) {
        (Some(needs), _) => holds(spells, needs),
        // The set of a race holds its racial spells, which the character always has.
        (None, Source::Spell(spell)) => set.races != 0 || spells.knows(spell),
        (None, _) => true,
    }
}

/// The auras in these conditions belong to passive spells, so knowing the spell is having the aura.
fn holds(spells: &CharacterSpells, needs: &Needs) -> bool {
    let known =
        |wanted: &[u32], logic| joined(wanted.iter().map(|spell| spells.knows(*spell)), logic);
    known(needs.spells, needs.spell_logic) && known(needs.auras, needs.aura_logic)
}

/// The logic of `PlayerCondition`: bit 16 + n negates value n, and two bits per value say how it
/// joins those before it: 1 is "and", 2 is "or".
fn joined(values: impl Iterator<Item = bool>, logic: u32) -> bool {
    values
        .enumerate()
        .map(|(index, value)| (index, value != (logic >> (16 + index) & 1 == 1)))
        .fold(true, |all, (index, value)| match index {
            0 => value,
            _ => match logic >> (2 * (index - 1)) & 3 {
                1 => all && value,
                2 => all || value,
                _ => all,
            },
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn conditions_join_their_values_like_the_client() {
        let holds = |values: &[bool], logic| joined(values.iter().copied(), logic);
        assert!(holds(&[], 0));
        assert!(holds(&[true], 0));
        assert!(!holds(&[true], 1 << 16));
        assert!(holds(&[false, true], 2));
        assert!(!holds(&[false, true], 1));
        assert!(holds(&[false, true], 1 | 1 << 16));
        assert!(holds(&[false, false, false, true], 0b10_10_10));
    }
}
