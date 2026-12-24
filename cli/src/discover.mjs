import { readdirSync, realpathSync } from 'node:fs';
import path from 'node:path';
import { discoverAddons, readAddon } from './addons.mjs';
import { CliError } from './errors.mjs';
import { findWowInstall } from './paths.mjs';

const plain = (name) => name.toLowerCase().replace(/[^a-z0-9]/g, '');

/**
 * The addons someone means by a folder: the addon in it, the only one below it, the one named like
 * the folder (a repository "my-addon" with "MyAddon" in it), or a family like MyAddon, MyAddon_Options.
 * `[]` when that is not clear.
 */
export function addonsMeantBy(folder) {
  let found;
  try {
    found = discoverAddons(folder);
  } catch (error) {
    if (error instanceof CliError || ['EACCES', 'EPERM'].includes(error.code)) return [];
    throw error;
  }
  if (found.length === 1) return found;
  const [shortest] = [...found].sort((a, b) => a.name.length - b.name.length);
  const named = found.find(({ name }) => plain(name) === plain(path.basename(path.resolve(folder))));
  const head = named ?? shortest;
  const family = found.filter(({ name }) => name === head.name || name.startsWith(`${head.name}_`) || name.startsWith(`${head.name}-`));
  return named || family.length === found.length ? family : [];
}

const list = (dir) => {
  try {
    return readdirSync(dir).sort((a, b) => a.localeCompare(b));
  } catch {
    return []; // not there, or not readable
  }
};

/**
 * The addons in the AddOns folders of the installed clients: `{ name, dir, clients }`. `dir` is the
 * real folder, so an addon that is linked into several clients is listed once.
 */
export function installedAddons(install = findWowInstall()) {
  if (!install) return [];
  const found = new Map();
  for (const client of list(install).filter((name) => /^_.+_$/.test(name))) {
    const root = path.join(install, client, 'Interface', 'AddOns');
    for (const name of list(root)) {
      if (name.startsWith('.') || /^Blizzard_/i.test(name)) continue;
      try {
        const dir = realpathSync(path.join(root, name));
        const addon = found.get(dir) ?? readAddon(dir);
        if (!addon) continue;
        found.set(dir, { name: addon.name, dir, clients: [...(addon.clients ?? []), client] });
      } catch {
        // A link to a folder that is gone, or a file.
      }
    }
  }
  return [...found.values()].sort((a, b) => a.name.localeCompare(b.name));
}
