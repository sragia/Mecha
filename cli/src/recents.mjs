import { existsSync } from 'node:fs';
import { DEFAULT_CLIENT } from './clients.mjs';
import { readStore, writeStore } from './store.mjs';

const KEPT = 12;

/** The same choices for another client. A specialization belongs to a client, so each keeps its own. */
export function withClient({ client = DEFAULT_CLIENT, class: className, spec, specs = {}, ...choices }, next) {
  const kept = spec ? { ...specs, [client]: { class: className, spec } } : specs;
  const own = kept[next];
  const nextSpec = client === next ? spec : own && own.class === className ? own.spec : undefined;
  return { ...choices, class: className, spec: nextSpec, specs: kept, client: next };
}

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

  /** Opens these addons with that client from now on. Nothing else is known of addons that were never open: `isNew`. */
  prefer(paths, names, client) {
    const known = this.find(paths) ?? { paths, names, dependencies: [], isNew: true };
    this.remember({ ...known, choices: withClient(known.choices ?? {}, client) });
  }

  forget(paths) {
    writeStore(this.file, { recents: this.list().filter((item) => !sameSet(item.paths, paths)) });
  }
}
