//! Player spellbook catalogues and skill-line slot projection.
//!
//! Retail builds the skill lines from the player's character (`c_api::character_spells`).
//! The other clients have fixed lists, which match the structure of the spellbook:
//! - General (racial/class-neutral spells)
//! - Class (Paladin baseline spells)
//! - The active spec (Protection for the default player)
//! - The two other specs (off-spec)

use crate::c_api::action_macros::{is_mount_spell, known_mount_spells};
#[cfg(feature = "retail-12-1-5")]
use crate::c_api::character_spells;
use crate::client_profile::ACTIVE;
use crate::lua_api::state::SimState;
use sim_data_profile::spell_table::SpellFlag;

/// A single spell entry in the spellbook.
#[derive(Debug, Clone, Copy)]
pub struct SpellBookEntry {
    /// The spell that the book shows.
    pub spell_id: u32,
    /// The spell in whose place it is; the same one unless it replaces another.
    pub action_id: u32,
    pub is_passive: bool,
    /// The level of a `FUTURESPELL`; 0 for a `SPELL`. Only the Mists book has future spells.
    pub available_level: i32,
}

impl SpellBookEntry {
    pub(crate) fn is_future(&self) -> bool {
        self.available_level > 0
    }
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
        available_level: 0,
    }
}

const fn passive(spell_id: u32) -> SpellBookEntry {
    SpellBookEntry {
        spell_id,
        action_id: spell_id,
        is_passive: true,
        available_level: 0,
    }
}

/// General spells available to all classes.
#[cfg(not(feature = "retail-12-1-5"))]
static GENERAL_SPELLS: &[SpellBookEntry] = &[
    spell(6603), // Auto Attack
    spell(8690), // Hearthstone
    spell(7328), // Redemption
];

/// Paladin class baseline spells (shared across all specs).
#[cfg(not(feature = "retail-12-1-5"))]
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
#[cfg(not(feature = "retail-12-1-5"))]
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
#[cfg(not(feature = "retail-12-1-5"))]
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
#[cfg(not(feature = "retail-12-1-5"))]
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
#[cfg(not(feature = "retail-12-1-5"))]
static BLACKSMITHING_SPELLS: &[SpellBookEntry] = &[
    spell(2018), // Blacksmithing
    spell(2657), // Smelt Copper
];

/// Mining profession spells.
#[cfg(not(feature = "retail-12-1-5"))]
static MINING_SPELLS: &[SpellBookEntry] = &[
    spell(2575),   // Mining
    passive(2576), // Mining (passive)
];

// Pinned SkillLineAbility 12.1.5.70688: 2018 belongs to 164; all four mining
// spells belong to 186. INFERRED: the two leading active abilities are the
// profession-book actions, not the learned recipe or passive skill.
#[cfg(feature = "retail-12-1-5")]
static BLACKSMITHING_SPELLS: &[SpellBookEntry] = &[spell(2018)];
#[cfg(feature = "retail-12-1-5")]
static MINING_SPELLS: &[SpellBookEntry] = &[spell(2575), spell(2656), passive(2576), spell(2657)];

#[cfg(any(
    feature = "client-wrath",
    feature = "client-mists",
    feature = "client-era",
    feature = "client-anniversary",
    feature = "client-wowforever"
))]
mod class_book;
#[cfg(any(feature = "client-era", feature = "client-anniversary"))]
pub(crate) use class_book::PROFESSION_LINES;

/// The general line of a class that the lists do not know better.
pub(crate) const NEUTRAL_GENERAL_LINE: SkillLineData = SkillLineData {
    name: "General",
    icon_id: 136243,
    spec_id: None,
    off_spec_id: None,
    spells: &[spell(6603), spell(8690)],
};
#[cfg(not(feature = "retail-12-1-5"))]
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

#[cfg(not(feature = "retail-12-1-5"))]
const PALADIN_CLASS_LINE: SkillLineData = SkillLineData {
    name: "Paladin",
    icon_id: 135920,
    spec_id: None,
    off_spec_id: None,
    spells: CLASS_SPELLS,
};
#[cfg(not(feature = "retail-12-1-5"))]
const PROTECTION_LINE: SkillLineData = SkillLineData {
    name: "Protection",
    icon_id: 236264,
    spec_id: Some(66),
    off_spec_id: None,
    spells: PROTECTION_SPELLS,
};
#[cfg(not(feature = "retail-12-1-5"))]
const HOLY_LINE: SkillLineData = SkillLineData {
    name: "Holy",
    icon_id: 135920,
    spec_id: Some(65),
    off_spec_id: None,
    spells: HOLY_SPELLS,
};
#[cfg(not(feature = "retail-12-1-5"))]
const RETRIBUTION_LINE: SkillLineData = SkillLineData {
    name: "Retribution",
    icon_id: 135873,
    spec_id: Some(70),
    off_spec_id: None,
    spells: RETRIBUTION_SPELLS,
};

