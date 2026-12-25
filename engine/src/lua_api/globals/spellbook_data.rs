//! Player spellbook catalogues and skill-line slot projection.
//!
//! Retail builds the skill lines from the player's character (`c_api::character_spells`).
//! The other clients have fixed lists, which match the structure of the spellbook:
//! - General (racial/class-neutral spells)
//! - Class (Paladin baseline spells)
//! - Protection (active spec)
//! - Holy (off-spec)
//! - Retribution (off-spec)
#[cfg(feature = "client-retail")]
use crate::c_api::character_spells;
use crate::lua_api::state::SimState;

/// A single spell entry in the spellbook.
#[derive(Debug, Clone, Copy)]
pub struct SpellBookEntry {
    /// The spell that the book shows.
    pub spell_id: u32,
    /// The spell in whose place it is; the same one unless it replaces another.
    pub action_id: u32,
    pub is_passive: bool,
    /// The character does not have the level for it yet.
    pub is_future: bool,
}

/// A skill line (tab/group) in the spellbook.
#[derive(Debug, Clone)]
pub struct SkillLineData {
    pub name: &'static str,
    pub icon_id: u32,
    pub spec_id: Option<i32>,
    pub off_spec_id: Option<i32>,
    pub spells: &'static [SpellBookEntry],
}

const fn spell(spell_id: u32) -> SpellBookEntry {
    SpellBookEntry {
        spell_id,
        action_id: spell_id,
        is_passive: false,
        is_future: false,
    }
}

const fn passive(spell_id: u32) -> SpellBookEntry {
    SpellBookEntry {
        is_passive: true,
        ..spell(spell_id)
    }
}

/// General spells available to all classes.
#[cfg(not(feature = "client-retail"))]
static GENERAL_SPELLS: &[SpellBookEntry] = &[
    spell(6603), // Auto Attack
    spell(8690), // Hearthstone
    spell(7328), // Redemption
];

/// Paladin class baseline spells (shared across all specs).
#[cfg(not(feature = "client-retail"))]
static CLASS_SPELLS: &[SpellBookEntry] = &[
    spell(35395),    // Crusader Strike
    spell(19750),    // Flash of Light
    spell(85673),    // Word of Glory
    spell(853),      // Hammer of Justice
    spell(275779),   // Judgment
    spell(465),      // Devotion Aura
    spell(1022),     // Blessing of Protection
    spell(1044),     // Blessing of Freedom
    spell(642),      // Divine Shield
    spell(633),      // Lay on Hands
    spell(190784),   // Divine Steed
    spell(96231),    // Rebuke
    spell(10326),    // Turn Evil
    spell(213644),   // Cleanse Toxins
    spell(6940),     // Blessing of Sacrifice
    spell(31884),    // Avenging Wrath
    spell(375576),   // Divine Toll
    spell(115750),   // Blinding Light
    spell(32223),    // Crusader Aura
    spell(317920),   // Concentration Aura
    spell(183435),   // Retribution Aura
    spell(5502),     // Sense Undead
    spell(121183),   // Contemplation
    passive(137026), // Plate Specialization
    passive(385125), // Of Dusk and Dawn
];

/// Protection specialization spells.
#[cfg(not(feature = "client-retail"))]
static PROTECTION_SPELLS: &[SpellBookEntry] = &[
    spell(31935),    // Avenger's Shield
    spell(53595),    // Hammer of the Righteous
    spell(26573),    // Consecration
    spell(53600),    // Shield of the Righteous
    spell(31850),    // Ardent Defender
    spell(86659),    // Guardian of Ancient Kings
    spell(62124),    // Hand of Reckoning
    spell(498),      // Divine Protection
    spell(327193),   // Moment of Glory
    spell(378974),   // Bastion of Light
    spell(387174),   // Eye of Tyr
    spell(204019),   // Blessed Hammer
    passive(85043),  // Grand Crusader
    passive(152261), // Holy Shield
    passive(76671),  // Mastery: Divine Bulwark
    passive(280373), // Redoubt
];

/// Holy specialization spells (off-spec when Protection is active).
#[cfg(not(feature = "client-retail"))]
static HOLY_SPELLS: &[SpellBookEntry] = &[
    spell(20473),    // Holy Shock
    spell(82326),    // Holy Light
    spell(85222),    // Light of Dawn
    spell(4987),     // Cleanse
    spell(53563),    // Beacon of Light
    spell(105809),   // Holy Avenger
    spell(200652),   // Tyr's Deliverance
    passive(53576),  // Infusion of Light
    passive(183997), // Mastery: Lightbringer
];

