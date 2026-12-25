import { existsSync } from 'node:fs';
import { readStore, writeStore } from './store.mjs';

const KEPT = 12;

export const sameSet = (a, b) => a.length === b.length && a.every((item) => b.includes(item));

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
