#!/usr/bin/env python3
"""Generate the complete spell and item catalogs of a client build.

    python3 -I tools/gen_client_catalog.py EXPORT_DIR... [--build BUILD] [--out DIR] [--provenance FILE]

EXPORT_DIR holds complete CSV exports, https://wago.tools/db2/<Table>/csv?build=<build>, of
the tables in SPELL_TABLES, ITEM_TABLES and NAME_TABLES. They are too large for the repository (250 MB),
so the provenance file names their source and SHA-256 instead.

Writes item_class_names.rs, and client_spells.bin and client_items.bin, which
src/client_catalog.rs reads. The latter two have the same layout, all numbers little endian:

    4 bytes magic, u32 rows, u32 rows of the side table, u32 bytes of text
    rows x u32          IDs, ascending
    rows x record       see SPELL and ITEM
    side rows x record  see RANGE and STATS
    text                UTF-8, each string ends with a zero byte; offset 0 is ""
"""
import argparse
import csv
import functools
import hashlib
import json
import struct
from pathlib import Path

ENGINE = Path(__file__).resolve().parent.parent
BUILD = "12.2.0.71601"
SOURCE_URL = "https://wago.tools/db2/{table}/csv?build={build}"

SPELL_TABLES = ["Spell", "SpellMisc", "SpellEffect", "SpellCastTimes", "SpellDuration", "SpellRange", "SpellCooldowns"]
ITEM_TABLES = ["Item", "ItemSparse", "ItemAppearance", "ItemModifiedAppearance", "ItemSquishEra", "CurvePoint"]
NAME_TABLES = ["ItemClass", "ItemSubClass"]

# name, subtext, icon, Attributes_9, cast ms, cooldown ms, global cooldown ms, school mask,
# target of the first effect, row of the range table, 1 = the client has a SpellMisc row, use (below)
SPELL = struct.Struct("<IIIIIIHBBHBB")
RANGE = struct.Struct("<ffI")  # minimum, maximum, SpellRange.Flags (1 is melee)

# name, description, icon, sell price, stack, Flags_0, Flags_1, Flags_3, artifact, gem properties,
# shown level, level in the table, required level, row of the stats table, class, subclass,
# quality, inventory type, bonding, expansion (-3, no expansion, is 253 as in Lua), 3 socket types,
# 1 = has an ItemSparse row
ITEM = struct.Struct("<IIIIIIIIIIHHHHBBBBBBBBBB2x")
STATS = struct.Struct("<10H10h")

# What a spell can be cast on, from the targets of its effects (SpellEffect.ImplicitTarget).
# INFERRED: a spell with a harmful effect is not helpful, whatever else it does.
ON_ENEMIES, ON_FRIENDS, NEEDS_ENEMY, NEEDS_FRIEND = 1, 2, 4, 8
CHANNELED = 16  # cast ms is the length of the channel
HARMFUL_TARGETS = {2, 6, 15, 16, 24, 28, 53, 54, 93, 104, 129, 134}
HELPFUL_TARGETS = {1, 3, 4, 5, 20, 21, 27, 29, 30, 31, 33, 34, 35, 45, 56, 57, 58, 59, 118, 119, 121, 128, 132, 133, 136}
ONE_ENEMY, ONE_FRIEND, ANY_UNIT = {6, 53}, {21, 35, 45, 57, 118}, 25
FORCE_HARMFUL = 4096  # SpellEffect.EffectAttributes
CHANNEL_ATTRIBUTES = 0x44  # SpellMisc.Attributes_1

NO_ICON = 136243  # trade_engineering, what the client shows for a spell without a SpellMisc row
STAT_SLOTS = range(10)


def rows(folders, table, columns):
    """The named columns of every row, as strings, in table order."""
    csv.field_size_limit(1 << 30)
    with open(find(folders, table), encoding="utf-8-sig", newline="") as handle:
        reader = csv.reader(handle)
        header = next(reader)
        places = [header.index(column) for column in columns]
        for row in reader:
            yield [row[place] for place in places]


def find(folders, table):
    for folder in folders:
        path = folder / f"{table}.csv"
        if path.is_file():
            return path
    raise SystemExit(f"{table}.csv is in none of the folders")


class Text:
    def __init__(self):
        self.data = bytearray(b"\0")
        self.places = {"": 0}

    def add(self, string):
        place = self.places.get(string)
        if place is None:
            place = self.places[string] = len(self.data)
            self.data += string.encode().replace(b"\0", b"") + b"\0"
        return place


class Side:
    """A table of records that many rows share."""

    def __init__(self):
        self.rows = {}

    def add(self, record):
        return self.rows.setdefault(record, len(self.rows))


def write(path, magic, records, side, text):
    ids = sorted(records)
    with open(path, "wb") as out:
        out.write(magic + struct.pack("<III", len(ids), len(side.rows), len(text.data)))
        out.write(struct.pack(f"<{len(ids)}I", *ids))
        out.writelines(records[key] for key in ids)
        out.writelines(side.rows)
        out.write(text.data)
    return len(ids)


def unsigned(value):
    return int(value) & 0xFFFFFFFF


