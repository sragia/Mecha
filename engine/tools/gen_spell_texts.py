#!/usr/bin/env python3
"""Generate the descriptions of every spell of a client build, with the numbers and costs behind them.

    python3 -I tools/gen_spell_texts.py EXPORT_DIR... [--build BUILD]

EXPORT_DIR holds complete CSV exports, https://wago.tools/db2/<Table>/csv?build=<build>, of the
tables in TABLES. Only rows of difficulty 0 are used.

Writes crates/sim-data/data/client_spell_texts.bin, which src/client_spell_texts.rs reads. All
numbers are little endian:

    4 bytes magic, u32 blocks
    blocks x (u32 last spell ID of the block, u32 end of the block in the data)
    data: each block is a zlib stream of up to BLOCK spells, ascending

A spell is a SPELL record, then its effects (EFFECT), its costs (COST) and three texts: the
description, the text of the aura, and the variables that both use. A text is a u32 length and UTF-8.
"""
import argparse
import json
import re
import struct
import sys
import zlib
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))  # python3 -I leaves it out
from gen_client_catalog import BUILD, ENGINE, SOURCE_URL, digest, find, rows

TABLES = ["Spell", "SpellEffect", "SpellMisc", "SpellDuration", "SpellRadius", "SpellAuraOptions", "SpellProcsPerMinute",
          "SpellTargetRestrictions", "SpellDescriptionVariables", "SpellXDescriptionVariables", "SpellPower"]
BLOCK = 128

# ID, duration in ms (-1 = until canceled), time between procs in ms, procs per minute, stacks,
# proc charges, targets, proc chance, effects, costs
SPELL = struct.Struct("<IiIfHHHBBB")
# base points, coefficients of spell power, of attack power and of the scaling class, variance,
# points per resource, amplitude, amplitude per jump, radius, largest radius, time between ticks
# in ms, misc value, Effect, EffectAura, chain targets, scaling class, EffectIndex
EFFECT = struct.Struct("<ffffffffffIiHHHbB")
# amount, percent of the base mana, percent of the maximum power, per second, aura that must be
# active, optional amount, power type
COST = struct.Struct("<ifffIib")

REFERENCE = re.compile(r"\$(?:[/*][\d.]+;)?(?:@[a-z]+)?(\d+)")


