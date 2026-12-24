//! The creature types of the game, `CreatureType.db2` of 12.2.0.71601. A type's id is its
//! place in the list.

const NAMES: [&str; 15] = [
    "Beast",
    "Dragonkin",
    "Demon",
    "Elemental",
    "Giant",
    "Undead",
    "Humanoid",
    "Critter",
    "Mechanical",
    "Not specified",
    "Totem",
    "Non-combat Pet",
    "Gas Cloud",
    "Wild Pet",
    "Aberration",
];

pub(crate) fn ids() -> std::ops::RangeInclusive<i32> {
    1..=NAMES.len() as i32
}

pub(crate) fn name(id: i32) -> Option<&'static str> {
    let index = usize::try_from(id).ok()?.checked_sub(1)?;
    NAMES.get(index).copied()
}

pub(crate) fn id(name: &str) -> Option<i32> {
    ids().find(|id| self::name(*id) == Some(name))
}
