#!/usr/bin/env python3
"""Convert WDC5 tables of a client build to CSV, with the columns of an older export.

Usage: python3 tools/wdc5_to_csv.py TABLE.db2 OLDER.csv OUT.csv

A WDC5 file has no column names. The rows that both builds contain identify each
column of the older CSV, so a changed layout fails instead of giving wrong names.
Encrypted sections without a key are skipped. Standard library only.
"""
import csv
import struct
import sys
from collections import Counter

MIN_MATCH = 0.9


def bits(data, bit_offset, width):
    first, last = bit_offset // 8, (bit_offset + width + 7) // 8
    return (int.from_bytes(data[first:last], "little") >> (bit_offset % 8)) & ((1 << width) - 1)


def signed(value, width):
    return value - (1 << width) if value >> (width - 1) else value


class Table:
    def __init__(self, data):
        if data[:4] != b"WDC5":
            raise ValueError(f"not a WDC5 file: {data[:4]!r}")
        header = struct.unpack_from("<9IHH7I", data, 136)
        (_, self.field_count, self.record_size, _, _, _, self.min_id, _, _, self.flags, self.id_index,
         _, _, _, storage_size, common_size, pallet_size, section_count) = header
        if self.flags & 1:
            raise ValueError("tables with variable-length records are not supported")
        at = 136 + struct.calcsize("<9IHH7I")
        sections = [struct.unpack_from("<Q8I", data, at + i * 40) for i in range(section_count)]
        at += section_count * 40 + self.field_count * 4
        self.storage = [struct.unpack_from("<HHIIIII", data, at + i * 24) for i in range(storage_size // 24)]
        at += storage_size
        pallet, common = data[at:at + pallet_size], data[at + pallet_size:at + pallet_size + common_size]
        self.pallets, self.commons = [], []
        for _, _, size, kind, *_ in self.storage:
            used = kind in (3, 4) and size or 0
            self.pallets.append(struct.unpack(f"<{used // 4}I", pallet[:used]))
            pallet = pallet[used:]
            used = kind == 2 and size or 0
            self.commons.append(dict(struct.iter_unpack("<II", common[:used])))
            common = common[used:]
        self.read_sections(data, sections)

    def read_sections(self, data, sections):
        records, strings, self.ids, self.relations, copies = b"", b"", [], {}, []
        self.skipped = 0
        self.present = []
        for key, offset, count, string_size, _, id_size, relation_size, _, copy_count in sections:
            size = count * self.record_size
            body = data[offset:offset + size]
            records += body
            strings += data[offset + size:offset + size + string_size]
            at = offset + size + string_size
            ids = struct.unpack_from(f"<{id_size // 4}I", data, at)
            encrypted = bool(key) and not any(body)
            self.skipped += count if encrypted else 0
            self.present += [not encrypted] * count
            self.ids += ids or [None] * count
            at += id_size
            if not encrypted:
                copies += struct.iter_unpack("<II", data[at:at + copy_count * 8])
            at += copy_count * 8
            if relation_size:
                entries = struct.unpack_from("<I", data, at)[0]
                base = len(self.present) - count
                for i in range(entries):
                    foreign, row = struct.unpack_from("<II", data, at + 12 + i * 8)
                    self.relations[base + row] = foreign
        self.records, self.strings, self.copies = records, strings, copies

    def text(self, row, byte_offset, value):
        if value == 0:
            return ""
        at = row * self.record_size + byte_offset + value - len(self.records)
        if not 0 <= at < len(self.strings):
            return None
        return self.strings[at:self.strings.index(b"\0", at)].decode("utf-8", "replace")

    def rows(self):
        """Yield `(id, [value forms per column])`; each column offers its readings."""
        by_id = {}
        for row, present in enumerate(self.present):
            if not present:
                continue
            record = self.records[row * self.record_size:(row + 1) * self.record_size]
            identity = self.ids[row]
            columns = []
            for index, (offset, size, _, kind, one, two, three) in enumerate(self.storage):
                columns += self.read(record, row, identity, index, offset, size, kind, one, two, three)
            if identity is None:
                identity = columns[self.id_index][0]
            columns.append((self.relations.get(row, 0),))
            by_id[identity] = columns
        for copy, source in self.copies:
            if source in by_id:
                by_id[copy] = by_id[source]
        return by_id

    def read(self, record, row, identity, index, offset, size, kind, one, two, three):
        if kind == 0:
            value = bits(record, offset, size)
            readings = [value, signed(value, size)]
            if size == 32:
                readings.append(struct.unpack("<f", struct.pack("<I", value))[0])
                readings.append(self.text(row, offset // 8, value))
            return [tuple(readings)]
        if kind == 2:
            value = self.commons[index].get(identity, one)
            return [(value, signed(value, 32))]
        value = bits(record, offset, size)
        if kind == 1:
            return [(value, signed(value, size))]
        if kind == 5:
            return [(signed(value, size), value)]
        if kind == 3:
            value = self.pallets[index][value]
            return [(value, signed(value, 32))]
        if kind == 4:
            values = self.pallets[index][value * three:(value + 1) * three]
            return [(item, signed(item, 32)) for item in values]
        raise ValueError(f"unknown storage type {kind}")


def equal(reading, text):
    if reading is None:
        return False
    if isinstance(reading, float):
        try:
            return abs(reading - float(text)) <= 1e-4 * max(1.0, abs(reading))
        except ValueError:
            return False
    return str(reading) == text


def match_columns(rows, older, names):
    shared = [row for row in older if int(row["ID"]) in rows]
    if len(shared) < 20:
        raise ValueError("too few shared rows to identify the columns")
    mapping = {}
    for name in names:
        if name == "ID":
            continue
        common = Counter(row[name] for row in shared).most_common(1)[0][0]
        votes, distinctive = Counter(), Counter()
        for row in shared:
            for index, readings in enumerate(rows[int(row["ID"])]):
                for form, reading in enumerate(readings):
                    if equal(reading, row[name]):
                        votes[index, form] += 1
                        distinctive[index, form] += row[name] != common
        # Fields that are mostly zero agree everywhere; the other values decide.
        column = max(votes, key=lambda key: (distinctive[key], votes[key], -key[1]))
        count = votes[column]
        if count < MIN_MATCH * len(shared):
            raise ValueError(f"no column matches {name}: best {column} has {count} of {len(shared)}")
        mapping[name] = column
    if len({column for column, _ in mapping.values()}) != len(mapping):
        ambiguous = Counter(column for column, _ in mapping.values()).most_common(1)[0][0]
        names = [name for name, (column, _) in mapping.items() if column == ambiguous]
        raise ValueError(f"columns {names} map to one field")
    return mapping


def main():
    source, older_path, output = sys.argv[1:]
    with open(source, "rb") as handle:
        table = Table(handle.read())
    with open(older_path, encoding="utf-8", newline="") as handle:
        reader = csv.DictReader(handle)
        names, older = reader.fieldnames, list(reader)
    rows = table.rows()
    mapping = match_columns(rows, older, names)
    with open(output, "w", encoding="utf-8", newline="") as handle:
        writer = csv.writer(handle, lineterminator="\n")
        writer.writerow(names)
        for identity in sorted(rows):
            columns = rows[identity]
            writer.writerow([identity if name == "ID" else columns[mapping[name][0]][mapping[name][1]] for name in names])
    print(f"{output}: {len(rows)} rows, {table.skipped} encrypted rows skipped, columns {mapping}")


if __name__ == "__main__":
    main()
