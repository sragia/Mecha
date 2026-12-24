#!/usr/bin/env python3
"""Generate the trait rule tables that `wow-cli generate traits` does not cover.

Input: the Trait*, SpecSetMember, SkillLine* and SharedString CSV exports in
data/db2/xptr-12.2.0.71601 (see traits-provenance.json there) and TraitSpells.csv,
the rows of Spell and SpellMisc that talents and other traits name.
Output: crates/sim-data/data/trait_rules.rs.

    python3 -I tools/gen_trait_rules.py [--csv-dir DIR] [--out FILE]
    python3 -I tools/gen_trait_rules.py --subset-spells Spell.csv SpellMisc.csv
"""
import argparse
import csv
import functools
import re
from collections import defaultdict
from pathlib import Path

ENGINE = Path(__file__).resolve().parent.parent
SUBTREE_SELECTION = 3


def rows(path):
    with open(path, encoding="utf-8-sig", newline="") as handle:
        return [
            {k: int(v) if re.fullmatch(r"-?\d+", v) else v for k, v in row.items()}
            for row in csv.DictReader(handle)
        ]


def text(value):
    escaped = (
        str(value).replace("\\", "\\\\").replace('"', '\\"').replace("\r", "\\r").replace("\n", "\\n")
    )
    return f'"{escaped}"'


def grouped(items, key, value, order=None):
    out = defaultdict(list)
    for row in sorted(items, key=lambda r: r[order]) if order else items:
        out[row[key]].append(row[value])
    return out


def class_trees(load):
    """Class -> talent tree: the class skill line's tree that has a hero choice node."""
    combat = {n["TraitTreeID"] for n in load("TraitNode") if n["Type"] == SUBTREE_SELECTION}
    trees = grouped(load("SkillLineXTraitTree"), "SkillLineID", "TraitTreeID")
    found = defaultdict(set)
    for row in load("SkillRaceClassInfo"):
        mask = row["ClassMask"]
        if mask <= 0 or mask & (mask - 1):
            continue
        found[mask.bit_length()].update(t for t in trees[row["SkillID"]] if t in combat)
    result = {c: t for c, t in found.items() if t}
    assert all(len(t) == 1 for t in result.values()), result
    return {c: next(iter(t)) for c, t in sorted(result.items())}


def node_costs(load, nodes):
    costs = {c["ID"]: (c["TraitCurrencyID"], c["Amount"]) for c in load("TraitCost")}
    groups = grouped(load("TraitNodeGroupXTraitNode"), "TraitNodeID", "TraitNodeGroupID")
    by_node = grouped(load("TraitNodeXTraitCost"), "TraitNodeID", "TraitCostID")
    by_group = grouped(load("TraitNodeGroupXTraitCost"), "TraitNodeGroupID", "TraitCostID")
    by_tree = grouped(load("TraitTreeXTraitCost"), "TraitTreeID", "TraitCostID")
    out = {}
    for node in nodes:
        ids = list(by_node[node["ID"]])
        for group in groups[node["ID"]]:
            ids += by_group[group]
        ids += by_tree[node["TraitTreeID"]]
        if ids:
            out[node["ID"]] = [costs[i] for i in dict.fromkeys(ids)]
    entries = grouped(load("TraitNodeEntryXTraitCost"), "TraitNodeEntryID", "TraitCostID")
    return out, {e: [costs[i] for i in ids] for e, ids in entries.items()}


def currency_sources(load):
    """Points a character gets from its level alone."""
    out = defaultdict(list)
    for row in load("TraitCurrencySource"):
        if row["QuestID"] or row["AchievementID"] or row["TraitNodeEntryID"] or row["SuperDistrictSetID"]:
            continue
        out[row["TraitCurrencyID"]].append((row["PlayerLevel"], row["Amount"]))
    return {k: sorted(v) for k, v in out.items()}


def starter_builds(load, trees):
    entries = defaultdict(list)
    for row in sorted(load("TraitTreeLoadoutEntry"), key=lambda r: r["OrderIndex"]):
        entries[row["TraitTreeLoadoutID"]].append(
            (row["SelectedTraitNodeID"], row["SelectedTraitNodeEntryID"], row["NumPoints"])
        )
    current = set(trees.values())
    out = {}
    for row in load("TraitTreeLoadout"):
        if row["TraitTreeID"] in current:
            assert row["ChrSpecializationID"] not in out, row
            out[row["ChrSpecializationID"]] = entries[row["ID"]]
    return out


