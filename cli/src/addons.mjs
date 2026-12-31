import { existsSync, readFileSync, readdirSync, statSync } from 'node:fs';
import path from 'node:path';
import { CliError } from './errors.mjs';
import { checkLua } from './luasyntax.mjs';
import { TARGET } from './paths.mjs';

const isDirectory = (dir) => statSync(dir, { throwIfNoEntry: false })?.isDirectory() ?? false;
const TOC_SUFFIX = /[-_](mainline|standard|classic|vanilla|tbc|wrath|cata|mists|bcc|camelot|forever)$/i;
/** Whether a condition in a .toc names this client. */
const isGameType = (names) => new RegExp(`\\b(${TARGET.family}|${TARGET.game})\\b`, 'i').test(names);
/** What stands for a variable in a path of a .toc. */
const pathVariable = (name) => ({ family: TARGET.family, game: TARGET.game, textlocale: 'enUS' })[name.toLowerCase()];

const tocFiles = (dir) =>
  readdirSync(dir).filter((name) => /\.toc$/i.test(name) && !name.startsWith('.'));

/** Name the client knows the addon by: the folder name when a .toc matches it, else the .toc's own name. */
function addonName(dir, tocs) {
  const folder = path.basename(dir);
  const names = tocs.map((toc) => toc.replace(/\.toc$/i, ''));
  const bases = names.map((name) => name.replace(TOC_SUFFIX, ''));
  // A folder may itself end like a suffix: LittleWigs_Classic\LittleWigs_Classic.toc.
  if ([...names, ...bases].some((name) => name.toLowerCase() === folder.toLowerCase())) return folder;
  return bases.sort((a, b) => a.length - b.length)[0];
}

export function readAddon(dir) {
  const tocs = tocFiles(dir);
  if (!tocs.length) return null;
  const name = addonName(dir, tocs);
  const preferred = TARGET.suffixes.map((suffix) => `${name.toLowerCase()}${suffix}.toc`);
  const rank = (toc) => (preferred.indexOf(toc.toLowerCase()) + 1 || 99);
  const toc = tocs.sort((a, b) => rank(a) - rank(b))[0];
  return { name, dir, toc: path.join(dir, toc) };
}

/** Addons at `target`: the folder itself when it holds a .toc, else each child folder that does. */
export function discoverAddons(target) {
  const dir = path.resolve(target);
  if (!isDirectory(dir)) throw new CliError(`Not a folder: ${dir}`);
  const own = readAddon(dir);
  if (own) return [own];
  const children = readdirSync(dir)
    .filter((name) => !name.startsWith('.') && isDirectory(path.join(dir, name)))
    .sort()
    .map((name) => readAddon(path.join(dir, name)))
    .filter(Boolean);
  if (!children.length) throw new CliError(`No addon in ${dir}: neither it nor a folder in it has a .toc file.`);
  return children;
}

/** A dependency is a path, or the name of a folder next to one of the addons. */
export function resolveDependency(dependency, addons) {
  if (isDirectory(dependency)) return discoverAddons(dependency);
  const roots = [...new Set(addons.map((addon) => path.dirname(addon.dir)))];
  const found = roots.map((root) => path.join(root, dependency)).find(isDirectory);
  if (!found) {
    throw new CliError(`Dependency "${dependency}" is neither a folder nor a sibling of the addon (looked in ${roots.join(', ')}).`);
  }
  return discoverAddons(found);
}

/** The addon `name` in the folder that `addon` is in, whatever the case of its letters. */
export function neighbour(addon, name) {
  const parent = path.dirname(addon.dir);
  const folder = readdirSync(parent).find((entry) => entry.toLowerCase() === name.toLowerCase());
  return folder && isDirectory(path.join(parent, folder)) ? readAddon(path.join(parent, folder)) : null;
}

export function parseToc(source) {
  const fields = {};
  const files = [];
  source.replace(/^\uFEFF/, '').split(/\r?\n/).forEach((raw, index) => {
    const line = raw.trim();
    const field = /^##\s*([^:]+?)\s*:\s*(.*)$/.exec(line);
    if (field) fields[field[1].toLowerCase()] = field[2];
    else if (line && !line.startsWith('#')) files.push({ line: index + 1, path: line });
  });
  const list = (value) => (value ?? '').split(',').map((item) => item.trim()).filter(Boolean);
  return {
    fields,
    files,
    interfaces: list(fields.interface).map(Number),
    dependencies: list(fields.dependencies ?? fields.requireddeps ?? fields.dependancies),
  };
}

/** Finds `relative` below `dir` ignoring case, as the client does. */
function findFile(dir, relative) {
  let current = dir;
  for (const part of relative.split(/[\\/]+/).filter((segment) => segment && segment !== '.')) {
    const direct = path.join(current, part);
    if (existsSync(direct)) {
      current = direct;
      continue;
    }
    const match = isDirectory(current) && readdirSync(current).find((name) => name.toLowerCase() === part.toLowerCase());
    if (!match) return null;
    current = path.join(current, match);
  }
  return current;
}