/// Retribution specialization spells (off-spec when Protection is active).
#[cfg(not(feature = "client-retail"))]
static RETRIBUTION_SPELLS: &[SpellBookEntry] = &[
    spell(184575),   // Blade of Justice
    spell(85256),    // Templar's Verdict
    spell(255937),   // Wake of Ashes
    spell(184662),   // Shield of Vengeance
    spell(343527),   // Execution Sentence
    spell(343721),   // Final Reckoning
    spell(383185),   // Exorcism
    passive(267344), // Art of War
    passive(231832), // Blade of Wrath
    passive(269569), // Zeal
];

/// Blacksmithing profession spells.
#[cfg(not(feature = "client-retail"))]
static BLACKSMITHING_SPELLS: &[SpellBookEntry] = &[
    spell(2018), // Blacksmithing
    spell(2657), // Smelt Copper
];

/// Mining profession spells.
#[cfg(not(feature = "client-retail"))]
static MINING_SPELLS: &[SpellBookEntry] = &[
    spell(2575),   // Mining
    passive(2576), // Mining (passive)
];

// Pinned SkillLineAbility 12.1.5.70688: 2018 belongs to 164; all four mining
// spells belong to 186. INFERRED: the two leading active abilities are the
// profession-book actions, not the learned recipe or passive skill.
#[cfg(feature = "client-retail")]
static BLACKSMITHING_SPELLS: &[SpellBookEntry] = &[spell(2018)];
#[cfg(feature = "client-retail")]
static MINING_SPELLS: &[SpellBookEntry] = &[spell(2575), spell(2656), passive(2576), spell(2657)];

#[cfg(feature = "client-wowforever")]
mod forever;

/// The general line of a class that the lists do not know better.
pub(crate) const NEUTRAL_GENERAL_LINE: SkillLineData = SkillLineData {
    name: "General",
    icon_id: 136243,
    spec_id: None,
    off_spec_id: None,
    spells: &[spell(6603), spell(8690)],
};
#[cfg(not(feature = "client-retail"))]
const PALADIN_GENERAL_LINE: SkillLineData = SkillLineData {
    spells: GENERAL_SPELLS,
    ..NEUTRAL_GENERAL_LINE
};
pub(crate) const BLACKSMITHING_LINE: SkillLineData = SkillLineData {
    name: "Blacksmithing",
    icon_id: 136241,
    spec_id: None,
    off_spec_id: None,
    spells: BLACKSMITHING_SPELLS,
};
pub(crate) const MINING_LINE: SkillLineData = SkillLineData {
    name: "Mining",
    icon_id: 136248,
    spec_id: None,
    off_spec_id: None,
    spells: MINING_SPELLS,
};

/// All skill lines for a Protection Paladin, in WoW skill line index order.
/// Index 1 = General, 2 = Class, 3 = MainSpec (Protection), 4+ = OffSpecs.
#[cfg(not(feature = "client-retail"))]
static SKILL_LINES: &[SkillLineData] = &[
    PALADIN_GENERAL_LINE,
    SkillLineData {
        name: "Paladin",
        icon_id: 135920,
        spec_id: None,
        off_spec_id: None,
        spells: CLASS_SPELLS,
    },
    SkillLineData {
        name: "Protection",
        icon_id: 236264,
        spec_id: Some(66),
        off_spec_id: None,
        spells: PROTECTION_SPELLS,
    },
    SkillLineData {
        name: "Holy",
        icon_id: 135920,
        spec_id: Some(65),
        off_spec_id: Some(65),
        spells: HOLY_SPELLS,
    },
    SkillLineData {
        name: "Retribution",
        icon_id: 135873,
        spec_id: Some(70),
        off_spec_id: Some(70),
        spells: RETRIBUTION_SPELLS,
    },
    BLACKSMITHING_LINE,
    MINING_LINE,
];

pub type SpellbookSlot = (i32, &'static SpellBookEntry, &'static SkillLineData);

/// The skill lines of the player's book, in the order of `Enum.SpellBookSkillLineIndex`.
#[cfg(feature = "client-retail")]
pub fn player_catalogue(sim: &SimState) -> &'static [SkillLineData] {
    &character_spells::of(sim).lines
}

/// The skill lines of the player's book, in the order of `Enum.SpellBookSkillLineIndex`.
#[cfg(not(feature = "client-retail"))]
pub fn player_catalogue(sim: &SimState) -> &'static [SkillLineData] {
    #[cfg(feature = "client-wowforever")]
    if sim.player.class_index != 2 {
        return forever::class_catalogue(sim.player.class_index).unwrap_or(&[
            NEUTRAL_GENERAL_LINE,
            BLACKSMITHING_LINE,
            MINING_LINE,
        ]);
    }
    let _ = sim;
    SKILL_LINES
}

#[cfg(feature = "client-wowforever")]
pub(crate) fn starter_class_actions(class_index: i32) -> impl Iterator<Item = u32> {
    forever::class_catalogue(class_index)
        .and_then(|lines| lines.get(1))
        .into_iter()
        .flat_map(|line| line.spells)
        .filter(|entry| !entry.is_passive)
        .map(|entry| entry.spell_id)
}

