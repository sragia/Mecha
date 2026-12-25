import { execFile } from 'node:child_process';
import { cpSync, existsSync, mkdirSync, readFileSync, readdirSync, renameSync, rmSync, writeFileSync } from 'node:fs';
import path from 'node:path';
import { promisify } from 'node:util';
import { readAddon } from './addons.mjs';
import { CliError } from './errors.mjs';
import { safeParts } from './zip.mjs';

// The source of an addon is often not complete: its .pkgmeta file names the libraries and folders that the BigWigs packager
// puts together for a release. This does the same for sources, https://github.com/BigWigsMods/packager/wiki.

const AGENT = 'Mecha';
const MOST_FILES = 500;
const AT_ONCE = 6;
const run = promisify(execFile);
// Nothing in a repository may run here, nothing may ask, and links in it become plain files.
const ENV = { GIT_TERMINAL_PROMPT: '0', GIT_ASKPASS: '', SSH_ASKPASS: '', GIT_SSH_COMMAND: 'ssh -oBatchMode=yes', GIT_ALLOW_PROTOCOL: 'https:http:ssh' };
const GIT = [
  'core.symlinks=false', 'core.autocrlf=false', 'core.longpaths=true', 'core.hooksPath=/dev/null', 'advice.detachedHead=false',
  'url.https://github.com/.insteadOf=git@github.com:',
].flatMap((setting) => ['-c', setting]);

export async function git(...args) {
  try {
    return (await run('git', [...GIT, ...args], { maxBuffer: 1 << 26, timeout: 300_000, env: { ...process.env, ...ENV } })).stdout;
  } catch (error) {
    if (error.code === 'ENOENT') throw new CliError('Git is needed for this, and it is not installed.');
    throw new CliError((error.stderr || error.message).trim().split('\n').pop().replace(/^(fatal|error): /, ''));
  }
}

/** Puts one version of a repository, with its submodules, into an empty folder. Returns the short name of the commit. */
export async function fetchGit(url, ref, folder) {
  mkdirSync(folder, { recursive: true });
  await git('-C', folder, 'init', '--quiet');
  const get = (...options) => git('-C', folder, 'fetch', '--quiet', '--no-tags', ...options, '--', url, ref);
  await get('--depth', '1').catch((error) => {
    if (!/shallow/.test(error.message)) throw error;
    return get(); // a server without support for it
  });
  await git('-C', folder, 'checkout', '--quiet', 'FETCH_HEAD');
  await git('-C', folder, 'remote', 'add', '--', 'origin', url); // submodules may be given relative to it
  if (existsSync(path.join(folder, '.gitmodules'))) await git('-C', folder, 'submodule', '--quiet', 'update', '--init', '--recursive', '--depth', '1');
  const commit = await git('-C', folder, 'rev-parse', '--short', 'HEAD');
  rmSync(path.join(folder, '.git'), { recursive: true, force: true });
  return commit.trim();
}

