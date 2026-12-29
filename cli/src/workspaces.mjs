import { existsSync, mkdirSync, readdirSync, rmSync } from 'node:fs';
import path from 'node:path';
import { DEFAULT_CLIENT } from './clients.mjs';
import { CliError } from './errors.mjs';
import { CLIENT_NAME } from './paths.mjs';
import { readStore, writeStore } from './store.mjs';

const FILE = 'workspace.json';
const LONGEST = 60;

const same = (a, b) => a.toLowerCase() === b.toLowerCase();
const folderFor = (name) => name.normalize('NFKD').toLowerCase().replace(/[^a-z0-9]+/g, '-').replace(/^-+|-+$/g, '').slice(0, 40) || 'workspace';

function checked(name) {
  const clean = name.replace(/\s+/g, ' ').trim();
  if (!clean) throw new CliError('Give the workspace a name.');
  if (clean.length > LONGEST) throw new CliError(`A name can have at most ${LONGEST} characters.`);
  return clean;
}

/**
 * Addons that are opened together under a name, with the place, the character and the other choices made for them. Each one is a
 * folder below `root`: workspace.json says what it is, and `settings` has what the game saved, if the workspace keeps that apart.
 * The name of the folder is the workspace's `id`. It stays when the workspace gets another name.
 */
export class Workspaces {
  constructor(root) {
    this.root = root;
  }

  folder(id) {
    return path.join(this.root, id);
  }

  /** Where it keeps settings of its own, for each client apart. */
  settings({ id, ownSettings }, client = CLIENT_NAME) {
    return ownSettings ? path.join(this.folder(id), client === DEFAULT_CLIENT ? 'settings' : `settings-${client}`) : null;
  }

  /** All of them, the one opened last first. */
  list() {
    if (!existsSync(this.root)) return [];
    return readdirSync(this.root).filter((id) => existsSync(path.join(this.folder(id), FILE)))
      .map((id) => ({ name: id, paths: [], names: [], choices: {}, autoReload: true, ownSettings: false, openedAt: 0, ...readStore(path.join(this.folder(id), FILE), {}), id }))
      .sort((a, b) => b.openedAt - a.openedAt || a.name.localeCompare(b.name));
  }

  get(id) {
    const found = this.list().find((workspace) => workspace.id === id);
    if (!found) throw new CliError('That workspace does not exist any more.');
    return found;
  }

  named(name) {
    return this.list().find((workspace) => same(workspace.name, name)) ?? null;
  }

  /** The workspace that a path means, when it is the folder of one. */
  at(dir) {
    return path.dirname(path.resolve(dir)) === path.resolve(this.root) ? this.list().find(({ id }) => id === path.basename(dir)) ?? null : null;
  }

  write({ id, ...workspace }) {
    writeStore(path.join(this.folder(id), FILE), workspace);
    return this.get(id);
  }

  /** Adds a workspace, or gives the one of that name other addons. */
  save({ name, ...changes }) {
    const known = this.named(checked(name));
    if (known) return this.write({ ...known, ...changes });
    const base = folderFor(name);
    let id = base;
    for (let count = 2; existsSync(this.folder(id)); count++) id = `${base}-${count}`;
    mkdirSync(this.folder(id), { recursive: true });
    return this.write({ choices: {}, autoReload: true, ownSettings: false, openedAt: 0, ...changes, id, name: checked(name) });
  }

  update(id, changes) {
    return this.write({ ...this.get(id), ...changes });
  }

  rename(id, name) {
    const other = this.named(checked(name));
    if (other && other.id !== id) throw new CliError(`There is a workspace named ${other.name} already.`);
    return this.update(id, { name: checked(name) });
  }

  /** Deletes the workspace and its own settings. The addons stay where they are. */
  remove(id) {
    rmSync(this.folder(this.get(id).id), { recursive: true, force: true });
  }
}