pub(crate) fn catalogue_for_lua(state: &rilua::vm::state::LuaState) -> &'static [SkillLineData] {
    let sim =
        crate::lua_api::methods::borrow_state(state).expect("spellbook requires simulator state");
    player_catalogue(&sim)
}

pub fn slot_at(lines: &'static [SkillLineData], slot: i32) -> Option<SpellbookSlot> {
    let mut remaining = usize::try_from(slot.checked_sub(1)?).ok()?;
    for (index, line) in lines.iter().enumerate() {
        if let Some(entry) = line.spells.get(remaining) {
            return Some((index as i32 + 1, entry, line));
        }
        remaining -= line.spells.len();
    }
    None
}

pub(crate) fn player_slot(state: &rilua::vm::state::LuaState, slot: i32) -> Option<SpellbookSlot> {
    slot_at(catalogue_for_lua(state), slot)
}

pub(crate) fn line_at(
    lines: &'static [SkillLineData],
    index: i32,
) -> Option<&'static SkillLineData> {
    lines.get(usize::try_from(index.checked_sub(1)?).ok()?)
}

pub(crate) fn line_offset(lines: &[SkillLineData], index: i32) -> i32 {
    let preceding = index.saturating_sub(1).max(0) as usize;
    lines
        .iter()
        .take(preceding)
        .map(|line| line.spells.len() as i32)
        .sum()
}

/// The player knows the spell: also passive, hidden and replaced spells.
#[cfg(feature = "client-retail")]
pub(crate) fn player_knows_catalogue_spell(sim: &SimState, spell_id: u32) -> bool {
    let supplied_level = sim.spell_learn_levels.get(&spell_id);
    supplied_level.is_none_or(|level| i64::from(*level) <= i64::from(sim.player.level))
        && character_spells::of(sim).knows(spell_id)
}

#[cfg(not(feature = "client-retail"))]
pub(crate) fn player_knows_catalogue_spell(sim: &SimState, spell_id: u32) -> bool {
    is_known_in_catalogue(player_catalogue(sim), spell_id)
}

/// The spell comes from a talent of the player, or the host says so.
#[cfg(any(feature = "client-retail", feature = "client-wowforever"))]
pub(crate) fn is_class_talent(sim: &SimState, spell_id: u32) -> bool {
    #[cfg(feature = "client-retail")]
    if character_spells::of(sim).is_talent(spell_id) {
        return true;
    }
    sim.spellbook_class_talents.contains(&spell_id)
}

/// The player's book has the spell; with overrides, it or the spell that is in its place.
#[cfg(feature = "client-retail")]
pub(crate) fn is_in_player_book(sim: &SimState, spell_id: u32, include_overrides: bool) -> bool {
    character_spells::of(sim).has_in_book(spell_id, include_overrides)
}

/// These lists have no overrides.
#[cfg(not(feature = "client-retail"))]
pub(crate) fn is_in_player_book(sim: &SimState, spell_id: u32, _include_overrides: bool) -> bool {
    player_knows_catalogue_spell(sim, spell_id)
}

/// A learned passive spell is an aura of the character.
pub(crate) fn has_passive_aura(sim: &SimState, spell_id: u32) -> bool {
    #[cfg(feature = "client-retail")]
    return sim_data::class_spells::is_passive(spell_id)
        && player_knows_catalogue_spell(sim, spell_id);
    #[cfg(not(feature = "client-retail"))]
    {
        let _ = (sim, spell_id);
        false
    }
}

/// The spell that is in the place of this one for the player, or the spell itself.
pub(crate) fn override_spell(sim: &SimState, spell_id: u32) -> u32 {
    #[cfg(feature = "client-retail")]
    let spell_id = character_spells::of(sim).shown(spell_id);
    let _ = sim;
    spell_id
}

/// The spell in whose place this one is for the player, or the spell itself.
pub(crate) fn base_spell(sim: &SimState, spell_id: u32) -> u32 {
    #[cfg(feature = "client-retail")]
    let spell_id = character_spells::of(sim).original(spell_id);
    let _ = sim;
    spell_id
}

#[cfg(not(feature = "client-retail"))]
fn is_known_in_catalogue(lines: &[SkillLineData], spell_id: u32) -> bool {
    lines
        .iter()
        .filter(|line| line.off_spec_id.is_none())
        .flat_map(|line| line.spells)
        .any(|entry| entry.spell_id == spell_id)
}

/// Slot and spell bank of the spell, also for a spell whose place another one has.
pub(crate) fn find_catalogue_slot(lines: &[SkillLineData], spell_id: u32) -> Option<(i32, i32)> {
    find_slot(lines, spell_id, |_, _| true)
}

