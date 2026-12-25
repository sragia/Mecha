import { execFile } from 'node:child_process';
import { cpSync, mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { crc32, deflateRawSync } from 'node:zlib';

export const MECHA = fileURLToPath(new URL('../mecha.mjs', import.meta.url));
export const fixture = (name) => fileURLToPath(new URL(`fixtures/${name}`, import.meta.url));

/** A temporary folder with the given files, removed when the test ends. */
export function folder(t, files = {}) {
  const dir = mkdtempSync(path.join(tmpdir(), 'mecha-test-'));
  t.after(() => rmSync(dir, { recursive: true, force: true, maxRetries: 10 }));
  for (const [name, content] of Object.entries(files)) {
    mkdirSync(path.dirname(path.join(dir, name)), { recursive: true });
    writeFileSync(path.join(dir, name), content);
  }
  return dir;
}

export function copyFixture(t, name) {
  const dir = path.join(folder(t), name);
  cpSync(fixture(name), dir, { recursive: true });
  return dir;
}

export function mecha(args, { cwd, env } = {}) {
  return new Promise((resolve) => {
    const options = { cwd, env: { ...process.env, NO_COLOR: '1', ...env }, maxBuffer: 64 << 20 };
    execFile(process.execPath, [MECHA, ...args], options, (error, stdout, stderr) =>
      resolve({ code: error ? error.code : 0, stdout, stderr }),
    );
  });
}

/** A zip archive of `{ name: content }`. */
export function zip(files, { attributes = 0 } = {}) {
  const [locals, entries] = [[], []];
  let offset = 0;
  for (const [name, content] of Object.entries(files)) {
    const [data, label] = [Buffer.from(content), Buffer.from(name)];
    const packed = deflateRawSync(data);
    const header = Buffer.alloc(26);
    [20, 0x800, 8].forEach((value, index) => header.writeUInt16LE(value, index * 2));
    [crc32(data), packed.length, data.length].forEach((value, index) => header.writeUInt32LE(value, 10 + index * 4));
    header.writeUInt16LE(label.length, 22);
    const tail = Buffer.alloc(14);
    tail.writeUInt32LE(attributes, 6);
    tail.writeUInt32LE(offset, 10);
    locals.push(Buffer.from('PK\x03\x04'), header, label, packed);
    entries.push(Buffer.from('PK\x01\x02'), Buffer.from([20, 3]), header, tail, label);
    offset += 30 + label.length + packed.length;
  }
  const directory = Buffer.concat(entries);
  const end = Buffer.alloc(18);
  [Object.keys(files).length, Object.keys(files).length].forEach((value, index) => end.writeUInt16LE(value, 4 + index * 2));
  end.writeUInt32LE(directory.length, 8);
  end.writeUInt32LE(offset, 12);
  return Buffer.concat([...locals, directory, Buffer.from('PK\x05\x06'), end]);
}
