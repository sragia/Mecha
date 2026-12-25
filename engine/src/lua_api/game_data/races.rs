//! Races as the client numbers them.

/// `ChrRaces` of 12.2.0.71601: ID, name and file name. A race that may join either faction
/// has an ID for each.
pub(crate) const CLIENT_RACES: &[(u32, &str, &str)] = &[
    (1, "Human", "Human"),
    (2, "Orc", "Orc"),
    (3, "Dwarf", "Dwarf"),
    (4, "Night Elf", "NightElf"),
    (5, "Undead", "Scourge"),
    (6, "Tauren", "Tauren"),
    (7, "Gnome", "Gnome"),
    (8, "Troll", "Troll"),
    (9, "Goblin", "Goblin"),
    (10, "Blood Elf", "BloodElf"),
    (11, "Draenei", "Draenei"),
    (12, "Fel Orc", "FelOrc"),
    (13, "Naga", "Naga_"),
    (14, "Broken", "Broken"),
    (15, "Skeleton", "Skeleton"),
    (16, "Vrykul", "Vrykul"),
    (17, "Tuskarr", "Tuskarr"),
    (18, "Forest Troll", "ForestTroll"),
    (19, "Taunka", "Taunka"),
    (20, "Northrend Skeleton", "NorthrendSkeleton"),
    (21, "Ice Troll", "IceTroll"),
    (22, "Worgen", "Worgen"),
    (23, "Gilnean", "Human"),
    (24, "Pandaren", "Pandaren"),
    (25, "Pandaren", "Pandaren"),
    (26, "Pandaren", "Pandaren"),
    (27, "Nightborne", "Nightborne"),
    (28, "Highmountain Tauren", "HighmountainTauren"),
    (29, "Void Elf", "VoidElf"),
    (30, "Lightforged Draenei", "LightforgedDraenei"),
    (31, "Zandalari Troll", "ZandalariTroll"),
    (32, "Kul Tiran", "KulTiran"),
    (33, "Human", "ThinHuman"),
    (34, "Dark Iron Dwarf", "DarkIronDwarf"),
    (35, "Vulpera", "Vulpera"),
    (36, "Mag'har Orc", "MagharOrc"),
    (37, "Mechagnome", "Mechagnome"),
    (52, "Dracthyr", "Dracthyr"),
    (70, "Dracthyr", "Dracthyr"),
    (71, "Highland Drake", "CompanionDrake"),
    (72, "Renewed Proto-Drake", "CompanionProtoDragon"),
    (73, "Winding Slitherdrake", "CompanionSerpent"),
    (74, "Cliffside Wylderdrake", "CompanionWyvern"),
    (75, "Visage", "Dracthyr"),
    (76, "Visage", "Dracthyr"),
    (77, "Windborne Velocidrake", "CompanionPterrodax"),
    (80, "Grotto Netherwing Drake", "CompanionNetherwingDrake"),
    (82, "Algarian Stormrider", "RostrumStormGryphon"),
    (83, "Flourishing Whimsydrake", "RostrumFaerieDragon"),
    (84, "Earthen", "EarthenDwarf"),
    (85, "Earthen", "EarthenDwarf"),
    (86, "Haranir", "Harronir"),
    (87, "Delver's Dirigible", "RostrumAirship"),
    (90, "Delver's Gob-Trotter", "RostrumAirship"),
    (91, "Haranir", "Harronir"),
    (92, "Ethereal Airship", "RostrumAirship"),
    (95, "TBD NPC Race 1", "tbdNPCRaceX"),
    (96, "TBD NPC Race 2", "tbdNPCRaceY"),
    (99, "Stoneforged Sentinel", "RostrumStoneforgedSentinel"),
];

/// The IDs of the rows of `RACE_DATA`. INFERRED: a Dracthyr or Earthen without a faction gets
/// the ID of the Alliance.
const PLAYABLE_RACE_IDS: [u32; 15] = [1, 2, 3, 4, 5, 6, 7, 8, 10, 11, 22, 9, 24, 52, 85];

/// The client's ID of a race that is given by its index in `RACE_DATA`.
pub fn race_id(race_index: usize) -> u32 {
    let last = PLAYABLE_RACE_IDS.len() - 1;
    PLAYABLE_RACE_IDS[race_index.min(last)]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lua_api::game_data::RACE_DATA;

    #[test]
    fn every_playable_race_has_the_id_of_its_name() {
        assert_eq!(RACE_DATA.len(), PLAYABLE_RACE_IDS.len());
        for (index, (name, file, _)) in RACE_DATA.iter().enumerate() {
            let id = race_id(index);
            assert!(CLIENT_RACES.contains(&(id, name, file)), "{name} {id}");
        }
    }
}
