#!/usr/bin/env python3
"""Generate the class, specialization and talent spells of the playable classes.

    python3 -I tools/gen_class_spells.py --subset EXPORT_DIR... [--csv-dir DIR]
    python3 -I tools/gen_class_spells.py [--csv-dir DIR] [--out FILE]

The first form reads complete CSV exports of one client build (and basemp.txt, the
game table with the mana per level) and writes what this generator needs of them to
DIR, data/db2/xptr-12.2.0.71601: small tables as they are, ClassSpell*.csv with the
rows of the spells that a player can learn, and spell_passive.bin with the passive
attribute of every spell of the client.
The second form writes crates/sim-data/data/class_spells.rs from DIR alone.
"""
import argparse
import csv
import functools
import hashlib
import json
import re
import shutil
from collections import defaultdict
from pathlib import Path

ENGINE = Path(__file__).resolve().parent.parent
DATA = ENGINE / "crates/sim-data/data"
SOURCE_URL = "https://wago.tools/db2/{table}/csv?build={build}"
MANA_URL = "https://wago.tools/api/casc/1391664?version={build}"

COPIED = ["ChrClasses", "ChrClassesXPowerTypes", "PowerType", "SpecializationSpells", "SpecializationSpellsDisplay",
          "SpellLearnSpell"]
PASSIVE, HIDDEN = 0x40, 0x80  # SpellMisc.Attributes_0: passive, do not display
MELEE = 1  # SpellRange.Flags

# SkillLineAbility.AcquireMethod: 2 is learned with the character's level. 4 is a
# quest reward, for example Metamorphosis or Fire Breath in the starting zones of the
# hero classes; every character that has the level has done those quests (INFERRED).
AUTOMATIC = {2, 4}

# Effect 6 applies an aura; EffectAura says which.
AURA_MAX_POWER = (35, 418)       # EffectMiscValue_0 is the power type
AURA_PRIMARY_POWER = 179         # EffectMiscValue_0 is the power type
AURA_REPLACE_SPELL = 332         # base points: new spell; EffectMiscValue_0: old spell, 0 is by class mask
AURA_MAX_CHARGES = 411           # EffectMiscValue_0 is the charge category, also below
AURA_RECHARGE_FLAT = 453         # milliseconds
AURA_RECHARGE_PERCENT = 454
AURAS = {*AURA_MAX_POWER, AURA_PRIMARY_POWER, AURA_REPLACE_SPELL, AURA_MAX_CHARGES, AURA_RECHARGE_FLAT, AURA_RECHARGE_PERCENT}

POWER_COLUMNS = ["OrderIndex", "ManaCost", "ManaPerSecond", "PowerCostPct", "PowerCostMaxPct", "PowerType",
                 "RequiredAuraSpellID", "OptionalCost"]


def rows(path, columns=None):
    csv.field_size_limit(1 << 30)
    with open(path, encoding="utf-8-sig", newline="") as handle:
        for row in csv.DictReader(handle):
            yield {k: int(row[k]) if re.fullmatch(r"-?\d+", row[k]) else row[k] for k in columns or row}


def write_rows(path, columns, items):
    with open(path, "w", encoding="utf-8", newline="") as handle:
        writer = csv.writer(handle, lineterminator="\n")
        writer.writerow(columns)
        writer.writerows(items)


def grouped(items, key):
    out = defaultdict(list)
    for row in items:
        out[row[key]].append(row)
    return out


def digest(path):
    return hashlib.sha256(Path(path).read_bytes()).hexdigest()


def player_classes(load):
    return [row for row in load("ChrClasses") if 1 <= row["ID"] <= 13]


def class_skill_lines(classes, skill_lines):
    """The skill line of a class has category 7 and the name of the class."""
    out = {}
    for row in classes:
        found = [s for s in skill_lines if s["CategoryID"] == 7 and s["DisplayName_lang"] == row["Name_lang"]]
        assert len(found) == 1, (row["Name_lang"], found)
        out[row["ID"]] = found[0]
    return out