/** Error message and line for XML that is not well formed, or null. Not a validator: tags must balance. */
export function checkXml(source) {
  const lineAt = (index) => source.slice(0, index).split('\n').length;
  const open = [];
  const token = /<!--[\s\S]*?-->|<!\[CDATA\[[\s\S]*?\]\]>|<\?[\s\S]*?\?>|<!--|<!\[CDATA\[|<!DOCTYPE[^>]*>|<(\/?)([\w:.-]+)((?:\s+[\w:.-]+\s*=\s*(?:"[^"<]*"|'[^'<]*'))*)\s*(\/?)>|</g;
  for (let match; (match = token.exec(source)); ) {
    const [text, closing, tag, , selfClosing] = match;
    if (text === '<!--' || text === '<![CDATA[') return { message: `unterminated ${text}`, line: lineAt(match.index) };
    if (text === '<') return { message: 'malformed tag', line: lineAt(match.index) };
    if (!tag || selfClosing) continue;
    if (!closing) {
      open.push({ tag, index: match.index });
      continue;
    }
    const last = open.pop();
    if (last?.tag !== tag) {
      const expected = last ? `expected </${last.tag}> (opened at line ${lineAt(last.index)})` : 'nothing is open';
      return { message: `unexpected </${tag}>, ${expected}`, line: lineAt(match.index) };
    }
  }
  const last = open.pop();
  return last ? { message: `<${last.tag}> is never closed`, line: lineAt(last.index) } : null;
}

/** Whether the conditions after a path in a .toc let this client, in English, load the file. */
function loadsHere(entry) {
  const condition = (name) => new RegExp(`\\[${name}\\s+([^\\]]+)\\]`, 'i').exec(entry)?.[1];
  const [allowed, excluded, locales] = ['AllowLoadGameType', 'ExcludeLoadGameType', 'AllowLoadTextLocale'].map(condition);
  if (allowed && !isGameType(allowed)) return false;
  if (excluded && isGameType(excluded)) return false;
  return !locales || /\benUS\b/i.test(locales);
}

const readings = new Map();

/** What the text of a .lua or .xml file says. A reload asks again for files that did not change. */
function readScript(file) {
  const { mtimeMs, size } = statSync(file);
  const known = readings.get(file);
  if (known?.mtimeMs === mtimeMs && known.size === size) return known;
  const source = readFileSync(file, 'utf8');
  const reading = { mtimeMs, size, error: null, refs: [], includes: [] };
  if (/\.lua$/i.test(file)) {
    const { error, refs } = checkLua(source);
    Object.assign(reading, { error, refs });
  } else {
    reading.error = checkXml(source);
    const code = source.replace(/<!--[\s\S]*?-->/g, (comment) => comment.replace(/[^\n]/g, ' '));
    for (const match of code.matchAll(/<(?:\w+:)?(?:Script|Include)\s[^>]*?\bfile\s*=\s*["']([^"']+)["']/gi)) {
      reading.includes.push({ reference: match[1], line: code.slice(0, match.index).split('\n').length });
    }
  }
  readings.set(file, reading);
  return reading;
}

/** Reads every file the .toc loads (following XML includes). */
export function inspectAddon(addon) {
  const toc = parseToc(readFileSync(addon.toc, 'utf8'));
  const problems = [];
  const files = new Set([addon.toc]);
  const refs = new Map();
  const relative = (file) => path.relative(addon.dir, file);
  const report = (file, line, message) => problems.push({ addon: addon.name, file, path: relative(file), line, message });

  const visit = (from, dir, reference, line) => {
    const file = findFile(dir, reference) ?? findFile(addon.dir, reference);
    if (!file) return report(from, line, `file not found: ${reference}`);
    if (files.has(file)) return;
    files.add(file);
    if (/\.lua$/i.test(file)) {
      const { error, refs: found } = readScript(file);
      if (error) report(file, error.line, error.message);
      for (const [name, at] of found) if (!refs.has(name)) refs.set(name, { file, line: at });
    } else if (/\.xml$/i.test(file)) {
      const { error, includes } = readScript(file);
      if (error) return report(file, error.line, error.message);
      for (const { reference: included, line: at } of includes) visit(file, path.dirname(file), included, at);
    }
  };
  for (const entry of toc.files) {
    if (!loadsHere(entry.path)) continue;
    // Conditions such as [AllowLoadGameType mainline] follow the path; variables such as [Game] are part of it.
    const reference = entry.path.replace(/\s+\[.*$/, '').replace(/\[(\w+)\]/g, (text, name) => pathVariable(name) ?? text);
    if (reference.includes('[')) continue;
    visit(addon.toc, addon.dir, reference, entry.line);
  }
  return { toc, problems, refs, files };
}

/** Syntax problems of single files, for hot reload. */
export function checkFile(file) {
  if (!/\.(lua|xml)$/i.test(file)) return null;
  const source = readFileSync(file, 'utf8');
  return /\.lua$/i.test(file) ? checkLua(source).error : checkXml(source);
}

/** Null when the .toc lists the target interface version, else why the client would refuse it. */
export function tocOutdated(toc) {
  if (toc.interfaces.includes(TARGET.interface)) return null;
  const listed = toc.fields.interface ?? 'nothing';
  return `## Interface lists ${listed}, not ${TARGET.interface}; the ${TARGET.version} client marks the addon out of date`;
}