#[cfg(not(feature = "retail-12-1-5"))]
const fn off_spec(line: &SkillLineData) -> SkillLineData {
    SkillLineData {
        off_spec_id: line.spec_id,
        ..*line
    }
}

/// The book of the default player, a Protection Paladin, in WoW skill line index order.
/// Index 1 = General, 2 = Class, 3 = MainSpec, 4 and 5 = OffSpecs.
#[cfg(not(feature = "retail-12-1-5"))]
static SKILL_LINES: &[SkillLineData] = &[
    PALADIN_GENERAL_LINE,
    PALADIN_CLASS_LINE,
    PROTECTION_LINE,
    off_spec(&HOLY_LINE),
    off_spec(&RETRIBUTION_LINE),
    BLACKSMITHING_LINE,
    MINING_LINE,
];

pub type SpellbookSlot = (i32, &'static SpellBookEntry, &'static SkillLineData);

/// The skill lines of the player's book, in the order of `Enum.SpellBookSkillLineIndex`.
pub fn player_catalogue(sim: &SimState) -> &'static [SkillLineData] {
    #[cfg(feature = "retail-12-1-5")]
    let book = character_spells::of(sim).lines.as_slice();
    #[cfg(not(feature = "retail-12-1-5"))]
    let book = class_book::player_book(sim);
    book
}