def use(targets, harmful):
    """What a spell can be cast on, from all targets of its effects."""
    harmful = harmful or bool(targets & HARMFUL_TARGETS)
    if ANY_UNIT in targets:
        return ON_ENEMIES | ON_FRIENDS
    if harmful:
        return ON_ENEMIES | (NEEDS_ENEMY if targets & ONE_ENEMY else 0)
    return (ON_FRIENDS if targets & HELPFUL_TARGETS else 0) | (NEEDS_FRIEND if targets & ONE_FRIEND else 0)


def spells(folders, out):
    lengths = {key: int(time) for key, time in rows(folders, "SpellDuration", ["ID", "Duration"])}
    base, channels = {}, {}  # rows of difficulty 0
    for spell, difficulty, icon, attributes, school, cast, reach, attributes_1, length in rows(folders, "SpellMisc", [
            "SpellID", "DifficultyID", "SpellIconFileDataID", "Attributes_9", "SchoolMask", "CastingTimeIndex", "RangeIndex",
            "Attributes_1", "DurationIndex"]):
        if difficulty == "0" and spell not in base:
            base[spell] = int(icon), unsigned(attributes), int(school), cast, reach
            if unsigned(attributes_1) & CHANNEL_ATTRIBUTES and lengths.get(length, 0) > 0:
                channels[spell] = lengths[length]
    first, targets, forced = {}, {}, set()
    for spell, difficulty, index, target, second, attributes in rows(folders, "SpellEffect", [
            "SpellID", "DifficultyID", "EffectIndex", "ImplicitTarget_0", "ImplicitTarget_1", "EffectAttributes"]):
        if difficulty == "0":
            if index == "0":
                first.setdefault(spell, int(target))
            targets.setdefault(spell, set()).update((int(target), int(second)))
            if unsigned(attributes) & FORCE_HARMFUL:
                forced.add(spell)
    cooldowns = {}
    for spell, difficulty, recovery, category, start in rows(folders, "SpellCooldowns", [
            "SpellID", "DifficultyID", "RecoveryTime", "CategoryRecoveryTime", "StartRecoveryTime"]):
        if difficulty == "0":
            cooldowns.setdefault(spell, (max(0, int(recovery), int(category)), max(0, int(start))))
    casts = {key: max(0, int(time)) for key, time in rows(folders, "SpellCastTimes", ["ID", "Base"])}
    side = Side()
    side.add(RANGE.pack(0, 0, 0))
    ranges = {key: side.add(RANGE.pack(float(low), float(high), int(flags)))
              for key, low, high, flags in rows(folders, "SpellRange", ["ID", "RangeMin_0", "RangeMax_0", "Flags"])}

    text, records = Text(), {}
    for spell, name, subtext in rows(folders, "Spell", ["ID", "Name_lang", "NameSubtext_lang"]):
        if not name:
            continue
        icon, attributes, school, cast, reach = base.get(spell, (NO_ICON, 0, 0, "", ""))
        cooldown, start = cooldowns.get(spell, (0, 0))
        time, flags = casts.get(cast, 0), use(targets.get(spell, set()), spell in forced)
        if not time and spell in channels:
            time, flags = channels[spell], flags | CHANNELED
        records[int(spell)] = SPELL.pack(
            text.add(name), text.add(subtext), icon, attributes, time, cooldown, min(start, 0xFFFF),
            school & 0xFF, min(first.get(spell, 0), 0xFF), ranges.get(reach, 0), spell in base, flags)
    return write(out / "client_spells.bin", b"MSP1", records, side, text)


def curve_reader(folders, wanted):
    points = {curve: [] for curve in wanted}
    for curve, x, y in rows(folders, "CurvePoint", ["CurveID", "Pos_0", "Pos_1"]):
        if curve in points:
            points[curve].append((float(x), float(y)))

    def value(curve, x):
        line = sorted(points[curve])
        if x <= line[0][0]:
            return line[0][1]
        for (left, low), (right, high) in zip(line, line[1:]):
            if x <= right:
                return low + (high - low) * (x - left) / (right - left)
        return line[-1][1]
    return value


def shown_level(folders):
    """Items from before an item level squish go through the curve of every later era."""
    eras = [(int(era), curve) for era, curve in rows(folders, "ItemSquishEra", ["ID", "CurveID"])]
    value = curve_reader(folders, {curve for _, curve in eras if curve != "0"})
    known = {}

    def level(raw, era):
        key = raw, max(era, 1)
        if key not in known:
            result = raw
            for later, curve in sorted(eras):
                if later > key[1] and curve != "0":
                    result = int(value(curve, result) + 0.5)
            known[key] = max(1, min(result, 1300)) if raw else 0
        return known[key]
    return level


