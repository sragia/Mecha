#!/usr/bin/env python3
"""Pack the dispel type of every spell of the 12.2.0.71601 client.

Input: SpellCategories.csv of https://wago.tools/db2/SpellCategories/csv?build=12.2.0.71601,
which is too large to keep here. Output: SpellDispelTypeSpells.txt, one line for each row of
SpellDispelType.csv that a spell uses: the type, the first spell and then the distance from
each spell to the next one.

Usage: gen_spell_dispel_types.py <SpellCategories.csv>
"""

import csv
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
OUTPUT = ROOT / "data/db2/xptr-12.2.0.71601/SpellDispelTypeSpells.txt"


def read_types(source):
    """Rows of other difficulties than 0 change a spell for one difficulty only."""
    types = {}
    with source.open(encoding="utf-8", newline="") as handle:
        for row in csv.DictReader(handle):
            if row["DifficultyID"] == "0" and row["DispelType"] != "0":
                types.setdefault(int(row["DispelType"]), set()).add(int(row["SpellID"]))
    return types


def pack(types):
    lines = []
    for kind, spells in sorted(types.items()):
        previous = 0
        distances = []
        for spell in sorted(spells):
            distances.append(str(spell - previous))
            previous = spell
        lines.append(" ".join([str(kind), *distances]))
    return "\n".join(lines) + "\n"


if __name__ == "__main__":
    OUTPUT.write_text(pack(read_types(Path(sys.argv[1]))), encoding="utf-8")
