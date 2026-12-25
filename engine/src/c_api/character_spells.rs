//! The spells and powers of the player's character on Retail.
//!
//! The tables are the client's own (`sim_data::class_spells`, `sim_data::traits`). In the game
//! the server says which spells a character knows, so how the tables combine is INFERRED:
//! - A character knows its class line as far as its level and race go, the spells of its
//!   specialization, those of its applied talents, and what comes with any of these.
//! - A learned spell can take the place of another one, and so can an aura of a learned passive.
//!   The replaced spell stays known; the spell book shows the other one in its place.
//! Missing: racial spells, and flyouts, whose members are ordinary spells here.
use crate::c_api::trait_rules::{Build, TalentPoints, class_tree};
use crate::lua_api::SimState;
use crate::lua_api::game_data::RACE_DATA;
use crate::lua_api::globals::spellbook_data::{
    self, BLACKSMITHING_LINE, MINING_LINE, NEUTRAL_GENERAL_LINE, SkillLineData, SpellBookEntry,
};
use crate::lua_api::talent_state::TalentLoadoutState;
use crate::specializations::{SpecInfo, specs_for_class};
use sim_data::class_spells::{
    BASE_MANA, CLASS_LINES, Change, ClassLine, MAX_CHARGES_PASSIVES, MAX_POWER_PASSIVES, NUMBERS,
    POWERS, PRIMARY_POWER_PASSIVES, PowerBase, RACE_BITS, RECHARGE_PERCENT_PASSIVES,
    RECHARGE_TIME_PASSIVES, REPLACING_PASSIVES, SPEC_SPELLS, TAUGHT_SPELLS, is_passive,
};
use std::collections::HashMap;
use std::sync::{LazyLock, Mutex, PoisonError};

/// `Enum.PowerType.Mana`.
const MANA: u8 = 0;
/// No chain of replaced spells is this long: it only stops a circle in the data.
const LONGEST_CHAIN: usize = 8;
/// Single-Button Assistant: every specialization has it, and it casts one of the other spells.
const SINGLE_BUTTON_ASSISTANT: u32 = 1229376;

/// A power of the character, in the units that the UI shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Power {
    pub kind: i32,
    pub maximum: i32,
    /// What a new character has of it.
    pub start: i32,
    /// It is full at rest.
    pub starts_full: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Line {
    Class,
    Specialization,
    /// General and profession spells, which do not depend on the character.
    Fixed,
}

#[derive(Clone, Copy)]
struct Learned {
    line: Line,
    /// Rank of the talent that gives the spell; 1 for every other spell.
    rank: u32,
    is_talent: bool,
}

/// Changes of the charges in one category: more charges, milliseconds, factor of the time.
#[derive(Clone, Copy)]
struct ChargeChange {
    charges: i32,
    millis: i32,
    factor: f64,
}

impl Default for ChargeChange {
    fn default() -> Self {
        Self {
            charges: 0,
            millis: 0,
            factor: 1.0,
        }
    }
}

#[derive(Default)]
pub(crate) struct CharacterSpells {
    /// Lines of the spell book: general, class, specialization, the other specializations,
    /// professions (`Enum.SpellBookSkillLineIndex`).
    pub lines: Vec<SkillLineData>,
    pub class: u32,
    pub powers: Vec<Power>,
    /// Power type of the unit frame without a form.
    pub primary_power: i32,
    learned: HashMap<u32, Learned>,
    order: Vec<u32>,
    /// Spell to the learned spell that took its place; the last one learned wins.
    replaced_by: HashMap<u32, u32>,
    /// Learned spell to the spell whose place it took.
    replaces: HashMap<u32, u32>,
    /// Spell to the spell that an aura of a learned passive puts in its place.
    changed_by_aura: HashMap<u32, u32>,
    charge_changes: HashMap<u32, ChargeChange>,
}

/// Everything that the spells depend on.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct Character {
    spec: u32,
    level: u32,
    races: u64,
    talents: u64,
}

