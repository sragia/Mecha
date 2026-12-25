import { mkdirSync, readFileSync, renameSync, writeFileSync } from 'node:fs';
import path from 'node:path';

/** A small JSON file. A missing or damaged one counts as empty: nothing in it is worth stopping for. */
export function readStore(file, empty) {
  try {
    return { ...empty, ...JSON.parse(readFileSync(file, 'utf8')) };
  } catch {
    return { ...empty };
  }
}

export function writeStore(file, value) {
  mkdirSync(path.dirname(file), { recursive: true });
  const partial = `${file}.${process.pid}`;
  writeFileSync(partial, JSON.stringify(value, null, 1));
  renameSync(partial, file);
}
