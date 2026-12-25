#!/usr/bin/env python3
"""Generate the entries of the cooldown manager (C_CooldownViewer) of a client build.

    python3 -I tools/gen_cooldown_sets.py EXPORT_DIR... [--build BUILD]

EXPORT_DIR holds complete CSV exports, https://wago.tools/db2/<Table>/csv?build=<build>, of
CooldownSet, CooldownSetSpell, CooldownSetLinkedSpell, PlayerCondition and SpellEffect.
Writes crates/sim-data/data/cooldown_sets.rs.
"""
import argparse
import csv
from collections import defaultdict
from pathlib import Path

ENGINE = Path(__file__).resolve().parent.parent
OUTPUT = ENGINE / "crates/sim-data/data/cooldown_sets.rs"
BUILD = "12.2.0.71601"

# Enum.CooldownViewerCategory: the entries of these show a buff or a debuff.
AURA_CATEGORIES = {2, 3, 4, 6, 8}
# SpellEffect.Effect: APPLY_AURA, PERSISTENT_AREA_AURA and the area auras.
AURA_EFFECTS = {6, 27, 35, 65, 119, 128, 129, 143, 174, 202}
TARGET_CASTER = 1
USE_AS_TOOLTIP = 1  # Enum.CooldownSetLinkedSpellFlags
# Column of CooldownSetSpell without a public name: 0 and 1, only in rows of a tracked slot.
BUFF_SLOT = "Field_12_1_0_68209_009"
LINKED_FLAGS = "Field_11_1_5_59571_001"

HEADER = '''//! Entries of the cooldown manager (`C_CooldownViewer`).
//! Do not edit: regenerate with tools/gen_cooldown_sets.py.
//! Source: client {build}, CooldownSet, CooldownSetSpell, CooldownSetLinkedSpell,
//! PlayerCondition and SpellEffect.

pub struct CooldownSet {{
    /// `ChrSpecialization`; 0 is every specialization.
    pub spec: u32,
    /// Playable race bits and class bits of the characters that have the set; 0 is all of them.
    pub races: u64,
    pub classes: u32,
    /// In the order of the client.
    pub entries: &'static [CooldownEntry],
}}

pub struct CooldownEntry {{
    pub id: u32,
    pub source: Source,
    /// `Enum.CooldownViewerCategory`.
    pub category: u8,
    /// `Enum.CooldownSetSpellFlags`.
    pub flags: u8,
    pub aura: Aura,
    /// What a character needs to know, if that is not the spell itself.
    pub needs: Option<Needs>,
    pub linked: &'static [u32],
    /// The linked spell that gives the tooltip; 0 is none.
    pub tooltip: u32,
}}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {{
    Spell(u32),
    /// `SpellCategory`: potions, for example.
    Category(u32),
    /// Inventory slot, and which of the auras of its item; both from 1.
    Slot(u8, u8),
}}

/// Where the aura of an entry is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Aura {{
    None,
    Player,
    Target,
}}

/// `PlayerCondition`: known spells, own auras, and the client's bits that join them.
#[derive(Clone, Copy, Debug)]
pub struct Needs {{
    pub spells: &'static [u32],
    pub spell_logic: u32,
    pub auras: &'static [u32],
    pub aura_logic: u32,
}}

use Aura::{{None as N, Player as P, Target as T}};
use Source::{{Category, Slot, Spell}};

const fn e(
    id: u32, source: Source, category: u8, flags: u8, aura: Aura, needs: Option<Needs>, linked: &'static [u32],
    tooltip: u32,
) -> CooldownEntry {{
    CooldownEntry {{ id, source, category, flags, aura, needs, linked, tooltip }}
}}

const fn n(spells: &'static [u32], spell_logic: u32, auras: &'static [u32], aura_logic: u32) -> Option<Needs> {{
    Some(Needs {{ spells, spell_logic, auras, aura_logic }})
}}

pub static COOLDOWN_SETS: &[CooldownSet] = &[
'''