/// The spells and powers of the player's character as it is now.
/// Every character that a session has had stays in memory, because the readers of the spell
/// book keep references to its lines.
pub(crate) fn of(sim: &SimState) -> &'static CharacterSpells {
    static SEEN: LazyLock<Mutex<HashMap<Character, &'static CharacterSpells>>> =
        LazyLock::new(Default::default);
    static NOBODY: LazyLock<CharacterSpells> = LazyLock::new(|| {
        let mut nobody = CharacterSpells::default();
        nobody.learn_fixed_lines();
        nobody.lines = vec![NEUTRAL_GENERAL_LINE, BLACKSMITHING_LINE, MINING_LINE];
        nobody
    });
    let Some(spec) = sim.player_specialization() else {
        return &NOBODY;
    };
    let loadout = sim
        .talents
        .committed_loadout_state(sim.talents.active_config_id);
    let character = Character {
        spec: spec.id,
        level: sim.player.level.max(0) as u32,
        races: race_bits(sim.player.race_index),
        talents: loadout.map_or(0, fingerprint),
    };
    let mut seen = SEEN.lock().unwrap_or_else(PoisonError::into_inner);
    seen.entry(character).or_insert_with(|| {
        let none = TalentLoadoutState::default();
        let spells = CharacterSpells::new(spec, character, loadout.unwrap_or(&none));
        Box::leak(Box::new(spells))
    })
}

/// Equal for equal loadouts, whatever the order of their maps is. Action buttons ask for the
/// character's spells in every frame, so this has to be cheap.
fn fingerprint(loadout: &TalentLoadoutState) -> u64 {
    let pair = |(&node, &value): (&u32, &u32)| u64::from(node) << 32 | u64::from(value);
    let ranks = loadout.node_ranks.iter().map(pair).map(scrambled);
    let choices = loadout.node_selections.iter().map(pair);
    ranks
        .chain(choices.map(|choice| scrambled(!choice)))
        .fold(0, u64::wrapping_add)
}

/// Last step of the random number generator SplitMix64: every bit depends on all others.
fn scrambled(bits: u64) -> u64 {
    let bits = (bits ^ bits >> 30).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    let bits = (bits ^ bits >> 27).wrapping_mul(0x94d0_49bb_1331_11eb);
    bits ^ bits >> 31
}

/// Bits of the race in race masks. The simulator calls Earthen what the client calls EarthenDwarf.
pub(super) fn race_bits(race_index: usize) -> u64 {
    let file = RACE_DATA.get(race_index).map_or("", |race| race.1);
    RACE_BITS
        .iter()
        .filter(|(name, _)| !file.is_empty() && name.starts_with(file))
        .map(|(_, bits)| bits)
        .fold(0, |all, bits| all | bits)
}

/// `SpellCategory` of the charges, which several spells can share; 0 is a spell without charges.
pub(crate) fn charge_category(spell: u32) -> u32 {
    NUMBERS.get(&spell).map_or(0, |spell| spell.charge_category)
}

/// Level at which the class line or a specialization gives the spell; 0 is unknown.
pub(crate) fn learn_level(spell: u32) -> u32 {
    NUMBERS.get(&spell).map_or(0, |spell| spell.level.into())
}

/// The spell that a specialization of its own puts in the place of this one, or the spell itself.
pub(crate) fn override_in_spec(spec: u32, spell: u32) -> u32 {
    let spells = SPEC_SPELLS.get(&spec).copied().unwrap_or(&[]);
    spells
        .iter()
        .find(|(_, replaced)| *replaced == spell && spell != 0)
        .map_or(spell, |(new, _)| *new)
}

fn is_hidden(spell: u32) -> bool {
    NUMBERS.get(&spell).is_some_and(|spell| spell.hidden)
}

fn follow(links: &HashMap<u32, u32>, spell: u32) -> u32 {
    let mut end = spell;
    for _ in 0..LONGEST_CHAIN {
        match links.get(&end) {
            Some(&next) => end = next,
            None => break,
        }
    }
    end
}

/// Points of a change at a talent rank; a table ends with the points of all higher ranks.
fn points_at((_, points): &Change, rank: u32) -> i32 {
    let index = (rank.max(1) as usize).min(points.len());
    points.get(index - 1).copied().unwrap_or(0)
}

impl CharacterSpells {
    fn new(spec: &'static SpecInfo, character: Character, loadout: &TalentLoadoutState) -> Self {
        let class = CLASS_LINES.iter().find(|line| line.class == spec.class_id);
        let mut spells = Self {
            class: spec.class_id,
            ..Self::default()
        };
        spells.learn_fixed_lines();
        let mut future = Vec::new();
        for (spell, replaced, line) in given_by_level(class, spec, character.races) {
            if learn_level(spell) > character.level {
                future.push((spell, line));
            } else {
                spells.learn(spell, replaced, line, None);
            }
        }
        spells.learn_talents(spec, character.level, loadout);
        spells.apply_passives();
        if let Some(class) = class {
            spells.primary_power = spells.primary_power_of(class);
            spells.powers = spells.powers_of(class, character.level);
        }
        spells.lines = spells.book_lines(class, spec, &future);
        spells
    }

