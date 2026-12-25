import { readFileSync, readdirSync, realpathSync } from 'node:fs';
import path from 'node:path';
import { discoverAddons, parseToc, readAddon } from './addons.mjs';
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

/** `{ name, dir, toc }` with the real folder and what the .toc says, or null when there is no addon. */
function look(dir) {
  try {
    const addon = readAddon(realpathSync(dir));
    return addon && { ...addon, toc: parseToc(readFileSync(addon.toc, 'utf8')) };
  } catch {
    return null; // a link to a folder that is gone, or a file
  }
}

const family = (name) => name.toLowerCase().split(/[-_ ]/)[0];

/**
 * The addon under which each one stands in the game's own list: what `## Group` says, else the addon that it requires and that
 * is named like it, as BigWigs_Core is part of BigWigs.
 */
function groupsOf(addons) {
  const byName = new Map(addons.map((addon) => [addon.name.toLowerCase(), addon]));
  const groupOf = (addon, seen = new Set()) => {
    if (addon.toc.fields.group) return addon.toc.fields.group;
    seen.add(addon);
    const parent = addon.toc.dependencies.map((name) => byName.get(name.toLowerCase()))
      .find((other) => other && !seen.has(other) && family(other.name) === family(addon.name));
    return parent ? groupOf(parent, seen) : addon.name;
  };
  return Map.groupBy(addons, (addon) => groupOf(addon).toLowerCase());
}

/** One row for the window: an addon with its parts. `paths` are the folders to open for it, the addon itself first. */
function row(group, addons, more) {
  const head = addons.find(({ name }) => name.toLowerCase() === group);
  const parts = addons.filter((addon) => addon !== head);
  return { name: head?.name ?? parts[0].toc.fields.group, paths: [...(head ? [head] : []), ...parts].map(({ dir }) => dir), parts: parts.map(({ name }) => name), ...more };
}

const byName = (a, b) => a.name.localeCompare(b.name);

/** What is in the AddOns folders of the installed clients. An addon that is linked into several clients is listed once. */
export function installedAddons(install = findWowInstall()) {
  const rows = new Map();
  for (const client of list(install ?? '').filter((name) => /^_.+_$/.test(name))) {
    const root = path.join(install, client, 'Interface', 'AddOns');
    const addons = list(root).filter((name) => !name.startsWith('.') && !/^Blizzard_/i.test(name)).map((name) => look(path.join(root, name))).filter(Boolean);
    for (const [group, members] of groupsOf(addons)) {
      const found = row(group, members, { clients: [client] });
      const known = rows.get(found.paths.join('\n'));
      if (known) known.clients.push(client);
      else rows.set(found.paths.join('\n'), found);
    }
  }
  return [...rows.values()].sort(byName);
}

/** Every addon that the window can offer: installed ones, and those at `folders`, where they were opened before. */
export function knownAddons(folders = [], install = findWowInstall()) {
  const installed = installedAddons(install);
  const listed = new Set(installed.flatMap(({ paths }) => paths));
  const others = [...new Set(folders)].map(look).filter((addon) => addon && !listed.has(addon.dir));
  const rows = [...Map.groupBy(others, ({ dir }) => path.dirname(dir)).values()]
    .flatMap((neighbours) => [...groupsOf(neighbours)].map(([group, members]) => row(group, members, { clients: [] })));
  return [...rows, ...installed].sort(byName);
}

/** Finds an installed addon by its name, for one that requires it. */
export function findInstalled(name, install = findWowInstall()) {
  for (const client of list(install ?? '').filter((folder) => /^_.+_$/.test(folder))) {
    const root = path.join(install, client, 'Interface', 'AddOns');
    const folder = list(root).find((entry) => entry.toLowerCase() === name.toLowerCase());
    const addon = folder && look(path.join(root, folder));
    if (addon) return readAddon(addon.dir);
  }
  return null;
}