def table(folders, name):
    for folder in folders:
        path = folder / f"{name}.csv"
        if path.is_file() and path.stat().st_size > 1000:
            with open(path, encoding="utf-8-sig", newline="") as handle:
                yield from csv.DictReader(handle)
            return
    raise SystemExit(f"{name}.csv is in none of the folders")


def aura_targets(folders, spells):
    """Spell -> the first targets of its aura effects."""
    targets = defaultdict(list)
    for row in table(folders, "SpellEffect"):
        spell = int(row["SpellID"])
        if spell in spells and row["DifficultyID"] == "0" and int(row["Effect"]) in AURA_EFFECTS:
            targets[spell].append(int(row["ImplicitTarget_0"]))
    return targets


def aura_of(category, spell, linked, targets):
    """INFERRED: linked spells are the auras of an entry; without them it is the spell's own."""
    places = [place for aura in linked for place in targets.get(aura, [])] or targets.get(spell, [])
    if places:
        return "P" if places[0] == TARGET_CASTER else "T"
    return "P" if category in AURA_CATEGORIES else "N"


def numbers(row, column):
    values = [int(row[f"{column}_{index}"]) for index in range(4)]
    return [value for value in values if value]


def array(values):
    return "&[" + ", ".join(map(str, values)) + "]"


def needs_of(row):
    if row is None:
        return "None"
    spells, auras = numbers(row, "SpellID"), numbers(row, "AuraSpellID")
    if not spells and not auras:
        return "None"
    return f"n({array(spells)}, {row['SpellLogic']}, {array(auras)}, {row['AuraSpellLogic']})"


def source_of(row):
    if int(row["SpellID"]):
        return f"Spell({row['SpellID']})"
    if int(row["SpellCategoryID"]):
        return f"Category({row['SpellCategoryID']})"
    return f"Slot({int(row['EquipSlot']) + 1}, {int(row[BUFF_SLOT]) + 1})"


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("folders", nargs="+", type=Path)
    parser.add_argument("--build", default=BUILD)
    arguments = parser.parse_args()
    folders = arguments.folders

    linked = defaultdict(list)
    tooltips = {}
    for row in table(folders, "CooldownSetLinkedSpell"):
        entry = row["CooldownSetSpellID"]
        linked[entry].append(int(row["SpellID"]))
        if int(row[LINKED_FLAGS]) & USE_AS_TOOLTIP:
            tooltips.setdefault(entry, int(row["SpellID"]))
    entries = defaultdict(list)
    for row in table(folders, "CooldownSetSpell"):
        entries[row["CooldownSetID"]].append(row)
    conditions = {row["ID"]: row for row in table(folders, "PlayerCondition")}
    spells = {int(row["SpellID"]) for rows in entries.values() for row in rows}
    spells.update(spell for found in linked.values() for spell in found)
    targets = aura_targets(folders, spells)

    lines = [HEADER.format(build=arguments.build)]
    for chosen in table(folders, "CooldownSet"):
        rows = entries.get(chosen["ID"])
        if not rows:
            continue
        who = conditions.get(chosen["PlayerConditionID"], {})
        races = sum((int(who.get(f"RaceMasks_{word}", 0)) & 0xFFFFFFFF) << 32 * word for word in (0, 1))
        lines.append(
            f"    CooldownSet {{ spec: {chosen['ChrSpecialization']}, races: {races},"
            f" classes: {int(who.get('ClassMask', 0))}, entries: &[\n"
        )
        for row in sorted(rows, key=lambda row: (int(row["Category"]), int(row["OrderIndex"]), int(row["ID"]))):
            auras = linked[row["ID"]]
            category = int(row["Category"])
            lines.append(
                f"        e({row['ID']}, {source_of(row)}, {category}, {row['Flags']},"
                f" {aura_of(category, int(row['SpellID']), auras, targets)},"
                f" {needs_of(conditions.get(row['PlayerConditionID']))}, {array(auras)}, {tooltips.get(row['ID'], 0)}),\n"
            )
        lines.append("    ] },\n")
    lines.append("];\n")
    OUTPUT.write_text("".join(lines), encoding="utf-8")
    print(f"{OUTPUT}: {sum(map(len, entries.values()))} entries")


if __name__ == "__main__":
    main()