def cond_tooltips(load):
    strings = {r["ID"]: r["String_lang"] for r in load("SharedString")}
    out = {}
    for cond in load("TraitCond"):
        value = strings.get(cond["SpendMoreSharedStringID"]) or strings.get(cond["FreeSharedStringID"])
        if value:
            out[cond["ID"]] = value
    return out


def trait_spells(load):
    spells = set()
    for row in load("TraitDefinition"):
        spells |= {row["SpellID"], row["OverridesSpellID"], row["VisibleSpellID"]}
    return spells - {0}


def subset_spells(load, spell_csv, misc_csv, out):
    wanted = trait_spells(load)
    csv.field_size_limit(1 << 30)
    misc = {}
    with open(misc_csv, encoding="utf-8-sig", newline="") as handle:
        for row in csv.DictReader(handle):
            if row["DifficultyID"] == "0" and int(row["SpellID"]) in wanted:
                misc[int(row["SpellID"])] = row
    with open(spell_csv, encoding="utf-8-sig", newline="") as src, open(out, "w", encoding="utf-8", newline="") as dst:
        writer = csv.writer(dst, lineterminator="\n")
        writer.writerow(["ID", "Name_lang", "NameSubtext_lang", "Description_lang", "SchoolMask", "SpellIconFileDataID"])
        for row in csv.DictReader(src):
            if int(row["ID"]) in wanted:
                extra = misc.get(int(row["ID"]), {})
                writer.writerow([row["ID"], row["Name_lang"], row["NameSubtext_lang"], row["Description_lang"],
                                 extra.get("SchoolMask", 1), extra.get("SpellIconFileDataID", 0)])


def known_spells():
    """Name, icon and description that the shared, older spell catalogs already have."""
    data = ENGINE / "crates/sim-data/data"
    source = (data / "spells.rs").read_text()
    pattern = r'\(\s*(\d+),\s*SpellInfo \{\s*name: "((?:[^"\\]|\\.)*)".*?icon_file_data_id: (\d+),\s*(school_mask.*?),?\s*\}'
    spells = {int(m[1]): (m[2], int(m[3]), " ".join(m[4].split())) for m in re.finditer(pattern, source, re.S)}
    described = {int(i) for i in re.findall(r'(\d+),\s*"', (data / "spell_descriptions.rs").read_text())}
    assert len(spells) > 5_000 and len(described) > 5_000, (len(spells), len(described))
    return spells, described


def spell_supplement(load):
    spells, described = known_spells()
    info, descriptions = [], []
    for row in load("TraitSpells"):
        spell = row["ID"]
        name = text(row["Name_lang"])
        if spell not in described and row["Description_lang"]:
            descriptions.append(row)
        icon = row["SpellIconFileDataID"]
        known = spells.get(spell)
        if known and known[:2] == (name[1:-1], icon):
            continue
        # Only name and icon come from the newer build; the rest is as known.
        rest = known[2] if known else f'school_mask: {row["SchoolMask"]}, implicit_target: 0, attributes_9: None'
        subtext = text(row["NameSubtext_lang"])
        info.append((spell, f"SpellInfo {{ name: {name}, subtext: {subtext}, icon_file_data_id: {icon}, {rest} }}"))
    return info, descriptions


def phf_map(name, kind, items):
    lines = [f"pub static {name}: phf::Map<u32, {kind}> = phf::phf_map! {{"]
    lines += [f"    {k}u32 => {v}," for k, v in sorted(items)]
    return "\n".join(lines + ["};", ""])


def pairs(values):
    return "&[" + ", ".join(f"({a}, {b})" for a, b in values) + "]"


def numbers(values):
    return "&[" + ", ".join(map(str, values)) + "]"


HEADER = """\
//! Trait rules that `traits.rs` leaves out, for the class talent trees and the
//! other trait systems. Do not edit: regenerate with tools/gen_trait_rules.py.
//! Source: Trait* and spell tables of client {build} (data/db2/xptr-{build}).

use crate::spells::SpellInfo;
"""