    fn learn_fixed_lines(&mut self) {
        for line in [&NEUTRAL_GENERAL_LINE, &BLACKSMITHING_LINE, &MINING_LINE] {
            for entry in line.spells {
                self.learn(entry.spell_id, 0, Line::Fixed, None);
            }
        }
    }

    fn learn_talents(&mut self, spec: &SpecInfo, level: u32, loadout: &TalentLoadoutState) {
        let Some(tree) = class_tree(spec.class_id) else {
            return;
        };
        let build = Build {
            spec: Some(spec.id),
            level,
            loadout,
        };
        let mut talents = build.talents(tree);
        // Hero talents build on the others, and those of a specialization on the class talents.
        talents.sort_by_key(|talent| talent.points as u32);
        for talent in talents {
            // INFERRED: no table says which line has the hero talents.
            let line = match talent.points {
                TalentPoints::Class => Line::Class,
                TalentPoints::Specialization | TalentPoints::Hero => Line::Specialization,
            };
            let definition = talent.definition;
            // The visible spell comes with the other one (SpellLearnSpell). INFERRED: also for
            // Holy Armaments, the only talent that has no such row.
            for spell in [definition.spell_id, definition.visible_spell_id] {
                self.learn(
                    spell,
                    definition.overrides_spell_id,
                    line,
                    Some(talent.rank),
                );
            }
        }
    }

    /// `talent` is the rank of the talent that gives the spell.
    fn learn(&mut self, spell: u32, replaced: u32, line: Line, talent: Option<u32>) {
        if spell == 0 {
            return;
        }
        if replaced != 0 && replaced != spell {
            self.replaced_by.insert(replaced, spell);
            self.replaces.insert(spell, replaced);
        }
        let rank = talent.unwrap_or(1);
        if let Some(known) = self.learned.get_mut(&spell) {
            known.rank = known.rank.max(rank);
            known.is_talent |= talent.is_some();
            return;
        }
        let learned = Learned {
            line,
            rank,
            is_talent: talent.is_some(),
        };
        self.learned.insert(spell, learned);
        self.order.push(spell);
        for &(taught, replaced) in TAUGHT_SPELLS.get(&spell).copied().unwrap_or(&[]) {
            self.learn(taught, replaced, line, talent);
        }
    }

    /// Passives that change other spells or their charges.
    fn apply_passives(&mut self) {
        for spell in &self.order {
            for &(old, new) in REPLACING_PASSIVES.get(spell).copied().unwrap_or(&[]) {
                self.changed_by_aura.insert(old, new);
            }
        }
        let mut changes: HashMap<u32, ChargeChange> = HashMap::new();
        for (category, points) in self.changes(&MAX_CHARGES_PASSIVES) {
            changes.entry(category).or_default().charges += points;
        }
        for (category, points) in self.changes(&RECHARGE_TIME_PASSIVES) {
            changes.entry(category).or_default().millis += points;
        }
        for (category, points) in self.changes(&RECHARGE_PERCENT_PASSIVES) {
            changes.entry(category).or_default().factor *= 1.0 + f64::from(points) / 100.0;
        }
        self.charge_changes = changes;
    }