def number(text):
    return int(float(text or 0))


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("folders", nargs="+", type=Path, metavar="EXPORT_DIR")
    parser.add_argument("--build", default=BUILD)
    args = parser.parse_args()
    read = lambda table, *columns: rows(args.folders, table, list(columns))

    texts = {int(spell): (cast, aura) for spell, cast, aura in read("Spell", "ID", "Description_lang", "AuraDescription_lang")}
    sources = {key: text for key, text in read("SpellDescriptionVariables", "ID", "Variables")}
    variables = {int(spell): sources.get(key, "") for spell, key in read("SpellXDescriptionVariables", "SpellID", "SpellDescriptionVariablesID")}

    costs = {}
    for spell, order, kind, *amounts in read(
            "SpellPower", "SpellID", "OrderIndex", "PowerType", "ManaCost", "PowerCostPct", "PowerCostMaxPct", "PowerPctPerSecond",
            "ManaPerSecond", "RequiredAuraSpellID", "OptionalCost"):
        flat, percent, of_maximum, percent_per_second, per_second, aura, optional = map(float, amounts)
        record = COST.pack(int(flat), percent, of_maximum, percent_per_second or per_second, int(aura), int(optional), int(kind))
        costs.setdefault(int(spell), []).append((int(order), record))

    wanted = {spell for spell, pair in texts.items() if any(pair)} | set(costs)
    for spell in list(wanted):
        for text in (*texts.get(spell, ()), variables.get(spell, "")):
            wanted.update(map(int, REFERENCE.findall(text)))
    wanted &= set(texts)

    lengths = {key: int(time) for key, time in read("SpellDuration", "ID", "Duration")}
    radii = {key: float(radius) for key, radius in read("SpellRadius", "ID", "Radius")}
    rates = {key: float(rate) for key, rate in read("SpellProcsPerMinute", "ID", "BaseProcRate")}
    times, procs, targets, effects = {}, {}, {}, {}
    for spell, difficulty, length in read("SpellMisc", "SpellID", "DifficultyID", "DurationIndex"):
        if difficulty == "0":
            times.setdefault(int(spell), lengths.get(length, 0))
    for spell, difficulty, stacks, recovery, chance, charges, rate in read(
            "SpellAuraOptions", "SpellID", "DifficultyID", "CumulativeAura", "ProcCategoryRecovery", "ProcChance", "ProcCharges",
            "SpellProcsPerMinuteID"):
        if difficulty == "0":
            procs.setdefault(int(spell), (max(0, int(recovery)), rates.get(rate, 0.0), min(int(stacks), 0xFFFF),
                                          min(max(0, int(charges)), 0xFFFF), min(max(0, int(chance)), 0xFF)))
    for spell, difficulty, most in read("SpellTargetRestrictions", "SpellID", "DifficultyID", "MaxTargets"):
        if difficulty == "0":
            targets.setdefault(int(spell), min(max(0, int(most)), 0xFFFF))
    for spell, difficulty, index, kind, aura, period, chain, small, large, scaling, misc, *amounts in read(
            "SpellEffect", "SpellID", "DifficultyID", "EffectIndex", "Effect", "EffectAura", "EffectAuraPeriod", "EffectChainTargets",
            "EffectRadiusIndex_0", "EffectRadiusIndex_1", "ScalingClass", "EffectMiscValue_0", "EffectBasePointsF",
            "EffectBonusCoefficient", "BonusCoefficientFromAP", "Coefficient", "Variance", "EffectPointsPerResource", "EffectAmplitude",
            "EffectChainAmplitude"):
        if difficulty == "0" and int(spell) in wanted:
            effects.setdefault(int(spell), []).append((int(index), EFFECT.pack(
                *map(float, amounts), radii.get(small, 0), radii.get(large, 0), max(0, number(period)), number(misc), int(kind),
                int(aura), min(max(0, int(chain)), 0xFFFF), max(-128, min(int(scaling), 127)), int(index))))

    ids, blocks, data = sorted(wanted), [], bytearray()
    for start in range(0, len(ids), BLOCK):
        block = bytearray()
        for spell in ids[start:start + BLOCK]:
            recovery, rate, stacks, charges, chance = procs.get(spell, (0, 0.0, 0, 0, 0))
            own_effects = [record for _, record in sorted(effects.get(spell, []))]
            own_costs = [record for _, record in sorted(costs.get(spell, []))]
            block += SPELL.pack(spell, times.get(spell, 0), recovery, rate, stacks, charges, targets.get(spell, 0), chance,
                                len(own_effects), len(own_costs))
            block += b"".join(own_effects) + b"".join(own_costs)
            for text in (*texts[spell], variables.get(spell, "")):
                raw = text.replace("\r\n", "\n").encode()
                block += struct.pack("<I", len(raw)) + raw
        data += zlib.compress(bytes(block), 9)
        blocks.append(struct.pack("<II", ids[min(start + BLOCK, len(ids)) - 1], len(data)))
    out = ENGINE / "crates/sim-data/data/client_spell_texts.bin"
    out.write_bytes(b"MST1" + struct.pack("<I", len(blocks)) + b"".join(blocks) + data)

    record = {"build": args.build, "generator": "tools/gen_spell_texts.py",
              "sources": {f"{table}.csv": {"url": SOURCE_URL.format(table=table, build=args.build),
                                           "sha256": digest(find(args.folders, table))} for table in TABLES},
              "outputs": {out.name: {"rows": len(ids), "sha256": digest(out)}}}
    provenance = ENGINE / f"data/db2/xptr-{args.build}/spell-texts-provenance.json"
    provenance.write_text(json.dumps(record, indent=2) + "\n", encoding="utf-8")
    print(f"{out.name}: {len(ids)} spells, {len(blocks)} blocks, {out.stat().st_size} bytes")


if __name__ == "__main__":
    main()
