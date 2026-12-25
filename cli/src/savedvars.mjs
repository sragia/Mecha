import { createHash } from 'node:crypto';
import { cpSync, existsSync, mkdirSync, readFileSync, readdirSync, rmSync, statSync, writeFileSync } from 'node:fs';
import path from 'node:path';
import { CliError } from './errors.mjs';
import { findWowInstall } from './paths.mjs';
import { readStore, writeStore } from './store.mjs';

// The engine keeps SavedVariables as the game does: <session>/SavedVariables/<Addon>.lua for the
// account, and below <realm>/<character>/ for each character. It always plays the same character.
const SIM_CHARACTER = path.join('Burning Blade', 'Haky');
const STORE = 'SavedVariables';
/** In a session folder: from which folders its addons were loaded, and when it was emptied. */
const ORIGIN = 'mecha.json';

const folders = (dir) => {
  try {
    return readdirSync(dir, { withFileTypes: true }).filter((entry) => entry.isDirectory() && !entry.name.startsWith('.')).map(({ name }) => name);
  } catch (error) {
    if (['ENOENT', 'ENOTDIR', 'EACCES', 'EPERM'].includes(error.code)) return [];
    throw error;
  }
};

const describe = (file, addon, scope) => {
  const stats = statSync(file, { throwIfNoEntry: false });
  return stats?.isFile() ? [{ addon, scope, file, bytes: stats.size, modifiedAt: Math.round(stats.mtimeMs) }] : [];
};

/** The saved files of these addons in a session folder. */
export function savedFiles(session, addons) {
  return addons.flatMap((name) => [
    ...describe(path.join(session, STORE, `${name}.lua`), name, 'account'),
    ...describe(path.join(session, STORE, SIM_CHARACTER, `${name}.lua`), name, 'character'),
  ]);
}

/** The session folder of these addons. The order in which they were chosen does not matter. */
export function sessionFolder(root, addons) {
  const [first, ...others] = [...addons].sort((a, b) => (a.dir < b.dir ? -1 : 1));
  const key = createHash('sha256').update([first, ...others].map(({ dir }) => dir).join('\n')).digest('hex').slice(0, 12);
  return path.join(root, `${first.name}-${key}`);
}

const origin = (session) => readStore(path.join(session, ORIGIN), { addons: {}, emptiedAt: 0 });
const newest = (files) => Math.max(0, ...files.map(({ modifiedAt }) => modifiedAt));

/** The sessions below `root` with settings of an addon, those of the same folder first, then the one saved last. */
function sessionsWith({ name, dir }, sessions) {
  return sessions
    .map((session) => ({ session, files: savedFiles(session, [name]), same: (origin(session).addons[name] ?? dir) === dir }))
    .filter(({ files }) => files.length)
    .map((found) => ({ ...found, at: newest(found.files) }))
    .sort((a, b) => b.same - a.same || b.at - a.at);
}

/**
 * Settings follow an addon, as in the game: whatever else is loaded with it, it starts with what it saved last. `session` is the
 * folder for one set of addons and `root` holds the folders of all others. With `follow` false, for a workspace that keeps its
 * own settings, this only fills in what is not there yet. An addon of the same name in another folder is a copy, for example an
 * older version: it starts with the settings of the first one, and keeps its own from then on.
 */
export function bringSettings(session, addons, root, { follow = true } = {}) {
  const others = folders(root).map((name) => path.join(root, name)).filter((dir) => dir !== session);
  const found = addons.map((addon) => ({ addon, source: sessionsWith(addon, others)[0] })).filter(({ source }) => source);
  if (!existsSync(session) && found.length) {
    // The first time, everything else comes along too: console variables, key bindings and what Blizzard's own UI saved.
    const [{ source }] = [...found].sort((a, b) => b.source.same - a.source.same || b.source.at - a.source.at);
    const wanted = (file) => !/\.lua$/.test(file) || path.basename(file).startsWith('Blizzard_');
    cpSync(source.session, session, { recursive: true, preserveTimestamps: true, filter: (file) => path.basename(file) !== ORIGIN && wanted(file) });
  }
  const { emptiedAt } = origin(session);
  for (const { addon, source } of found) {
    const own = savedFiles(session, [addon.name]);
    if (source.at <= Math.max(emptiedAt, newest(own)) || (own.length && !(follow && source.same))) continue;
    own.forEach(({ file }) => rmSync(file));
    for (const { file } of source.files) cpSync(file, path.join(session, path.relative(source.session, file)), { preserveTimestamps: true });
  }
  writeStore(path.join(session, ORIGIN), { addons: Object.fromEntries(addons.map(({ name, dir }) => [name, dir])), emptiedAt });
}

/** Forgets everything in a session folder, also what its addons saved elsewhere before. */
export function emptySession(session) {
  const { addons } = origin(session);
  rmSync(session, { recursive: true, force: true });
  writeStore(path.join(session, ORIGIN), { addons, emptiedAt: Date.now() });
}

/** The WTF folders of the installed clients. */
export function findWtfFolders(install = findWowInstall()) {
  return install ? folders(install).filter((name) => /^_.*_$/.test(name)).map((name) => path.join(install, name, 'WTF')).filter((dir) => existsSync(path.join(dir, 'Account'))) : [];
}

/** Who in a WTF folder has settings of these addons: one entry per account, and one per character that has its own. */
export function listWtf(dir, addons) {
  const root = path.join(path.resolve(dir), 'Account');
  if (!existsSync(root)) throw new CliError(`${dir} is not a WTF folder: it has no Account folder.`);
  const found = [];
  for (const account of folders(root).filter((name) => name !== STORE)) {
    const shared = addons.flatMap((name) => describe(path.join(root, account, STORE, `${name}.lua`), name, 'account'));
    if (shared.length) found.push({ account, realm: null, character: null, files: shared });
    for (const realm of folders(path.join(root, account)).filter((name) => name !== STORE)) {
      for (const character of folders(path.join(root, account, realm))) {
        const own = addons.flatMap((name) => describe(path.join(root, account, realm, character, STORE, `${name}.lua`), name, 'character'));
        if (own.length) found.push({ account, realm, character, files: [...shared, ...own] });
      }
    }
  }
  return found;
}

/** Reads the saved settings of one character, without changing anything. */
export function readWtf(dir, addons, { account, realm = null, character = null }) {
  const entry = listWtf(dir, addons).find((item) => item.account === account && item.realm === realm && item.character === character);
  if (!entry) throw new CliError(`No settings of ${addons.join(', ')} for that character in ${dir}.`);
  return entry.files.map(({ addon, scope, file }) => ({ addon, scope, data: readFileSync(file) }));
}

/** Replaces the settings of the addons in the simulator's own store by what `readWtf` returned. */
export function replaceSaved(session, addons, files) {
  for (const { file: old } of savedFiles(session, addons)) rmSync(old, { force: true });
  for (const { addon, scope, data } of files) {
    const target = path.join(session, STORE, scope === 'character' ? SIM_CHARACTER : '', `${addon}.lua`);
    mkdirSync(path.dirname(target), { recursive: true });
    writeFileSync(target, data);
  }
}