/// Active spells of the character that can be cast, class line first.
#[cfg(feature = "retail-12-1-5")]
pub(crate) fn starter_class_actions(sim: &SimState) -> impl Iterator<Item = u32> {
    character_spells::of(sim).castable()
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
#[cfg(feature = "retail-12-1-5")]
pub(crate) fn player_knows_catalogue_spell(sim: &SimState, spell_id: u32) -> bool {
    !is_of_abandoned_profession(sim, spell_id)
        && level_is_reached(sim, spell_id)
        && character_spells::of(sim).knows(spell_id)
}

#[cfg(not(feature = "retail-12-1-5"))]
pub(crate) fn player_knows_catalogue_spell(sim: &SimState, spell_id: u32) -> bool {
    is_known_in_catalogue(player_catalogue(sim), spell_id)
}

/// The spell comes from a talent of the player, or the host says so.
#[cfg(any(feature = "retail-12-1-5", feature = "client-wowforever"))]
pub(crate) fn is_class_talent(sim: &SimState, spell_id: u32) -> bool {
    #[cfg(feature = "retail-12-1-5")]
    if character_spells::of(sim).is_talent(spell_id) {
        return true;
    }
    sim.spellbook_class_talents.contains(&spell_id)
}

/// A learned passive spell is an aura of the character.
pub(crate) fn has_passive_aura(sim: &SimState, spell_id: u32) -> bool {
    #[cfg(feature = "retail-12-1-5")]
    return sim_data::class_spells::is_passive(spell_id)
        && player_knows_catalogue_spell(sim, spell_id);
    #[cfg(not(feature = "retail-12-1-5"))]
    {
        let _ = (sim, spell_id);
        false
    }
}

/// The spell that is in the place of this one for the player, or the spell itself.
pub(crate) fn override_spell(sim: &SimState, spell_id: u32) -> u32 {
    #[cfg(feature = "retail-12-1-5")]
    let spell_id = character_spells::of(sim).shown(spell_id);
    let _ = sim;
    spell_id
}

/// The spell in whose place this one is for the player, or the spell itself.
pub(crate) fn base_spell(sim: &SimState, spell_id: u32) -> u32 {
    #[cfg(feature = "retail-12-1-5")]
    let spell_id = character_spells::of(sim).original(spell_id);
    let _ = sim;
    spell_id
}

#[cfg(not(feature = "retail-12-1-5"))]
fn is_known_in_catalogue(lines: &[SkillLineData], spell_id: u32) -> bool {
    lines
        .iter()
        .filter(|line| line.off_spec_id.is_none())
        .flat_map(|line| line.spells)
        .any(|entry| entry.spell_id == spell_id)
}

/// Whether the book has the spell as `FUTURESPELL`.
pub(crate) fn is_future_spell(lines: &[SkillLineData], spell_id: u32) -> bool {
    let mut entries = lines.iter().flat_map(|line| line.spells);
    entries.any(|entry| entry.spell_id == spell_id && entry.is_future())
}

/// The known set of the client: the learned spells and the spells that the model supplies without
/// `known_spells`. The name list and the book list follow from it (clean room answers 300 and
/// 303). A spell can come more than once.
pub(crate) fn known_player_spells(sim: &SimState) -> impl Iterator<Item = u32> {
    known_book_spells(sim)
        .chain(sim.known_spells.iter().copied())
        .chain(sim.imported_bar_spells.iter().copied())
        .chain(known_mount_spells(sim))
        .chain(talent_spells(sim))
}

pub(crate) fn player_knows_spell(sim: &SimState, spell_id: u32) -> bool {
    sim.known_spells.contains(&spell_id)
        || player_knows_catalogue_spell(sim, spell_id)
        || known_player_spells(sim).any(|known| known == spell_id)
}

/// The name list: the known spells that a text can name. A recipe is not in it, and on Mists no
/// hidden spell. A mount is. Wrath reads the slots of its own spellbook.
#[cfg(not(feature = "client-wrath"))]
pub(crate) fn known_name_spells(sim: &SimState) -> impl Iterator<Item = u32> {
    known_player_spells(sim).filter(|&spell_id| !is_recipe(spell_id) && !is_hidden(spell_id))
}

/// INFERRED: a recipe is a spell with the trade spell attribute.
fn is_recipe(spell_id: u32) -> bool {
    ACTIVE.separates_known_and_book_spells()
        && crate::spell_lookup::has_flag(spell_id, SpellFlag::TradeSpell)
}

#[cfg(not(feature = "client-wrath"))]
fn is_hidden(spell_id: u32) -> bool {
    #[cfg(feature = "client-mists")]
    return crate::class_spellbook::is_hidden(spell_id);
    #[cfg(not(feature = "client-mists"))]
    {
        let _ = spell_id;
        false
    }
}

/// A recipe or a mount is known and has no item in the book. Known gap: the `Mount` record flag
/// 0x100, which gives an item, is not in the mount data.
fn has_no_book_item(sim: &SimState, spell_id: u32) -> bool {
    ACTIVE.separates_known_and_book_spells()
        && (is_recipe(spell_id) || is_mount_spell(sim, spell_id))
}

/// The known spells of the book lines that `known_spells` does not hold: the catalogue of Retail
/// and PTR, and the professions of the other clients.
fn known_book_spells(sim: &SimState) -> impl Iterator<Item = u32> {
    #[cfg(feature = "retail-12-1-5")]
    let lines = player_catalogue(sim);
    #[cfg(not(feature = "retail-12-1-5"))]
    let lines: &'static [SkillLineData] = &class_book::PROFESSION_LINES;
    let own_lines = lines.iter().filter(|line| line.off_spec_id.is_none());
    own_lines
        .flat_map(|line| line.spells)
        .filter(|entry| !entry.is_future())
        .map(|entry| entry.spell_id)
        .filter(move |&spell_id| {
            !is_of_abandoned_profession(sim, spell_id) && level_is_reached(sim, spell_id)
        })
}

fn is_of_abandoned_profession(sim: &SimState, spell_id: u32) -> bool {
    let skill_line = match spell_id {
        2018 => 164,
        2575 | 2576 | 2656 | 2657 => 186,
        _ => return false,
    };
    sim.crafting.unlearned_profession_ids.contains(&skill_line)
}

/// A level that the host supplies for a spell. The character data has the other levels.
#[cfg(feature = "retail-12-1-5")]
fn level_is_reached(sim: &SimState, spell_id: u32) -> bool {
    let supplied = sim.spell_learn_levels.get(&spell_id);
    supplied.is_none_or(|level| i64::from(*level) <= i64::from(sim.player.level))
}

#[cfg(not(feature = "retail-12-1-5"))]
fn level_is_reached(_sim: &SimState, _spell_id: u32) -> bool {
    true
}

/// Only Retail and PTR have the class talents of the `C_Traits` model.
fn talent_spells(sim: &SimState) -> impl Iterator<Item = u32> {
    #[cfg(feature = "retail-12-1-5")]
    return super::missing_surface::traits::committed_talent_spells(sim);
    #[cfg(not(feature = "retail-12-1-5"))]
    {
        let _ = sim;
        std::iter::empty()
    }
}

/// Slot and spell bank of the spell, also for a spell whose place another one has.
pub(crate) fn find_catalogue_slot(lines: &[SkillLineData], spell_id: u32) -> Option<(i32, i32)> {
    find_slot(lines, spell_id, |_, _| true)
}

/// The spells that the player's book lists as his: no `FUTURESPELL` and no off-spec line.
fn held_book_spells(sim: &SimState) -> impl Iterator<Item = u32> {
    let lines = player_catalogue(sim).iter();
    lines
        .filter(|line| line.off_spec_id.is_none())
        .flat_map(|line| line.spells)
        .filter(|entry| !entry.is_future())
        .map(|entry| entry.spell_id)
}

/// The book list: whether the player's book has the spell as a normal item. An override of a known
/// spell has no item (clean room answer 300).
pub(crate) fn book_has_spell(sim: &SimState, spell_id: u32) -> bool {
    let is_held = held_book_spells(sim).any(|held| held == spell_id);
    if !ACTIVE.separates_known_and_book_spells() {
        return is_held;
    }
    let base = crate::c_api::c_spell_book::overridden_spell(sim, spell_id);
    if !player_knows_spell(sim, spell_id) || base.is_some_and(|base| player_knows_spell(sim, base))
    {
        return false;
    }
    is_held || has_unlisted_item(sim, spell_id)
}

/// Retail and PTR have a fixed catalogue: a learned spell or a talent spell that no line lists
/// counts as an item (INFERRED: the native book gives it one; the catalogue marks no hidden
/// spell). A spell of an imported bar does not. The books of the other clients list each learned
/// spell.
fn has_unlisted_item(sim: &SimState, spell_id: u32) -> bool {
    let is_learned = || {
        sim.known_spells.contains(&spell_id) || talent_spells(sim).any(|spell| spell == spell_id)
    };
    !crate::client_profile::LEARNS_FROM_CLASS_DATA
        && !has_no_book_item(sim, spell_id)
        && find_catalogue_slot(player_catalogue(sim), spell_id).is_none()
        && is_learned()
}

/// The slot of the spell in the player's book, if the book shows it as his: see
/// [`held_book_spells`].
pub(crate) fn held_book_slot(sim: &SimState, spell_id: u32) -> Option<i32> {
    let lines = player_catalogue(sim).iter();
    let index = lines
        .flat_map(|line| line.spells.iter().map(move |entry| (line, entry)))
        .position(|(line, entry)| {
            entry.spell_id == spell_id && line.off_spec_id.is_none() && !entry.is_future()
        })?;
    book_has_spell(sim, spell_id).then_some(index as i32 + 1)
}

/// The one-based skill line of the player's book that holds the spell as his.
#[cfg(any(feature = "client-mists", feature = "client-wowforever"))]
pub(crate) fn held_skill_line(sim: &SimState, spell_id: u32) -> Option<usize> {
    let holds = |line: &SkillLineData| {
        let mut entries = line.spells.iter();
        line.off_spec_id.is_none()
            && entries.any(|entry| entry.spell_id == spell_id && !entry.is_future())
    };
    let index = player_catalogue(sim).iter().position(holds)?;
    Some(index + 1)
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
#[cfg(feature = "retail-12-2-0")]
pub(crate) fn find_catalogue_spell(lines: &[SkillLineData], name: &str) -> Option<u32> {
    let find = |usable: bool, named: fn(&SpellBookEntry) -> u32| {
        lines
            .iter()
            .flat_map(|line| line.spells.iter().map(move |entry| (line, entry)))
            .filter(|(line, entry)| usable == (line.off_spec_id.is_none() && !entry.is_future()))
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

/// The name and the subtext of `Name(subtext)`. The name keeps a space before the parenthesis.
pub(crate) fn split_spell_subtext(text: &str) -> Option<(&str, &str)> {
    let (name, rest) = text.rsplit_once('(')?;
    Some((name, rest.split(')').next().unwrap_or(rest)))
}

/// Name, subtext and icon of a spell of the client. Icon 0 is none.
pub(crate) fn spell_metadata(spell_id: u32) -> Option<(&'static str, &'static str, u32)> {
    let name = crate::spell_lookup::get_spell_name(spell_id)?;
    let subtext = crate::spells::get_spell(spell_id).map_or("", |spell| spell.subtext);
    let icon = crate::spell_lookup::get_spell_icon(spell_id).unwrap_or(0);
    Some((name, subtext, icon))
}

/// Convert a global spellbook slot index (1-based) to a spell entry.
/// Slots are contiguous across all skill lines.
#[cfg(not(feature = "retail-12-1-5"))]
pub fn get_spell_at_slot(
    slot: i32,
) -> Option<(i32, &'static SpellBookEntry, &'static SkillLineData)> {
    slot_at(SKILL_LINES, slot)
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
        #[cfg(feature = "retail-12-1-5")]
        2656 => Some(186),
        _ => None,
    }
}