/** The parts of a .pkgmeta file that matter here. It is YAML, of which only simple values and one or two levels are used. */
export function parsePkgmeta(text) {
  const plain = (value) => value.replace(/\s+#.*$/, '').trim().replace(/^(['"])(.*)\1$/, '$2');
  const meta = { name: null, externals: [], moves: [] };
  let section = null;
  let open = null;
  let depth = 0;
  for (const line of text.replace(/^\uFEFF/, '').split(/\r?\n/)) {
    const match = /^(\s*)(?!-|#)("[^"]*"|'[^']*'|[^:#]+?)\s*:(?:\s+(.*))?$/.exec(line);
    if (!match) continue;
    const [indent, key, value] = [match[1].length, plain(match[2]), plain(match[3] ?? '')];
    if (!indent) {
      [section, open] = [key, null];
      if (key === 'package-as') meta.name = value;
    } else if (section === 'move-folders') meta.moves.push({ from: key, to: value });
    else if (section === 'externals') {
      if (open && indent > depth) open[key] = value;
      else {
        [open, depth] = [{ into: key, url: value }, indent];
        meta.externals.push(open);
      }
    }
  }
  return meta;
}

/** Where an external comes from: `{ svn }`, or `{ git, ref, folder }`, by the rules of the packager. Null for what Mecha cannot fetch. */
export function externalSource({ url, tag, branch, commit, path: folder, type }) {
  const clean = url.replace(/\/+$/, '')
    .replace(/^\w+:\/\/git\.(wowace|curseforge)\.com\/(.+?)(\/mainline\.git)?$/, 'https://repos.$1.com/$2')
    .replace(/^\w+:\/\/svn\.(wowace|curseforge)\.com\/(.+?)(\/mainline)?(?=\/|$)/, 'https://repos.$1.com/$2');
  if (!/^https?:\/\//.test(clean) || ['hg', 'zip'].includes(type) || /\.zip(\?|$)/.test(clean)) return null;
  const wanted = commit ?? branch ?? tag ?? null;
  const [, curse, rest = ''] = /^(https:\/\/repos\.(?:wowace|curseforge)\.com\/wow\/[^/]+)(?:\/(.+))?$/.exec(clean) ?? [];
  if (curse && /^trunk(\/|$)/.test(rest)) return { svn: tag && tag !== 'latest' ? `${curse}/tags/${tag}${rest.slice('trunk'.length)}` : clean };
  if (type === 'svn' || (curse && rest.startsWith('tags/'))) return { svn: clean };
  const [, github, inside] = /^(https:\/\/github\.com\/[^/]+\/[^/]+)(?:\/(.+))?$/.exec(clean) ?? [];
  return { git: curse ?? github ?? clean, ref: wanted ?? 'HEAD', folder: folder ?? (curse ? rest || undefined : inside) };
}

/** The name of the newest version of a repository, for an external that asks for the latest tag. */
async function newestTag(url) {
  const tags = await git('ls-remote', '--tags', '--refs', '--sort=-version:refname', '--', url);
  return /refs\/tags\/(.+)/.exec(tags)?.[1] ?? 'HEAD';
}

async function read(url) {
  const answer = await fetch(url, { headers: { 'user-agent': AGENT }, signal: AbortSignal.timeout(60_000) });
  if (!answer.ok) throw new CliError(`${url} answers with ${answer.status}.`);
  return Buffer.from(await answer.arrayBuffer());
}

/** Copies a folder of a Subversion server, which shows it as a web page with links. */
async function fetchSvn(url, folder, left = { files: MOST_FILES }) {
  mkdirSync(folder, { recursive: true });
  const names = [...(await read(`${url}/`)).toString().matchAll(/<li><a href="([^"]+)">/g)].map(([, name]) => decodeURIComponent(name)).filter((name) => name !== '../');
  for (const name of names) {
    const parts = safeParts(name);
    if (parts?.length !== 1 || (left.files -= 1) < 0) throw new CliError(`${url} is not a folder of a library.`);
    if (name.endsWith('/')) await fetchSvn(`${url}/${encodeURIComponent(parts[0])}`, path.join(folder, parts[0]), left);
    else writeFileSync(path.join(folder, parts[0]), await read(`${url}/${encodeURIComponent(parts[0])}`));
  }
}

async function fetchExternal(external, target, work) {
  const source = externalSource(external);
  if (!source) throw new CliError('Mecha cannot fetch from that address');
  if (source.svn) return fetchSvn(source.svn, target);
  await fetchGit(source.git, source.ref === 'latest' ? await newestTag(source.git) : source.ref, work);
  const from = source.folder ? path.join(work, ...(safeParts(source.folder) ?? [])) : work;
  if (!existsSync(from)) throw new CliError('its folder is missing');
  cpSync(from, target, { recursive: true });
  rmSync(work, { recursive: true, force: true });
}

/**
 * Makes the addon folders of a source, below `target`. `source` is the folder with the source; it is used up. `tell(text)` says
 * what is going on. Returns the externals that could not be fetched. `fallback` is the name of an addon without one in its .pkgmeta or .toc.
 */
export async function packageSource(source, target, fallback, tell = () => {}) {
  const file = readdirSync(source).find((name) => /^(\.pkgmeta|pkgmeta\.yaml)$/i.test(name));
  const meta = file ? parsePkgmeta(readFileSync(path.join(source, file), 'utf8')) : { name: null, externals: [], moves: [] };
  const missing = [];
  const queue = meta.externals.map((external, index) => ({ external, work: `${target}-external-${index}` }));
  const count = queue.length;
  let done = 0;
  const worker = async () => {
    for (let item; (item = queue.shift()); ) {
      const parts = safeParts(item.external.into);
      tell(`Fetching libraries, ${done} of ${count}`);
      try {
        const folder = path.join(source, ...(parts ?? []));
        if (!parts) throw new CliError('its path leaves the addon');
        if (!existsSync(folder) || !readdirSync(folder).length) await fetchExternal(item.external, folder, item.work);
      } catch (error) {
        missing.push({ path: item.external.into, why: error.message });
        rmSync(item.work, { recursive: true, force: true });
      }
      done += 1;
    }
  };
  await Promise.all(Array.from({ length: AT_ONCE }, worker));

  // The repository becomes a folder named like the addon, and folders are moved out of it.
  const stage = `${target}-stage`;
  const within = (text) => path.join(stage, ...safeParts(text));
  const name = safeParts(meta.name ?? '')?.join('-') ?? readAddon(source)?.name ?? fallback;
  mkdirSync(stage, { recursive: true });
  renameSync(source, within(name));
  for (const { from, to } of meta.moves) {
    if (!safeParts(from) || !safeParts(to) || !existsSync(within(from))) continue;
    renameSync(within(from), `${stage}-moving`);
    cpSync(`${stage}-moving`, within(to), { recursive: true });
    rmSync(`${stage}-moving`, { recursive: true });
  }
  // Without a .toc of its own, a repository is a folder with addons.
  const inside = (folder) => readdirSync(folder, { withFileTypes: true }).filter((entry) => entry.isDirectory() && !entry.name.startsWith('.')).map((entry) => path.join(folder, entry.name));
  mkdirSync(target, { recursive: true });
  for (const folder of inside(stage).flatMap((top) => (readAddon(top) ? [top] : inside(top)))) {
    const addon = readAddon(folder);
    if (addon && !existsSync(path.join(target, addon.name))) renameSync(folder, path.join(target, addon.name));
  }
  rmSync(stage, { recursive: true });
  return missing;
}
