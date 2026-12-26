import { constants } from 'node:fs';
import {
  copyFileSync, mkdirSync, mkdtempSync, readFileSync, readdirSync, realpathSync, rmSync, rmdirSync, statSync, writeFileSync,
} from 'node:fs';
import { tmpdir } from 'node:os';
import path from 'node:path';
import { bridgeSource } from './execlua.mjs';
import { TARGET } from './paths.mjs';
import { stageParent } from './platform.mjs';
import { scriptLines } from './xmlscripts.mjs';

export const BRIDGE = '!Mecha';
const stages = new Set();
process.on('exit', () => stages.forEach((stage) => stage.remove()));

const SKIPPED = /^(\..*|node_modules|.*~|.*\.sw[a-z]|4913|#.*#)$/;

/** Every file the client could read below `dir`, as relative path -> "mtime:size". */
function listFiles(dir, prefix = '', found = new Map()) {
  for (const entry of readdirSync(dir, { withFileTypes: true })) {
    if (SKIPPED.test(entry.name)) continue;
    const file = path.join(dir, entry.name);
    const stats = statSync(file, { throwIfNoEntry: false });
    if (!stats) continue;
    if (stats.isDirectory()) listFiles(file, `${prefix}${entry.name}/`, found);
    else found.set(prefix + entry.name, `${stats.mtimeMs}:${stats.size}`);
  }
  return found;
}

/**
 * A private AddOns folder holding exactly the given addons, plus the bridge addon.
 *
 * These are copies (clones where the file system can), not symlinks: the engine rejects fonts that
 * resolve outside its AddOns root, symlinks need admin rights on Windows, and a copy lets hot
 * reload hold a broken file back.
 * The path is short and ends in Interface/AddOns so the engine names chunks as the client does.
 */
export class Stage {
  constructor(addons, { accessTables = false } = {}) {
    this.addons = addons;
    this.accessTables = accessTables;
    this.root = mkdtempSync(path.join(realpathSync(stageParent(process.platform, tmpdir())), 'mecha-'));
    stages.add(this);
    this.addonsDir = path.join(this.root, 'Interface/AddOns');
    this.emptyWtf = path.join(this.root, 'no-wtf');
    this.sessionWtf = path.join(this.root, 'wtf');
    this.copied = new Map(addons.map((addon) => [addon.name, new Map()]));
    for (const dir of [this.addonsDir, this.emptyWtf, this.sessionWtf]) mkdirSync(dir, { recursive: true });
    this.addAddon(BRIDGE, { 'bridge.lua': bridgeSource() });
    this.apply(this.diff());
  }

  addAddon(name, files, toc = Object.keys(files).join('\n')) {
    const dir = path.join(this.addonsDir, name);
    mkdirSync(dir, { recursive: true });
    writeFileSync(path.join(dir, `${name}.toc`), `## Interface: ${TARGET.interface}\n## Title: ${name}\n${toc}\n`);
    for (const [file, source] of Object.entries(files)) {
      mkdirSync(path.dirname(path.join(dir, file)), { recursive: true });
      writeFileSync(path.join(dir, file), source);
    }
  }

  /** What changed in the addon folders since the last `apply`. */
  diff() {
    const changes = [];
    for (const addon of this.addons) {
      const before = this.copied.get(addon.name);
      const now = listFiles(addon.dir);
      for (const [file, version] of now) {
        if (before.get(file) !== version) changes.push({ addon, file, version, source: path.join(addon.dir, file) });
      }
      for (const file of before.keys()) if (!now.has(file)) changes.push({ addon, file, removed: true });
    }
    return changes;
  }

  apply(changes) {
    for (const { addon, file, source, version, removed } of changes) {
      const target = path.join(this.addonsDir, addon.name, file);
      const copied = this.copied.get(addon.name);
      if (removed) {
        rmSync(target, { force: true });
        copied.delete(file);
        this.pruneEmpty(path.dirname(target));
        continue;
      }
      mkdirSync(path.dirname(target), { recursive: true });
      copyFileSync(source, target, constants.COPYFILE_FICLONE);
      copied.set(file, version);
      if (this.accessTables && /^[^/]+\.toc$/i.test(file)) this.openAddonTable(target);
    }
  }

  /** Lets tests receive the addon's private table, by a TOC field added to our copy only. */
  openAddonTable(toc) {
    const source = readFileSync(toc, 'utf8');
    writeFileSync(toc, source.replace(/^\uFEFF?/, (bom) => `${bom}## AllowAddOnTableAccess: 1\n`));
  }

  pruneEmpty(dir) {
    while (dir !== this.addonsDir && !readdirSync(dir).length) {
      rmdirSync(dir);
      dir = path.dirname(dir);
    }
  }

  /** Turns a path in an engine message ("...ace/AddOns/Foo/Bar.lua", maybe cut) into the author's file. */
  locate(reference) {
    const suffix = reference.replace(/^\.\.\./, '').replaceAll('\\', '/').toLowerCase();
    const cut = reference.startsWith('...');
    const matches = [];
    for (const addon of this.addons) {
      for (const file of this.copied.get(addon.name).keys()) {
        const full = `interface/addons/${addon.name}/${file}`.toLowerCase();
        if (cut ? full.endsWith(suffix) || suffix.endsWith(full) : suffix.endsWith(full)) {
          matches.push({ addon: addon.name, path: file, file: path.join(addon.dir, file) });
        }
      }
    }
    return matches.length === 1 ? matches[0] : null;
  }

  /** The author's file and line for a script in an XML file, from what `parseScriptName` gives. The line is null if it can be several. */
  locateScript(script, message) {
    const name = script.file.toLowerCase();
    const found = [];
    for (const addon of this.addons) {
      for (const file of this.copied.get(addon.name).keys()) {
        if (!`/interface/addons/${addon.name}/${file}`.toLowerCase().endsWith(`/${name}`)) continue;
        const place = { addon: addon.name, path: file, file: path.join(addon.dir, file) };
        const lines = scriptLines(readFileSync(place.file, 'utf8'), script, message);
        if (lines.length) found.push({ ...place, line: lines.length === 1 ? lines[0] : null });
      }
    }
    return found.length === 1 ? found[0] : null;
  }

  remove() {
    stages.delete(this);
    // Windows refuses while the engine that was just stopped still holds a file.
    rmSync(this.root, { recursive: true, force: true, maxRetries: 10, retryDelay: 50 });
  }
}
