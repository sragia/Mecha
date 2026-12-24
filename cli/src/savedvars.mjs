import { existsSync, mkdirSync, readFileSync, readdirSync, rmSync, statSync, writeFileSync } from 'node:fs';
import path from 'node:path';
import { CliError } from './errors.mjs';
import { findWowInstall } from './paths.mjs';

// The engine keeps SavedVariables as the game does: <session>/SavedVariables/<Addon>.lua for the
// account, and below <realm>/<character>/ for each character. It always plays the same character.
const SIM_CHARACTER = path.join('Burning Blade', 'Haky');
const STORE = 'SavedVariables';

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
