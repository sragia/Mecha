import { existsSync, mkdirSync, readFileSync, renameSync, writeFileSync } from 'node:fs';
import path from 'node:path';

const KEPT = 12;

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

const sameSet = (a, b) => a.length === b.length && a.every((item) => b.includes(item));

/** Addons opened before, newest first, each with the choices made for it. */
export class Recents {
  constructor(file) {
    this.file = file;
  }

  list() {
    const { recents } = readStore(this.file, { recents: [] });
    return recents.filter(({ paths }) => paths?.length && paths.every((dir) => existsSync(dir)));
  }

  find(paths) {
    return this.list().find((item) => sameSet(item.paths, paths)) ?? null;
  }

  remember(entry) {
    const others = this.list().filter(({ paths }) => !sameSet(paths, entry.paths));
    writeStore(this.file, { recents: [{ ...entry, openedAt: Date.now() }, ...others].slice(0, KEPT) });
  }

  forget(paths) {
    writeStore(this.file, { recents: this.list().filter((item) => !sameSet(item.paths, paths)) });
  }
}