def items(folders, out):
    icons = dict(rows(folders, "ItemAppearance", ["ID", "DefaultIconFileDataID"]))
    looks = {}
    for item, modifier, order, appearance in rows(folders, "ItemModifiedAppearance", [
            "ItemID", "ItemAppearanceModifierID", "OrderIndex", "ItemAppearanceID"]):
        key = int(modifier), int(order), appearance
        if item not in looks or key < looks[item]:
            looks[item] = key

    level, side, text = shown_level(folders), Side(), Text()
    nothing = side.add(STATS.pack(*[0] * 10, *[-1] * 10))
    stat_columns = [f"StatPercentEditor_{n}" for n in STAT_SLOTS] + [f"StatModifier_bonusStat_{n}" for n in STAT_SLOTS]
    plain = ["ID", "Display_lang", "Description_lang", "SellPrice", "Stackable", "Flags_0", "Flags_1", "Flags_3", "ArtifactID",
             "Gem_properties", "ItemLevel", "ItemSquishEraID", "RequiredLevel", "OverallQualityID", "Bonding", "ExpansionID",
             "SocketType_0", "SocketType_1", "SocketType_2"]
    sparse, stats = {}, {}
    for row in rows(folders, "ItemSparse", plain + stat_columns):
        values, numbers = row[:len(plain)], tuple(row[len(plain):])
        if numbers not in stats:
            parsed = [int(n) for n in numbers]
            stats[numbers] = side.add(STATS.pack(*[max(0, min(n, 0xFFFF)) for n in parsed[:10]], *parsed[10:]))
        sparse[values[0]] = values, stats[numbers]

    records = {}
    for item, kind, subclass, slot, icon in rows(folders, "Item", ["ID", "ClassID", "SubclassID", "InventoryType", "IconFileDataID"]):
        # The appearance of an equippable item has its picture; the item row often keeps an older one.
        look = looks.get(item)
        picture = (int(icons.get(look[2], 0)) if look else 0) or int(icon)
        head = int(kind), int(subclass), int(slot)
        found = sparse.get(item)
        if not found or not found[0][1]:
            records[int(item)] = ITEM.pack(0, 0, picture, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, nothing, head[0], head[1], 0, head[2],
                                           0, 0, 0, 0, 0, 0)
            continue
        (_, name, description, price, stack, flags_0, flags_1, flags_3, artifact, gem, raw, era, required, quality, bonding,
         expansion, *sockets), stat_row = found
        records[int(item)] = ITEM.pack(
            text.add(name), text.add(description), picture, unsigned(price), unsigned(stack), unsigned(flags_0),
            unsigned(flags_1), unsigned(flags_3), int(artifact), int(gem), level(int(raw), int(era)), int(raw),
            max(0, int(required)), stat_row, head[0], head[1], int(quality), head[2], int(bonding), int(expansion) & 0xFF,
            *map(int, sockets), 1)
    return write(out / "client_items.bin", b"MIT1", records, side, text)


def names(folders, out, build):
    classes = sorted((int(number), name) for number, name in rows(folders, "ItemClass", ["ClassID", "ClassName_lang"]))
    # The long name where there is one: "One-Handed Axes", not "Axe".
    subclasses = sorted((int(kind), int(number), long or short) for kind, number, long, short in rows(
        folders, "ItemSubClass", ["ClassID", "SubClassID", "VerboseName_lang", "DisplayName_lang"]))
    lines = [f"//! Names of the item classes and subclasses of client {build}.",
             "//! Do not edit: regenerate with tools/gen_client_catalog.py.", "",
             "pub static CLASSES: &[(i32, &str)] = &["]
    lines += [f"    ({number}, {json.dumps(name, ensure_ascii=False)})," for number, name in classes]
    lines += ["];", "", "pub static SUBCLASSES: &[(i32, i32, &str)] = &["]
    lines += [f"    ({kind}, {number}, {json.dumps(name, ensure_ascii=False)})," for kind, number, name in subclasses]
    (out / "item_class_names.rs").write_text("\n".join([*lines, "];", ""]), encoding="utf-8")
    return len(classes) + len(subclasses)


def digest(path):
    value = hashlib.sha256()
    with open(path, "rb") as handle:
        while block := handle.read(1 << 20):
            value.update(block)
    return value.hexdigest()


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("folders", nargs="+", type=Path, metavar="EXPORT_DIR")
    parser.add_argument("--build", default=BUILD)
    parser.add_argument("--out", type=Path, default=ENGINE / "crates/sim-data/data")
    parser.add_argument("--provenance", type=Path, default=ENGINE / f"data/db2/xptr-{BUILD}/client-catalog-provenance.json")
    args = parser.parse_args()
    record = {"build": args.build, "generator": "tools/gen_client_catalog.py", "sources": {}, "outputs": {}}
    class_names = functools.partial(names, build=args.build)
    for name, make, tables in (("client_spells.bin", spells, SPELL_TABLES), ("client_items.bin", items, ITEM_TABLES),
                               ("item_class_names.rs", class_names, NAME_TABLES)):
        count = make(args.folders, args.out)
        for table in tables:
            record["sources"][f"{table}.csv"] = {
                "url": SOURCE_URL.format(table=table, build=args.build), "sha256": digest(find(args.folders, table))}
        record["outputs"][name] = {"rows": count, "sha256": digest(args.out / name)}
        print(f"{name}: {count} rows, {(args.out / name).stat().st_size} bytes")
    args.provenance.write_text(json.dumps(record, indent=2) + "\n", encoding="utf-8")


if __name__ == "__main__":
    main()
