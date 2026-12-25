#!/usr/bin/env python3
"""Generate the sound files of every sound kit of a client build.

    python3 -I tools/gen_sound_kits.py EXPORT

EXPORT is the complete CSV export of SoundKitEntry,
https://wago.tools/db2/SoundKitEntry/csv?build=<build>.

Writes crates/sim-data/data/sound_kits.bin, which src/sound_kits.rs reads. For every kit, in
ascending order, it holds these numbers, each in groups of 7 bits with the lowest group first:
the distance to the kit before, the number of files, the lowest file as a distance (even: up,
odd: down) to the lowest file of the kit before, and the distances between the files.
"""
import csv
import sys
from collections import defaultdict
from pathlib import Path

OUTPUT = Path(__file__).resolve().parent.parent / "crates/sim-data/data/sound_kits.bin"


def number(value):
    out = bytearray()
    while value > 127:
        out.append(value & 127 | 128)
        value >>= 7
    out.append(value)
    return out


def main():
    kits = defaultdict(set)
    with open(sys.argv[1], encoding="utf-8", newline="") as export:
        for row in csv.DictReader(export):
            if int(row["FileDataID"]) > 0:
                kits[int(row["SoundKitID"])].add(int(row["FileDataID"]))
    data = bytearray()
    last_kit = last_file = 0
    for kit in sorted(kits):
        files = sorted(kits[kit])
        data += number(kit - last_kit) + number(len(files))
        step = files[0] - last_file
        data += number(step * 2 if step >= 0 else -step * 2 - 1)
        for before, file in zip(files, files[1:]):
            data += number(file - before)
        last_kit, last_file = kit, files[0]
    OUTPUT.write_bytes(data)
    print(f"{OUTPUT}: {len(kits)} kits, {len(data)} bytes")


if __name__ == "__main__":
    main()
