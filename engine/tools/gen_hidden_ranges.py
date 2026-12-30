#!/usr/bin/env python3
"""List the spells of the 12.2 catalog for which the 12.1.5 client shows no range.

    python3 -I tools/gen_hidden_ranges.py

The 12.2 spell catalog has the number of every range, but not the SpellMisc bits that hide it, and the
complete 12.2 tables are not in the repository. INFERRED: a spell that 12.1.5 already had keeps what
data/spell_ranges/retail.bin says: without a record there, it shows no range. A spell that is new in
12.2 keeps the range of the catalog.

Writes data/spell_ranges/no_range_12_1_5.bin, the spell IDs as little endian u32, ascending, and
no_range_12_1_5-provenance.json next to it. All inputs are in the repository.
"""

import csv
import hashlib
import json
import struct
from pathlib import Path

ENGINE = Path(__file__).resolve().parent.parent
RANGES = "data/spell_ranges/retail.bin"
NAMES = "data/db2/retail-12.1.5.70783/SpellName.csv"
CATALOG = "crates/sim-data/data/client_spells.bin"
OUTPUT = "data/spell_ranges/no_range_12_1_5.bin"

# The layouts of gen_spell_ranges.py and gen_client_catalog.py.
SPELL = struct.Struct("<IIIIIIHBBHBB")
RANGE = struct.Struct("<ffI")


def ids_with_a_record(data):
    count = struct.unpack_from("<I", data)[0]
    return {record >> 11 for record in struct.unpack_from(f"<{count}I", data, 8)}


def ids_with_a_range(data):
    """The spells of the catalog whose range has a maximum."""
    count = struct.unpack_from("<I", data, 4)[0]
    ids = struct.unpack_from(f"<{count}I", data, 16)
    records = 16 + 4 * count
    ranges = records + SPELL.size * count
    for index, spell in enumerate(ids):
        row = SPELL.unpack_from(data, records + SPELL.size * index)[9]
        if RANGE.unpack_from(data, ranges + RANGE.size * row)[1] > 0:
            yield spell


def main():
    data = {path: (ENGINE / path).read_bytes() for path in (RANGES, NAMES, CATALOG)}
    with open(ENGINE / NAMES, encoding="utf-8-sig", newline="") as handle:
        older = {int(row["ID"]) for row in csv.DictReader(handle)}
    shown = ids_with_a_record(data[RANGES])
    hidden = sorted(spell for spell in ids_with_a_range(data[CATALOG]) if spell in older and spell not in shown)
    packed = struct.pack(f"<{len(hidden)}I", *hidden)
    (ENGINE / OUTPUT).write_bytes(packed)
    record = {"generator": "tools/gen_hidden_ranges.py",
              "sources": {path: hashlib.sha256(content).hexdigest() for path, content in data.items()},
              "outputs": {OUTPUT: {"rows": len(hidden), "sha256": hashlib.sha256(packed).hexdigest()}}}
    provenance = ENGINE / OUTPUT.replace(".bin", "-provenance.json")
    provenance.write_text(json.dumps(record, indent=2) + "\n", encoding="utf-8", newline="\n")
    print(f"{OUTPUT}: {len(hidden)} spells")


if __name__ == "__main__":
    main()