    /// (what changes, points) of every learned passive in the table.
    fn changes(
        &self,
        table: &'static phf::Map<u32, &'static [Change]>,
    ) -> impl Iterator<Item = (u32, i32)> + '_ {
        self.order.iter().flat_map(move |spell| {
            let rank = self.learned[spell].rank;
            table
                .get(spell)
                .copied()
                .unwrap_or(&[])
                .iter()
                .map(move |change| (change.0, points_at(change, rank)))
        })
    }

    fn primary_power_of(&self, class: &ClassLine) -> i32 {
        self.order
            .iter()
            .filter_map(|spell| PRIMARY_POWER_PASSIVES.get(spell))
            .last()
            .copied()
            .unwrap_or(class.display_power)
            .into()
    }

    /// The powers of the class, also those that only another specialization uses: a Monk of any
    /// specialization has energy, chi and mana (measured), and other power types are 0, 0.
    fn powers_of(&self, class: &ClassLine, level: u32) -> Vec<Power> {
        let power = |base: &PowerBase| {
            let level = (level.max(1) as usize).min(BASE_MANA.len());
            let base_maximum = match base.power {
                MANA => BASE_MANA[level - 1],
                _ => base.maximum,
            };
            let more: i32 = self
                .changes(&MAX_POWER_PASSIVES)
                .filter(|(kind, _)| *kind == u32::from(base.power))
                .map(|(_, points)| points)
                .sum();
            let maximum = base_maximum + more;
            let starts_full = base.power == MANA || base.start == base.maximum && base.start > 0;
            Power {
                kind: base.power.into(),
                maximum,
                start: if starts_full { maximum } else { base.start },
                starts_full,
            }
        };
        class
            .powers
            .iter()
            .filter_map(|kind| POWERS.iter().find(|base| base.power == *kind))
            .map(power)
            .collect()
    }

    fn book_lines(
        &self,
        class: Option<&ClassLine>,
        spec: &'static SpecInfo,
        future: &[(u32, Line)],
    ) -> Vec<SkillLineData> {
        let of_class = self.book_entries(Line::Class, future);
        let mut of_spec = self.book_entries(Line::Specialization, future);
        // A talent can be both in the place of a class spell and a spell of its own (Wither).
        of_spec.retain(|entry| {
            !of_class
                .iter()
                .any(|class| class.spell_id == entry.spell_id)
        });
        let mut lines = vec![NEUTRAL_GENERAL_LINE];
        if let Some(class) = class {
            lines.push(SkillLineData {
                name: class.name,
                icon_id: class.icon,
                spec_id: None,
                off_spec_id: None,
                spells: of_class.leak(),
            });
        }
        lines.push(spec_line(spec, None, of_spec.leak()));
        for other in specs_for_class(spec.class_id).filter(|other| other.id != spec.id) {
            let spells = SPEC_SPELLS.get(&other.id).copied().unwrap_or(&[]);
            let mut entries: Vec<_> = spells
                .iter()
                .filter(|(spell, _)| !is_hidden(*spell))
                .map(|&(spell, _)| entry(spell, spell))
                .collect();
            entries.sort_by_key(book_order);
            lines.push(spec_line(other, Some(other.id as i32), entries.leak()));
        }
        lines.extend([BLACKSMITHING_LINE, MINING_LINE]);
        lines
    }

    fn book_entries(&self, line: Line, future: &[(u32, Line)]) -> Vec<SpellBookEntry> {
        let mut entries: Vec<_> = self
            .order
            .iter()
            .filter(|spell| self.learned[*spell].line == line && self.has_book_entry(**spell))
            .map(|&spell| {
                let base = self.base(spell);
                let action = if self.knows(base) { base } else { spell };
                entry(self.shown(spell), action)
            })
            .filter(|entry| !is_hidden(entry.spell_id))
            .collect();
        entries.sort_by_key(book_order);
        entries.dedup_by_key(|entry| entry.spell_id);
        let mut later: Vec<_> = future
            .iter()
            .filter(|(spell, future_line)| *future_line == line && !is_hidden(*spell))
            .map(|&(spell, _)| SpellBookEntry {
                is_future: true,
                ..entry(spell, spell)
            })
            .collect();
        later.sort_by_key(|entry| (learn_level(entry.spell_id), book_order(entry)));
        entries.extend(later);
        entries
    }

    /// A spell in whose place another learned spell is has no entry of its own, and neither has
    /// one that lost this place again to a third.
    fn has_book_entry(&self, spell: u32) -> bool {
        let lost_its_place = || {
            let place = self.replaces.get(&spell);
            place.is_some_and(|place| self.replaced_by.get(place) != Some(&spell))
        };
        !self.replaced_by.contains_key(&spell) && !lost_its_place()
    }

    /// `IsPlayerSpell`: also passive, hidden and replaced spells, but not what only an aura puts
    /// in the place of another spell (Blizzard_CooldownBroadcaster.lua:86).
    pub fn knows(&self, spell: u32) -> bool {
        self.learned.contains_key(&spell)
    }

    /// `C_SpellBook.IsSpellInSpellBook`. INFERRED: without overrides only what the book shows
    /// and the character has learned; with them also the replaced spell and an aura's spell.
    pub fn has_in_book(&self, spell: u32, include_overrides: bool) -> bool {
        self.entries().any(|entry| {
            if include_overrides {
                entry.spell_id == spell
                    || entry.action_id == spell
                    || self.knows(spell) && self.shown(spell) == entry.spell_id
            } else {
                entry.spell_id == spell && self.knows(spell)
            }
        })
    }

    /// What the character can use now, in the order of the book.
    fn entries(&self) -> impl Iterator<Item = &'static SpellBookEntry> + '_ {
        self.lines
            .iter()
            .filter(|line| line.off_spec_id.is_none())
            .flat_map(|line| line.spells)
            .filter(|entry| !entry.is_future)
    }

    pub fn is_talent(&self, spell: u32) -> bool {
        self.learned
            .get(&spell)
            .is_some_and(|spell| spell.is_talent)
    }

    /// The spell that the client shows in the place of this one, or the spell itself.
    pub fn shown(&self, spell: u32) -> u32 {
        let mut shown = spell;
        for _ in 0..LONGEST_CHAIN {
            // An aura changes the spell of a place, whichever spell has the place now.
            let next = [shown, self.base(shown)]
                .iter()
                .find_map(|spell| self.changed_by_aura.get(spell))
                .or_else(|| self.replaced_by.get(&shown));
            match next {
                Some(&next) if next != shown => shown = next,
                _ => break,
            }
        }
        shown
    }

    /// The spell whose place this learned one has, or the spell itself.
    fn base(&self, spell: u32) -> u32 {
        follow(&self.replaces, spell)
    }

    /// The spell whose place this one has, also if an aura puts it there, or the spell itself.
    pub fn original(&self, spell: u32) -> u32 {
        let base = self.base(spell);
        if base != spell {
            return base;
        }
        let places = self.changed_by_aura.iter();
        places
            .filter(|(old, new)| **new == spell && self.knows(**old))
            .map(|(old, _)| self.base(*old))
            .min()
            .unwrap_or(spell)
    }

    /// The spell that is now in the place that `spell` had for an earlier state of the character;
    /// None if the character has lost that place.
    pub fn successor(&self, before: &CharacterSpells, spell: u32) -> Option<u32> {
        let entry = before.entries().find(|entry| entry.spell_id == spell);
        if entry.is_none() && !before.knows(spell) {
            return Some(spell); // not one of the character's own spells
        }
        let place = entry.map_or_else(|| before.base(spell), |entry| entry.action_id);
        self.knows(place).then(|| self.shown(place))
    }

    /// Maximum and recharge time in seconds of a spell that has charges.
    pub fn charges(&self, spell: u32) -> Option<(u32, f64)> {
        let numbers = NUMBERS.get(&spell)?;
        let category = numbers.charge_category;
        if category == 0 {
            return None;
        }
        let change = self.charge_changes.get(&category);
        let maximum = i32::from(numbers.charges) + change.map_or(0, |change| change.charges);
        let millis =
            f64::from(numbers.recharge_ms) + change.map_or(0.0, |change| f64::from(change.millis));
        let seconds = millis.max(0.0) * change.map_or(1.0, |change| change.factor) / 1000.0;
        (maximum > 0).then_some((maximum as u32, seconds))
    }

    /// Spells for the action bars: what can be cast, class line first, in the order of the book.
    /// INFERRED: not the Single-Button Assistant.
    pub fn castable(&self) -> impl Iterator<Item = u32> + '_ {
        let castable = |line: usize| {
            let line = self
                .lines
                .get(line)
                .filter(|line| line.off_spec_id.is_none());
            line.into_iter()
                .flat_map(|line| line.spells)
                .filter(|entry| !entry.is_passive && !entry.is_future)
                .map(|entry| entry.spell_id)
                .filter(|spell| *spell != SINGLE_BUTTON_ASSISTANT)
        };
        castable(1).chain(castable(2))
    }
}