pub(crate) fn find_slot(
    lines: &[SkillLineData],
    spell_id: u32,
    is_wanted: impl Fn(&SkillLineData, &SpellBookEntry) -> bool,
) -> Option<(i32, i32)> {
    let slot = |spell: fn(&SpellBookEntry) -> u32| {
        lines
            .iter()
            .flat_map(|line| line.spells.iter().map(move |entry| (line, entry)))
            .position(|(line, entry)| spell(entry) == spell_id && is_wanted(line, entry))
    };
    slot(|entry| entry.spell_id)
        .or_else(|| slot(|entry| entry.action_id))
        .map(|index| (index as i32 + 1, 0))
}

/// The spell of the book with this name. The name of a replaced spell finds the one in its
/// place: SpellDocumentation.lua, `GetSpellInfo`, "Using name will always check for an override
/// on that spell". What the player can use now comes before other specializations and later
/// levels.
pub(crate) fn find_catalogue_spell(lines: &[SkillLineData], name: &str) -> Option<u32> {
    let find = |usable: bool, named: fn(&SpellBookEntry) -> u32| {
        lines
            .iter()
            .flat_map(|line| line.spells.iter().map(move |entry| (line, entry)))
            .filter(|(line, entry)| usable == (line.off_spec_id.is_none() && !entry.is_future))
            .map(|(_, entry)| entry)
            .find(|entry| {
                let metadata = spell_metadata(named(entry));
                metadata.is_some_and(|(own, _, _)| own.eq_ignore_ascii_case(name))
            })
            .map(|entry| entry.spell_id)
    };
    find(true, |entry| entry.spell_id)
        .or_else(|| find(true, |entry| entry.action_id))
        .or_else(|| find(false, |entry| entry.spell_id))
}

pub(crate) fn spell_metadata(spell_id: u32) -> Option<(&'static str, &'static str, u32)> {
    #[cfg(feature = "client-wowforever")]
    if let Some((name, icon)) = forever::metadata(spell_id) {
        return Some((name, "", icon));
    }
    let spell = crate::spells::get_spell(spell_id);
    #[cfg(feature = "client-retail")]
    let spell = spell.or_else(|| sim_data::class_spells::SPELLS.get(&spell_id));
    spell.map(|spell| (spell.name, spell.subtext, spell.icon_file_data_id))
}

/// Number of skill lines.
#[cfg(not(feature = "client-retail"))]
pub fn num_skill_lines() -> i32 {
    SKILL_LINES.len() as i32
}

/// Get skill line data by 1-based index.
#[cfg(not(feature = "client-retail"))]
pub fn get_skill_line(index: i32) -> Option<&'static SkillLineData> {
    line_at(SKILL_LINES, index)
}

/// Convert a global spellbook slot index (1-based) to a spell entry.
/// Slots are contiguous across all skill lines.
#[cfg(not(feature = "client-retail"))]
pub fn get_spell_at_slot(
    slot: i32,
) -> Option<(i32, &'static SpellBookEntry, &'static SkillLineData)> {
    slot_at(SKILL_LINES, slot)
}

/// Get the slot index offset for a skill line (0-based, for UI itemIndexOffset).
#[cfg(not(feature = "client-retail"))]
pub fn skill_line_offset(index: i32) -> i32 {
    line_offset(SKILL_LINES, index)
}

/// Check if a spell ID is known (exists in any non-offspec skill line).
#[cfg(not(feature = "client-retail"))]
pub fn is_spell_known(spell_id: u32) -> bool {
    is_known_in_catalogue(SKILL_LINES, spell_id)
}

/// Find a spell ID by name (case-insensitive).
#[cfg(not(feature = "client-retail"))]
pub fn find_spell_by_name(name: &str) -> Option<u32> {
    find_catalogue_spell(SKILL_LINES, name)
}

/// Find the spellbook slot for a given spell ID.
/// Returns (slot_index, spell_bank) where spell_bank is 0 for player.
#[cfg(not(feature = "client-retail"))]
pub fn find_spell_slot(spell_id: u32) -> Option<(i32, i32)> {
    find_catalogue_slot(SKILL_LINES, spell_id)
}

pub fn profession_skill_line_for_spell(spell_id: u32) -> Option<i32> {
    match spell_id {
        2018 => Some(164),
        // Vanilla and TBC profession rank spells.
        #[cfg(any(
            feature = "client-wrath",
            feature = "client-mists",
            feature = "client-era",
            feature = "client-anniversary"
        ))]
        3100 | 3538 | 9785 => Some(164),
        #[cfg(any(
            feature = "client-wrath",
            feature = "client-mists",
            feature = "client-era",
            feature = "client-anniversary"
        ))]
        7411..=7413 | 13920 => Some(333),
        2575 => Some(186),
        #[cfg(feature = "client-retail")]
        2656 => Some(186),
        _ => None,
    }
}
