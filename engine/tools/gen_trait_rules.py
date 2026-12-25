#!/usr/bin/env python3
"""Generate the trait rule tables that `wow-cli generate traits` does not cover.

Input: the Trait*, SpecSetMember, SkillLine* and SharedString CSV exports in
data/db2/xptr-12.2.0.71601 (see traits-provenance.json there).
Output: crates/sim-data/data/trait_rules.rs.

    python3 -I tools/gen_trait_rules.py [--csv-dir DIR] [--out FILE]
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
//! Source: Trait* tables of client {build} (data/db2/xptr-{build}).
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
    ]
    out.write_text("\n".join(parts), encoding="utf-8")
    print(f"{out}: trees {trees}, {len(costs)} node costs, {len(builds)} starter builds")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--csv-dir", type=Path, default=ENGINE / "data/db2/xptr-12.2.0.71601")
    parser.add_argument("--out", type=Path, default=ENGINE / "crates/sim-data/data/trait_rules.rs")
    args = parser.parse_args()
    generate(args.csv_dir, args.out)


if __name__ == "__main__":
    main()
