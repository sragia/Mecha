import { mkdirSync, writeFileSync } from 'node:fs';
import path from 'node:path';
import { crc32, inflateRawSync } from 'node:zlib';
import { CliError } from './errors.mjs';

const MOST_FILES = 60_000;
const MOST_BYTES = 1 << 30;
const [END, ENTRY, LOCAL] = [0x06054b50, 0x02014b50, 0x04034b50];
const LINK = 0xa000;

const damaged = () => new CliError('The archive is damaged.');

/** The parts of a path in an archive or a listing, or null when it does not stay below the folder it is unpacked into. */
export function safeParts(name) {
  const parts = name.replaceAll('\\', '/').split('/').filter((part) => part && part !== '.');
  const bad = /^[\\/]|[\0:]/.test(name) || parts.some((part) => part === '..' || /[. ]$/.test(part));
  return bad || !parts.length ? null : parts;
}

/** The files in a zip archive: `[{ parts, read() }]`. */
export function readZip(data) {
  let end = data.length - 22;
  while (end >= 0 && data.readUInt32LE(end) !== END) end--;
  if (end < 0) throw new CliError('This is not a zip archive.');
  const count = data.readUInt16LE(end + 10);
  let at = data.readUInt32LE(end + 16);
  if (count > MOST_FILES) throw new CliError('The archive has too many files for an addon.');
  const files = [];
  let total = 0;
  try {
    for (let index = 0; index < count; index++) {
      if (data.readUInt32LE(at) !== ENTRY) throw damaged();
      const [flags, method] = [data.readUInt16LE(at + 8), data.readUInt16LE(at + 10)];
      const [checksum, packed, size] = [data.readUInt32LE(at + 16), data.readUInt32LE(at + 20), data.readUInt32LE(at + 24)];
      const [nameLength, extra, comment] = [28, 30, 32].map((offset) => data.readUInt16LE(at + offset));
      const kind = (data.readUInt32LE(at + 38) >>> 16) & 0xf000;
      const local = data.readUInt32LE(at + 42);
      const name = data.toString(flags & 0x800 ? 'utf8' : 'latin1', at + 46, at + 46 + nameLength);
      at += 46 + nameLength + extra + comment;
      if (/[\\/]$/.test(name)) continue;
      const parts = safeParts(name);
      if (!parts || kind === LINK) throw new CliError(`The archive has a file that does not belong into an addon: ${name}`);
      if (flags & 1 || ![0, 8].includes(method)) throw new CliError('The archive is packed in a way that Mecha cannot read.');
      if ((total += size) > MOST_BYTES) throw new CliError('The archive is too large for an addon.');
      files.push({ parts, read() {
        if (data.readUInt32LE(local) !== LOCAL) throw damaged();
        const start = local + 30 + data.readUInt16LE(local + 26) + data.readUInt16LE(local + 28);
        const raw = data.subarray(start, start + packed);
        const content = method ? inflateRawSync(raw, { maxOutputLength: Math.max(1, size) }) : raw;
        if (content.length !== size || crc32(content) !== checksum) throw damaged();
        return content;
      } });
    }
  } catch (error) {
    throw error instanceof CliError ? error : damaged();
  }
  return files;
}

/** Unpacks into `folder`, which must be Mecha's own: files of the same name are replaced. */
export function unpack(data, folder) {
  for (const { parts, read } of readZip(data)) {
    if (parts[0] === '__MACOSX') continue; // what macOS adds about the files
    const file = path.join(folder, ...parts);
    mkdirSync(path.dirname(file), { recursive: true });
    try {
      writeFileSync(file, read());
    } catch (error) {
      throw error instanceof CliError ? error : damaged();
    }
  }
}