def class_line_rows(abilities, line, class_id):
    """What the skill line gives every character of the class that has the level."""
    for row in abilities:
        if (row["SkillLine"] == line and row["AcquireMethod"] in AUTOMATIC
                and (row["ClassMask"] == 0 or row["ClassMask"] & 1 << (class_id - 1))):
            yield row


def display_spells(row):
    return [row[f"SpellID_{i}"] for i in range(6)]


def talent_definitions(load):
    """The definitions in the talent trees of the classes, hero trees included."""
    lines = {row["SkillID"]: row["ClassMask"].bit_length() for row in load("SkillRaceClassInfo")
             if row["ClassMask"] > 0 and not row["ClassMask"] & (row["ClassMask"] - 1)}
    choice = {row["TraitTreeID"] for row in load("TraitNode") if row["Type"] == 3}
    trees = {row["TraitTreeID"] for row in load("SkillLineXTraitTree") if row["SkillLineID"] in lines} & choice
    nodes = {row["ID"] for row in load("TraitNode") if row["TraitTreeID"] in trees}
    entries = {row["ID"]: row["TraitDefinitionID"] for row in load("TraitNodeEntry")}
    used = {entries.get(row["TraitNodeEntryID"]) for row in load("TraitNodeXTraitNodeEntry") if row["TraitNodeID"] in nodes}
    return [row for row in load("TraitDefinition") if row["ID"] in used and row["SpellID"]]


# --- first form: the subsets -------------------------------------------------------