def generate(csv_dir, out):
    @functools.cache
    def load(table):
        return rows(csv_dir / f"{table}.csv")

    trees = class_trees(load)
    nodes = load("TraitNode")
    costs, entry_costs = node_costs(load, nodes)
    spec_sets = defaultdict(set)
    for row in load("SpecSetMember"):
        spec_sets[row["SpecSet"]].add(row["ChrSpecializationID"])
    entry_conds = grouped(load("TraitNodeEntryXTraitCond"), "TraitNodeEntryID", "TraitCondID")
    display = {c["ID"]: (c["CurrencyTypesID"], c["Icon"]) for c in load("TraitCurrency") if c["CurrencyTypesID"] or c["Icon"]}
    info, descriptions = spell_supplement(load)
    builds = starter_builds(load, trees)
    build = csv_dir.name.split("-", 1)[1]
    parts = [
        HEADER.format(build=build),
        "/// Class ID to its talent tree: SkillRaceClassInfo and SkillLineXTraitTree.\n"
        f"pub static CLASS_TREES: &[(u32, u32)] = {pairs(trees.items())};\n",
        "/// SpecSetMember: spec set to its specializations.\n"
        + phf_map("SPEC_SETS", "&'static [u32]", ((k, numbers(sorted(v))) for k, v in spec_sets.items())),
        "/// Node to (currency, amount) of one rank, from node, node group and tree costs.\n"
        + phf_map("NODE_COSTS", "&'static [(u32, u32)]", ((k, pairs(v)) for k, v in costs.items())),
        "/// Entry to (currency, amount), for entries with a price of their own.\n"
        + phf_map("ENTRY_COSTS", "&'static [(u32, u32)]", ((k, pairs(v)) for k, v in entry_costs.items())),
        "/// Currency to (player level, amount), for points that need nothing but the level.\n"
        + phf_map("LEVEL_SOURCES", "&'static [(u32, u32)]", ((k, pairs(v)) for k, v in currency_sources(load).items())),
        "/// Currency to (CurrencyTypes ID, icon FileDataID); 0 is none.\n"
        + phf_map("CURRENCY_DISPLAY", "(u32, u32)", ((k, f"({v[0]}, {v[1]})") for k, v in display.items())),
        "/// Entry to its own conditions.\n"
        + phf_map("ENTRY_CONDS", "&'static [u32]", ((k, numbers(v)) for k, v in entry_conds.items())),
        "/// Condition to its tooltip text.\n"
        + phf_map("COND_TOOLTIPS", "&'static str", ((k, text(v)) for k, v in cond_tooltips(load).items())),
        "/// Blizzard's starter build of each specialization, in purchase order:\n"
        "/// (node, chosen entry or 0, rank to reach). TraitTreeLoadout(Entry).\n"
        + phf_map("STARTER_BUILDS", "&'static [(u32, u32, u32)]",
                  ((k, "&[" + ", ".join(map(str, v)) + "]") for k, v in builds.items())),
        "/// Talent spells that the shared spell catalog lacks or has with older data.\n"
        + phf_map("SPELLS", "SpellInfo", info),
        phf_map("SPELL_DESCRIPTIONS", "&'static str", ((r["ID"], text(r["Description_lang"])) for r in descriptions)),
    ]
    out.write_text("\n".join(parts), encoding="utf-8")
    print(f"{out}: trees {trees}, {len(costs)} node costs, {len(builds)} starter builds, "
          f"{len(info)} spells, {len(descriptions)} descriptions")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--csv-dir", type=Path, default=ENGINE / "data/db2/xptr-12.2.0.71601")
    parser.add_argument("--out", type=Path, default=ENGINE / "crates/sim-data/data/trait_rules.rs")
    parser.add_argument("--subset-spells", nargs=2, type=Path, metavar=("SPELL", "SPELLMISC"))
    args = parser.parse_args()
    if args.subset_spells:
        def load(table):
            return rows(args.csv_dir / f"{table}.csv")
        subset_spells(load, *args.subset_spells, args.csv_dir / "TraitSpells.csv")
        return
    generate(args.csv_dir, args.out)


if __name__ == "__main__":
    main()