/// (spell, spell whose place it takes or 0, line) that the class and the specialization give.
fn given_by_level(
    class: Option<&'static ClassLine>,
    spec: &SpecInfo,
    races: u64,
) -> impl Iterator<Item = (u32, u32, Line)> {
    let class_spells = class.map_or(&[][..], |class| class.spells);
    let spec_spells = SPEC_SPELLS.get(&spec.id).copied().unwrap_or(&[]);
    class_spells
        .iter()
        .filter(move |(_, only)| *only == 0 || only & races != 0)
        .map(|&(spell, _)| (spell, 0, Line::Class))
        .chain(
            spec_spells
                .iter()
                .map(|&(spell, replaced)| (spell, replaced, Line::Specialization)),
        )
}

fn spec_line(
    spec: &SpecInfo,
    off_spec_id: Option<i32>,
    spells: &'static [SpellBookEntry],
) -> SkillLineData {
    SkillLineData {
        name: spec.name,
        icon_id: spec.icon_file_data_id,
        spec_id: Some(spec.id as i32),
        off_spec_id,
        spells,
    }
}

fn entry(spell_id: u32, action_id: u32) -> SpellBookEntry {
    SpellBookEntry {
        spell_id,
        action_id,
        is_passive: is_passive(spell_id),
        is_future: false,
    }
}

/// INFERRED: spells that can be cast come first, both groups by name. No table and no file of
/// the interface gives an order.
fn book_order(entry: &SpellBookEntry) -> (bool, &'static str, u32) {
    let name = spellbook_data::spell_metadata(entry.spell_id).map_or("", |(name, _, _)| name);
    (entry.is_passive, name, entry.spell_id)
}