def subset(exports, csv_dir):
    build = csv_dir.name.split("-", 1)[1]

    def export(name):
        return next(path for path in (Path(d) / name for d in exports) if path.exists())

    @functools.cache
    def full(table):
        return list(rows(export(f"{table}.csv")))

    def load(table):  # the trait tables are in the repository already
        return list(rows(csv_dir / f"{table}.csv"))

    provenance = {"build": build, "sources": {}, "derived": {}, "outputs": {}}
    for table in COPIED:
        shutil.copyfile(export(f"{table}.csv"), csv_dir / f"{table}.csv")
        provenance["sources"][f"{table}.csv"] = {
            "url": SOURCE_URL.format(table=table, build=build), "sha256": digest(csv_dir / f"{table}.csv")}

    def derived(name, columns, items, note, *inputs):
        write_rows(csv_dir / name, columns, items)
        provenance["derived"][name] = {"rows": note, "sha256": digest(csv_dir / name), "inputs": {
            f"{t}.csv": {"url": SOURCE_URL.format(table=t, build=build), "sha256": digest(export(f"{t}.csv"))}
            for t in inputs}}

    classes = [row for row in full("ChrClasses") if 1 <= row["ID"] <= 13]
    lines = class_skill_lines(classes, full("SkillLine"))
    line_ids = {row["ID"] for row in lines.values()}
    columns = ["ID", "SkillLine", "Spell", "ClassMask", "RaceMasks_0", "RaceMasks_1", "SupercedesSpell", "AcquireMethod", "Flags"]
    abilities = [row for row in full("SkillLineAbility") if row["SkillLine"] in line_ids]
    derived("ClassSkillLine.csv", ["ClassID", "ID", "DisplayName_lang", "SpellIconFileID"],
            [(c, r["ID"], r["DisplayName_lang"], r["SpellIconFileID"]) for c, r in lines.items()],
            "The skill line of each class: category 7, name of the class", "SkillLine", "ChrClasses")
    derived("ClassSkillLineAbility.csv", columns, [[row[c] for c in columns] for row in abilities],
            "Rows of the class skill lines", "SkillLineAbility")
    derived("PlayableRace.csv", ["ID", "ClientFileString", "PlayableRaceBit"],
            [(r["ID"], r["ClientFileString"], r["PlayableRaceBit"]) for r in full("ChrRaces") if r["PlayableRaceBit"] >= 0],
            "Races with a bit in race masks", "ChrRaces")

    definitions = talent_definitions(load)
    aura_columns = ["SpellID", "EffectIndex", "EffectAura", "EffectBasePointsF", "EffectMiscValue_0",
                    *[f"EffectSpellClassMask_{i}" for i in range(4)]]
    effects, targets = defaultdict(list), {}
    for row in rows(export("SpellEffect.csv"), [*aura_columns, "Effect", "DifficultyID", "ImplicitTarget_0"]):
        if row["DifficultyID"] == 0:
            if row["Effect"] == 6 and row["EffectAura"] in AURAS:
                effects[row["SpellID"]].append(row)
            if row["EffectIndex"] == 0:
                targets[row["SpellID"]] = row["ImplicitTarget_0"]
    wanted = {row["Spell"] for row in abilities if row["AcquireMethod"] in AUTOMATIC}
    specs = {row["ID"] for row in load("ChrSpecialization") if 1 <= row["ClassID"] <= 13}
    for row in full("SpecializationSpells"):
        if row["SpecID"] in specs:
            wanted |= {row["SpellID"], row["OverridesSpellID"]}
    for row in full("SpecializationSpellsDisplay"):
        wanted |= set(display_spells(row))
    for row in definitions:
        wanted |= {row["SpellID"], row["OverridesSpellID"], row["VisibleSpellID"]}
    taught = grouped(full("SpellLearnSpell"), "SpellID")
    queue = set(wanted)
    while queue:
        spell = queue.pop()
        more = {r[c] for r in taught[spell] for c in ("LearnSpellID", "OverridesSpellID")}
        more |= {int(float(e["EffectBasePointsF"])) for e in effects[spell] if e["EffectAura"] == AURA_REPLACE_SPELL}
        more |= {e["EffectMiscValue_0"] for e in effects[spell] if e["EffectAura"] == AURA_REPLACE_SPELL}
        queue |= more - wanted
        wanted |= more
    wanted -= {0}

    def by_spell(table):
        return {row["SpellID"]: row for row in full(table) if row["SpellID"] in wanted and row.get("DifficultyID", 0) == 0}

    categories, cooldowns, levels, options = map(by_spell, ("SpellCategories", "SpellCooldowns", "SpellLevels", "SpellClassOptions"))
    misc, passive = {}, set()
    for row in rows(export("SpellMisc.csv"), ["SpellID", "DifficultyID", "Attributes_0", "CastingTimeIndex", "RangeIndex",
                                              "SchoolMask", "SpellIconFileDataID"]):
        if row["DifficultyID"] == 0:
            if row["SpellID"] in wanted:
                misc[row["SpellID"]] = row
            if row["Attributes_0"] & PASSIVE:
                passive.add(row["SpellID"])
    cast = {row["ID"]: row["Base"] for row in full("SpellCastTimes")}
    ranges = {row["ID"]: row for row in full("SpellRange")}
    charges = {row["ID"]: row for row in full("SpellCategory")}
    out = []
    for row in rows(export("Spell.csv"), ["ID", "Name_lang", "NameSubtext_lang", "Description_lang"]):
        spell = row["ID"]
        if spell not in wanted:
            continue
        m, k, o = misc.get(spell, {}), cooldowns.get(spell, {}), options.get(spell, {})
        reach = ranges.get(m.get("RangeIndex"), {})
        category = categories.get(spell, {}).get("ChargeCategory", 0)
        pool = charges.get(category, {})
        out.append([
            spell, row["Name_lang"], row["NameSubtext_lang"], row["Description_lang"], m.get("SpellIconFileDataID", 0),
            m.get("SchoolMask", 1), m.get("Attributes_0", 0), levels.get(spell, {}).get("BaseLevel", 0),
            max(0, cast.get(m.get("CastingTimeIndex"), 0)), reach.get("RangeMin_0", 0), reach.get("RangeMax_0", 0),
            int(bool(int(reach.get("Flags", 0)) & MELEE)), max(k.get("RecoveryTime", 0), k.get("CategoryRecoveryTime", 0)),
            k.get("StartRecoveryTime", 0), category, pool.get("MaxCharges", 0), pool.get("ChargeRecoveryTime", 0),
            targets.get(spell, 0),
            o.get("SpellClassSet", 0), *[o.get(f"SpellClassMask_{i}", 0) for i in range(4)],
        ])
    derived("ClassSpell.csv", [
        "ID", "Name_lang", "NameSubtext_lang", "Description_lang", "SpellIconFileDataID", "SchoolMask", "Attributes_0",
        "BaseLevel", "CastTime", "RangeMin", "RangeMax", "Melee", "Cooldown", "GlobalCooldown", "ChargeCategory",
        "MaxCharges", "ChargeRecoveryTime", "ImplicitTarget", "ClassSet", "ClassMask_0", "ClassMask_1", "ClassMask_2", "ClassMask_3"],
        sorted(out), "Spells that a class line, a specialization, a talent or another such spell gives; "
        "rows with DifficultyID 0, indexes resolved, Cooldown is the longer of RecoveryTime and CategoryRecoveryTime, "
        "ImplicitTarget is ImplicitTarget_0 of the first effect",
        "Spell", "SpellMisc", "SpellEffect", "SpellLevels", "SpellCastTimes", "SpellRange", "SpellCooldowns", "SpellCategories",
        "SpellCategory", "SpellClassOptions")
    derived("ClassSpellAura.csv", aura_columns, sorted([e[c] for c in aura_columns] for spell in wanted for e in effects[spell]),
        "Effects of those spells that change powers, charges or other spells", "SpellEffect")
    derived("ClassSpellPower.csv", ["SpellID", *POWER_COLUMNS],
            sorted([row["SpellID"], *[row[c] for c in POWER_COLUMNS]] for row in full("SpellPower") if row["SpellID"] in wanted),
            "Costs of those spells", "SpellPower")
    ranked = [row for row in full("TraitDefinitionEffectPoints") if row["CurveID"]]
    of_definition = {row["ID"]: row["SpellID"] for row in definitions}
    points = grouped(rows(export("CurvePoint.csv"), ["CurveID", "Pos_0", "Pos_1"]), "CurveID")
    derived("ClassSpellRank.csv", ["TraitDefinitionID", "SpellID", "EffectIndex", "OperationType", "Rank", "Value"], sorted(
        [row["TraitDefinitionID"], of_definition[row["TraitDefinitionID"]], row["EffectIndex"], row["OperationType"], p["Pos_0"], p["Pos_1"]]
        for row in ranked if row["TraitDefinitionID"] in of_definition for p in points[row["CurveID"]]),
        "Effect points of talents by rank", "TraitDefinitionEffectPoints", "CurvePoint")

    header, *base = [line.split("\t") for line in export("basemp.txt").read_text().splitlines()]
    playable = [header.index(row["Name_lang"]) for row in classes]
    mana = [(int(float(row[0])), sorted({int(float(row[i])) for i in playable} - {0})) for row in base]
    assert all(len(values) == 1 for _, values in mana), "one mana value per level for every class with mana"
    write_rows(csv_dir / "BaseMana.csv", ["Level", "Mana"], [(level, values[0]) for level, values in mana])
    provenance["derived"]["BaseMana.csv"] = {
        "rows": "gametables/basemp.txt (FileDataID 1391664): every class has the same value or none",
        "sha256": digest(csv_dir / "BaseMana.csv"),
        "inputs": {"basemp.txt": {"url": MANA_URL.format(build=build), "sha256": digest(export("basemp.txt"))}}}

    bits = bytearray(max(passive) // 8 + 1)
    for spell in passive:
        bits[spell >> 3] |= 1 << (spell & 7)
    (DATA / "spell_passive.bin").write_bytes(bits)
    provenance["outputs"] = {
        "crates/sim-data/data/spell_passive.bin": {
            "tool": "tools/gen_class_spells.py --subset", "sha256": hashlib.sha256(bits).hexdigest(),
            "format": "one bit per spell ID, lowest bit first: SpellMisc.Attributes_0 & 0x40, DifficultyID 0",
            "inputs": {"SpellMisc.csv": {"url": SOURCE_URL.format(table="SpellMisc", build=build),
                                         "sha256": digest(export("SpellMisc.csv"))}}},
        "crates/sim-data/data/class_spells.rs": "python3 -I tools/gen_class_spells.py"}
    (csv_dir / "class-spells-provenance.json").write_text(json.dumps(provenance, indent=2) + "\n")
    print(f"{csv_dir}: {len(out)} spells, {len(abilities)} class line rows, {len(definitions)} talent definitions, "
          f"{len(passive)} passive spells of the client")


# --- second form: the Rust tables --------------------------------------------------

def text(value):
    escaped = str(value).replace("\\", "\\\\").replace('"', '\\"').replace("\r", "\\r").replace("\n", "\\n")
    return f'"{escaped}"'


def number(value):
    """A float literal without a needless fraction."""
    return f"{float(value):.6f}".rstrip("0").rstrip(".") + "_f32"


def listed(values):
    return "&[" + ", ".join(map(str, values)) + "]"


def phf_map(name, kind, items):
    lines = [f"pub static {name}: phf::Map<u32, {kind}> = phf::phf_map! {{"]
    lines += [f"    {k}u32 => {v}," for k, v in sorted(items)]
    return "\n".join(lines + ["};", ""])


def catalogued():
    """Name, icon and target that the shared, older catalogs and the talent rules already have."""
    pattern = r'(\d+)(?:u32 =>|,)\s*SpellInfo \{\s*name: "((?:[^"\\]|\\.)*)".*?icon_file_data_id: (\d+),.*?implicit_target: (\d+),'
    spells, described = {}, set()
    for name, table in (("spells.rs", None), ("trait_rules.rs", "SPELL_DESCRIPTIONS")):
        source = (DATA / name).read_text()
        spells.update({int(m[1]): (m[2], int(m[3]), int(m[4])) for m in re.finditer(pattern, source, re.S)})
        if table:
            described |= {int(i) for i in re.findall(r"^    (\d+)u32 => ", source.split(f"static {table}")[1], re.M)}
    described |= {int(i) for i in re.findall(r'(\d+),\s*"', (DATA / "spell_descriptions.rs").read_text())}
    assert len(spells) > 5_000 and len(described) > 5_000, (len(spells), len(described))
    return spells, described


def catalogued_costs():
    source = (DATA / "spell_power.rs").read_text()
    out = {}
    for m in re.finditer(r"static SPELL_POWER_(\d+): \[SpellPowerCost; \d+\] = \[(.*?)\];", source, re.S):
        out[int(m[1])] = [tuple(float(v) for v in re.findall(r": (-?[\d.]+?)(?:_f32)?,", cost)) for cost in m[2].split("SpellPowerCost {")[1:]]
    assert len(out) > 400, len(out)
    return out


def cost_values(row):
    return tuple(row[c] for c in ("PowerType", "ManaCost", "PowerCostPct", "PowerCostMaxPct", "ManaPerSecond",
                                  "RequiredAuraSpellID", "OptionalCost"))


def cost_literal(row):
    power, cost, pct, max_pct, per_second, aura, optional = cost_values(row)
    return (f"SpellPowerCost {{ power_type: {power}, mana_cost: {cost}, cost_pct: {number(pct)}, cost_max_pct: {number(max_pct)}, "
            f"cost_per_sec: {number(per_second)}, required_aura_id: {aura}, optional_cost: {optional} }}")


def rank_points(aura, ranks):
    """Points of each rank. TraitDefinitionEffectPoints: operation 0 sets them, 1 multiplies."""
    base = float(aura["EffectBasePointsF"])
    curve = ranks.get((aura["SpellID"], aura["EffectIndex"]))
    if not curve:
        return [round(base)]
    operation, values = curve
    return [round(base * value if operation == 1 else value) for value in values]


def replaced_by_mask(aura, spells):
    """The class spells that a replacement by class mask means: same class set, shared bit."""
    own = next(s for s in spells if s["ID"] == aura["SpellID"])
    new = round(float(aura["EffectBasePointsF"]))
    return [s["ID"] for s in spells if s["ClassSet"] == own["ClassSet"] and s["ID"] != new and any(
        s[f"ClassMask_{i}"] & aura[f"EffectSpellClassMask_{i}"] for i in range(4))]


HEADER = """\
//! Class, specialization and talent spells of the playable classes, and their powers.
//! Do not edit: regenerate with tools/gen_class_spells.py.
//! Source: client {build} (data/db2/xptr-{build}, class-spells-provenance.json).

use crate::spell_power::SpellPowerCost;
use crate::spells::SpellInfo;

/// What every character of a class has.
pub struct ClassLine {{
    pub class: u32,
    pub name: &'static str,
    pub icon: u32,
    /// Power type that the unit frame shows unless a known spell changes it.
    pub display_power: u8,
    /// Power types that the class has, in table order.
    pub powers: &'static [u8],
    /// (spell, playable race bits or 0 for all), learned by level.
    pub spells: &'static [(u32, u64)],
}}

/// Base values of a power type, in the units that the UI shows.
pub struct PowerBase {{
    pub power: u8,
    pub token: &'static str,
    pub maximum: i32,
    /// What a character starts with.
    pub start: i32,
    /// The client counts in units of 1 / divisor.
    pub divisor: i32,
}}

pub struct SpellNumbers {{
    /// Level at which a character learns it; 0 is none.
    pub level: u16,
    /// The spell book does not show it.
    pub hidden: bool,
    pub cast_ms: u32,
    pub range: (f32, f32),
    pub melee: bool,
    pub cooldown_ms: u32,
    pub global_cooldown_ms: u32,
    /// Category that holds the charges; 0 is none.
    pub charge_category: u32,
    pub charges: u8,
    pub recharge_ms: u32,
}}

/// (what changes, points of rank 1, 2, ...); the last value also counts for higher ranks.
pub type Change = (u32, &'static [i32]);

const fn numbers(
    level: u16, hidden: bool, cast_ms: u32, range: (f32, f32), melee: bool, cooldown_ms: u32, global_cooldown_ms: u32,
    (charge_category, charges, recharge_ms): (u32, u8, u32),
) -> SpellNumbers {{
    SpellNumbers {{ level, hidden, cast_ms, range, melee, cooldown_ms, global_cooldown_ms, charge_category, charges, recharge_ms }}
}}

/// One bit per spell of the client: SpellMisc.Attributes_0 & 0x40.
static PASSIVE: &[u8] = include_bytes!("spell_passive.bin");

pub fn is_passive(spell: u32) -> bool {{
    PASSIVE.get(spell as usize / 8).is_some_and(|bits| bits >> (spell % 8) & 1 == 1)
}}
"""


def generate(csv_dir, out):
    @functools.cache
    def load(table):
        return list(rows(csv_dir / f"{table}.csv"))

    build = csv_dir.name.split("-", 1)[1]
    spells = load("ClassSpell")
    known = {row["ID"] for row in spells}
    classes = player_classes(load)
    lines = {row["ClassID"]: row for row in load("ClassSkillLine")}
    powers = grouped(load("ChrClassesXPowerTypes"), "ClassID")
    abilities = load("ClassSkillLineAbility")

    class_lines = []
    for row in classes:
        line = lines[row["ID"]]
        given = dict.fromkeys((a["Spell"], (a["RaceMasks_0"] & 0xFFFFFFFF) | (a["RaceMasks_1"] & 0xFFFFFFFF) << 32)
                              for a in sorted(class_line_rows(abilities, line["ID"], row["ID"]), key=lambda a: a["ID"]))
        class_lines.append(
            f'    ClassLine {{ class: {row["ID"]}, name: {text(row["Name_lang"])}, icon: {line["SpellIconFileID"]}, '
            f'display_power: {row["DisplayPower"]}, powers: {listed(p["PowerType"] for p in powers[row["ID"]])}, '
            f"spells: {listed(f'({s}, {m:#x})' if m else f'({s}, 0)' for s, m in given if s in known)} }},")

    specs = {row["ID"] for row in load("ChrSpecialization") if 1 <= row["ClassID"] <= 13}
    of_spec = grouped(sorted(load("SpecializationSpells"), key=lambda r: (r["DisplayOrder"], r["ID"])), "SpecID")
    spec_spells = [(spec, listed(dict.fromkeys(f"({r['SpellID']}, {r['OverridesSpellID']})" for r in of_spec[spec] if r["SpellID"] in known)))
                   for spec in specs if of_spec[spec]]
    taught = grouped((r for r in load("SpellLearnSpell") if r["SpellID"] in known), "SpellID")

    ranks = {}
    for (spell, effect, operation, _), values in sorted(
            functools.reduce(lambda d, r: d[(r["SpellID"], r["EffectIndex"], r["OperationType"], r["TraitDefinitionID"])].append(r) or d,
                             load("ClassSpellRank"), defaultdict(list)).items()):
        by_rank = sorted((r["Rank"], float(r["Value"])) for r in values)
        ranks.setdefault((spell, effect), (operation, [value for _, value in by_rank]))
    passive = {row["ID"] for row in spells if row["Attributes_0"] & PASSIVE}
    auras = [a for a in load("ClassSpellAura") if a["SpellID"] in passive]
    divisor = {row["PowerTypeEnum"]: max(1, row["DisplayModifier"]) for row in load("PowerType")}

    def changes(wanted, points=lambda a: rank_points(a, ranks)):
        found = defaultdict(list)
        for a in auras:
            if a["EffectAura"] in wanted:
                found[a["SpellID"]].append(f"({a['EffectMiscValue_0']}, {listed(points(a))})")
        return ((spell, listed(values)) for spell, values in found.items())

    replaced = defaultdict(list)
    for a in auras:
        if a["EffectAura"] == AURA_REPLACE_SPELL:
            new = round(float(a["EffectBasePointsF"]))
            for old in [a["EffectMiscValue_0"]] if a["EffectMiscValue_0"] else replaced_by_mask(a, spells):
                replaced[a["SpellID"]].append(f"({old}, {new})")

    def base(row):
        unit = divisor[row["PowerTypeEnum"]]
        return (f'    PowerBase {{ power: {row["PowerTypeEnum"]}, token: {text(row["NameGlobalStringTag"])}, '
                f'maximum: {row["MaxBasePower"] // unit}, start: {row["DefaultPower"] // unit}, divisor: {unit} }},')

    shared, described = catalogued()
    info = []
    for row in spells:
        name = text(row["Name_lang"])
        if shared.get(row["ID"]) != (name[1:-1], row["SpellIconFileDataID"], row["ImplicitTarget"]):
            info.append((row["ID"], f'SpellInfo {{ name: {name}, subtext: {text(row["NameSubtext_lang"])}, '
                         f'icon_file_data_id: {row["SpellIconFileDataID"]}, school_mask: {row["SchoolMask"]}, '
                         f'implicit_target: {row["ImplicitTarget"]}, attributes_9: None }}'))
    descriptions = [(row["ID"], text(row["Description_lang"])) for row in spells
                    if row["Description_lang"] and row["ID"] not in described]
    costs, old_costs = [], catalogued_costs()
    for spell, items in grouped(sorted(load("ClassSpellPower"), key=lambda r: r["OrderIndex"]), "SpellID").items():
        if [tuple(map(float, cost_values(r))) for r in items] != old_costs.get(spell):
            costs.append((spell, listed(map(cost_literal, items))))
    gone = sorted(s for s in known & set(old_costs) if s not in {r["SpellID"] for r in load("ClassSpellPower")})
    costs += [(spell, "&[]") for spell in gone]

    def value(row):
        flags = (str(bool(row["Attributes_0"] & HIDDEN)).lower(), str(bool(row["Melee"])).lower())
        return (f'numbers({row["BaseLevel"]}, {flags[0]}, {row["CastTime"]}, ({number(row["RangeMin"])}, {number(row["RangeMax"])}), '
                f'{flags[1]}, {row["Cooldown"]}, {row["GlobalCooldown"]}, '
                f'({row["ChargeCategory"]}, {row["MaxCharges"]}, {row["ChargeRecoveryTime"]}))')

    race_bits = defaultdict(int)  # a race of both factions has an ID and a bit for each
    for row in load("PlayableRace"):
        race_bits[row["ClientFileString"]] |= 1 << row["PlayableRaceBit"]
    races = ", ".join(f"({text(name)}, {bits:#x})" for name, bits in race_bits.items())
    mana = [row["Mana"] for row in sorted(load("BaseMana"), key=lambda r: r["Level"])]
    parts = [
        HEADER.format(build=build),
        "/// ChrClasses, ChrClassesXPowerTypes and the class skill lines (SkillLineAbility).\n"
        "pub static CLASS_LINES: &[ClassLine] = &[\n" + "\n".join(class_lines) + "\n];\n",
        "/// SpecializationSpells: specialization to (spell, spell that it replaces or 0).\n"
        + phf_map("SPEC_SPELLS", "&'static [(u32, u32)]", spec_spells),
        "/// SpecializationSpellsDisplay: sample spells of a specialization.\n"
        + phf_map("SPEC_DISPLAY_SPELLS", "&'static [u32]", (
            (row["SpecializationID"], listed(display_spells(row))) for row in load("SpecializationSpellsDisplay"))),
        "/// SpellLearnSpell: spell to (spell that comes with it, spell that this replaces or 0).\n"
        + phf_map("TAUGHT_SPELLS", "&'static [(u32, u32)]",
                  ((s, listed(f"({r['LearnSpellID']}, {r['OverridesSpellID']})" for r in v)) for s, v in taught.items())),
        f"/// Aura {AURA_REPLACE_SPELL} of passive spells: passive to (old spell, new spell).\n"
        + phf_map("REPLACING_PASSIVES", "&'static [(u32, u32)]", ((s, listed(dict.fromkeys(v))) for s, v in replaced.items())),
        f"/// Aura {AURA_PRIMARY_POWER} of passive spells: the power that the unit frame shows.\n"
        + phf_map("PRIMARY_POWER_PASSIVES", "u8", ((a["SpellID"], a["EffectMiscValue_0"]) for a in auras if a["EffectAura"] == AURA_PRIMARY_POWER)),
        "/// Auras 35 and 418 of passive spells: more of a power, in the units that the UI shows.\n"
        + phf_map("MAX_POWER_PASSIVES", "&'static [Change]", changes(
            AURA_MAX_POWER, lambda a: [p // divisor[a["EffectMiscValue_0"]] for p in rank_points(a, ranks)])),
        f"/// Auras {AURA_MAX_CHARGES}, {AURA_RECHARGE_FLAT} and {AURA_RECHARGE_PERCENT} of passive spells, by charge category.\n"
        + phf_map("MAX_CHARGES_PASSIVES", "&'static [Change]", changes({AURA_MAX_CHARGES})),
        "/// Milliseconds.\n" + phf_map("RECHARGE_TIME_PASSIVES", "&'static [Change]", changes({AURA_RECHARGE_FLAT})),
        phf_map("RECHARGE_PERCENT_PASSIVES", "&'static [Change]", changes({AURA_RECHARGE_PERCENT})),
        "/// PowerType, one row per number of Enum.PowerType.\npub static POWERS: &[PowerBase] = &[\n" + "\n".join(
            base(row) for row in sorted(load("PowerType"), key=lambda r: r["PowerTypeEnum"]) if row["PowerTypeEnum"] >= 0) + "\n];\n",
        "/// Maximum mana of every class that has mana, by level: the game table basemp.\n"
        f"pub static BASE_MANA: &[i32] = {listed(mana)};\n",
        f"/// ChrRaces: file name of a race to its bits in race masks.\npub static RACE_BITS: &[(&str, u64)] = &[{races}];\n",
        phf_map("NUMBERS", "SpellNumbers", ((row["ID"], value(row)) for row in spells)),
        "/// Names, descriptions and costs that the older shared catalogs lack or have differently.\n"
        + phf_map("SPELLS", "SpellInfo", info),
        phf_map("SPELL_DESCRIPTIONS", "&'static str", descriptions),
        phf_map("SPELL_POWER", "&'static [SpellPowerCost]", costs),
    ]
    out.write_text("\n".join(parts), encoding="utf-8")
    print(f"{out}: {len(class_lines)} classes, {len(spec_spells)} specializations, {len(spells)} spells, {len(info)} names, "
          f"{len(descriptions)} descriptions, {len(costs)} costs ({len(gone)} without a cost now)")


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--csv-dir", type=Path, default=ENGINE / "data/db2/xptr-12.2.0.71601")
    parser.add_argument("--out", type=Path, default=DATA / "class_spells.rs")
    parser.add_argument("--subset", nargs="+", type=Path, metavar="EXPORT_DIR")
    args = parser.parse_args()
    if args.subset:
        subset(args.subset, args.csv_dir)
    generate(args.csv_dir, args.out)


if __name__ == "__main__":
    main()
