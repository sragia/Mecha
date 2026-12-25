import { copyFileSync, cpSync, existsSync, mkdirSync, mkdtempSync, readFileSync, readdirSync, realpathSync, renameSync, rmSync, statSync } from 'node:fs';
import { tmpdir } from 'node:os';
import path from 'node:path';
import { describeLink, linkId, parseLink } from '../../panel/github.js';
import { discoverAddons, readAddon } from './addons.mjs';
import { CliError } from './errors.mjs';
import { fetchGit, git, packageSource } from './packager.mjs';
import { readStore, writeStore } from './store.mjs';
import { unpack } from './zip.mjs';

// Addons from a link. A repository on GitHub gives its newest release, as players get it; one without releases, or a link to a
// branch, commit or pull request, gives the source with the libraries that belong to it. An archive that somebody downloaded works too.

const FILE = 'download.json';
const ADDONS = 'addons';
const AGENT = 'Mecha';
const MOST_BYTES = 400 << 20;
/** What the packager calls this client in what it writes about a release, and how it names the archives for others. */
const FLAVOUR = 'mainline';
const OTHER_CLIENT = /[-_.](nolib|classic|vanilla|era|bcc|tbc|wrath|cata|mists)\b/i;

const isFolder = (dir) => statSync(dir, { throwIfNoEntry: false })?.isDirectory() ?? false;
const isArchive = (text) => /\.zip$/i.test(text) && existsSync(text);
/** Whether Mecha gets addons from this: a link, or an archive on this computer. */
export const isDownload = (text) => isArchive(text) || Boolean(parseLink(text));

async function get(url, tell = () => {}) {
  let answer;
  try {
    answer = await fetch(url, { headers: { 'user-agent': AGENT }, signal: AbortSignal.timeout(600_000) });
  } catch (error) {
    throw new CliError(`${new URL(url).host} does not answer: ${error.cause?.message ?? error.message}`);
  }
  if (!answer.ok) return null;
  const size = Number(answer.headers.get('content-length')) || null;
  const chunks = [];
  let received = 0;
  for await (const chunk of answer.body) {
    chunks.push(chunk);
    received += chunk.length;
    if (Math.max(received, size) > MOST_BYTES) throw new CliError('The file is too large for an addon.');
    tell(received, size);
  }
  return Buffer.concat(chunks);
}
const getJson = async (url) => {
  const data = await get(url);
  try {
    return data && JSON.parse(data);
  } catch {
    return null;
  }
};

const filesIn = (folder) => readdirSync(folder, { recursive: true, withFileTypes: true }).filter((entry) => entry.isFile())
  .map((entry) => path.relative(folder, path.join(entry.parentPath, entry.name)));

/** Makes `to` the same as `from`. The game may run with it and look for changes, so only those are written, all at once. */
function replace(from, to) {
  mkdirSync(to, { recursive: true });
  const wanted = filesIn(from);
  const there = new Set(filesIn(to));
  const changed = wanted.filter((name) => !there.has(name) || !readFileSync(path.join(from, name)).equals(readFileSync(path.join(to, name))));
  const isWanted = new Set(wanted);
  for (const name of there) if (!isWanted.has(name)) rmSync(path.join(to, name));
  for (const name of readdirSync(to)) if (!existsSync(path.join(from, name))) rmSync(path.join(to, name), { recursive: true });
  for (const name of changed) {
    mkdirSync(path.dirname(path.join(to, name)), { recursive: true });
    copyFileSync(path.join(from, name), path.join(to, name));
  }
}

/** The addons that were downloaded, each link in a folder of its own below `root`. */
export class Downloads {
  constructor(root, { web = 'https://github.com', api = 'https://api.github.com' } = {}) {
    Object.assign(this, { root, web, api, running: new Map() });
  }

  list() {
    return existsSync(this.root) ? readdirSync(this.root).map((id) => this.find(id)).filter(Boolean) : [];
  }

  /** `{ id, link, from, version, isFixed, missing, fetchedAt, paths }`, where `paths` are the folders of its addons, or null. */
  find(id) {
    const folder = path.join(this.root, id, ADDONS);
    if (!existsSync(path.join(this.root, id, FILE)) || !existsSync(folder)) return null;
    const real = realpathSync(folder);
    const paths = readdirSync(real).map((name) => path.join(real, name)).filter((dir) => isFolder(dir) && readAddon(dir));
    return paths.length ? { missing: [], ...readStore(path.join(this.root, id, FILE), {}), id, paths } : null;
  }

  /** What was downloaded from the same link before, or null. */
  known(link) {
    return this.find(this.idOf(link));
  }

  idOf(link) {
    const wanted = isArchive(link) ? { zip: `file:///${encodeURIComponent(path.basename(link))}` } : parseLink(link);
    if (!wanted) throw new CliError('Mecha can take a link to a repository on GitHub or to a .zip file. From other sites, download the .zip file and drop it on the window.');
    return linkId(wanted);
  }

  remove(id) {
    if (!this.find(id)) throw new CliError('That download is gone already.');
    rmSync(path.join(this.root, id), { recursive: true, force: true });
  }

  /** Files that somebody changed since they were downloaded. The clock and the times of files differ by a little. */
  edited({ id, fetchedAt }) {
    const folder = path.join(this.root, id, ADDONS);
    return filesIn(folder).filter((name) => !path.basename(name).startsWith('.') && statSync(path.join(folder, name)).mtimeMs > fetchedAt + 10);
  }

  /**
   * Fetches what a link means, or a newer version of it. `tell({ text, share })` says how far it is. Returns the download, with
   * `was`, the version that was there before. One with files that somebody changed is left alone; `edited` has their names.
   */
  async get(link, tell = () => {}) {
    const id = this.idOf(link);
    const running = this.running.get(id) ?? this.fetch(link.trim(), id, tell).finally(() => this.running.delete(id));
    this.running.set(id, running);
    return running;
  }

  async fetch(link, id, tell) {
    const known = this.find(id);
    const edited = known ? this.edited(known) : [];
    if (edited.length) return { ...known, was: known.version, edited };
    const work = mkdtempSync(path.join(tmpdir(), 'mecha-download-'));
    try {
      const complete = known && !known.missing.length ? known.version : null;
      const found = isArchive(link) ? await this.unpack(readFileSync(link), work, tell) : await this.addonsOf(parseLink(link), work, complete, tell);
      if (!found) return { ...known, was: known.version, edited };
      const folder = path.join(work, ADDONS);
      if (!existsSync(folder) || !readdirSync(folder).some((name) => isFolder(path.join(folder, name)) && readAddon(path.join(folder, name)))) {
        throw new CliError('There is no addon in it: no folder has a .toc file.');
      }
      replace(folder, path.join(this.root, id, ADDONS));
      const about = isArchive(link) ? { from: 'a file', version: path.basename(link).replace(/\.zip$/i, ''), isFixed: true } : describeLink(parseLink(link));
      writeStore(path.join(this.root, id, FILE), { link, from: about.from, version: found.version ?? about.version ?? about.name, isFixed: about.isFixed, missing: found.missing, fetchedAt: Date.now() });
      return { ...this.find(id), was: known?.version ?? null, edited };
    } finally {
      rmSync(work, { recursive: true, force: true, maxRetries: 5 });
    }
  }

  /** Puts the addon folders into `work/addons`. Returns `{ version, missing }`, or null when `known` is that version. */
  async addonsOf(wanted, work, known, tell) {
    if (wanted.zip) return this.download(wanted.zip, work, tell);
    const { owner, repo } = wanted;
    const repository = `${this.web}/${owner}/${repo}`;
    if (!wanted.ref && !wanted.commit && !wanted.pull) {
      tell({ text: 'Looking for the newest release' });
      const release = await this.release(repository, wanted);
      if (release) return release.version === known ? null : { ...(await this.download(release.url, work, tell)), version: release.version };
      if (wanted.tag) throw new CliError(`${owner}/${repo} has no release ${wanted.tag} with an archive in it.`);
    }
    tell({ text: 'Fetching the source' });
    const source = path.join(work, 'source');
    let commit;
    let place;
    try {
      place = await this.place(repository, wanted);
      commit = await fetchGit(repository, place.ref, source);
    } catch (error) {
      if (/couldn't find remote ref/.test(error.message)) throw new CliError(`${owner}/${repo} has no ${wanted.pull ? `pull request ${wanted.pull}` : `branch or tag ${place.ref}`}.`);
      if (/not found|could not read|authentication|terminal prompts/i.test(error.message)) throw new CliError(`GitHub has no repository ${owner}/${repo} that you may read.`);
      throw error;
    }
    const version = [wanted.pull ? `pull request ${wanted.pull}` : wanted.ref && place.ref, commit].filter(Boolean).join(' ');
    if (version === known) return null;
    const target = path.join(work, ADDONS);
    if (!place.folder) return { version, missing: await packageSource(source, target, repo, (text) => tell({ text })) };
    // A link to a folder means the addons in it. The .pkgmeta file at the top is about the whole repository.
    const from = path.join(source, ...place.folder.split('/'));
    if (!isFolder(from)) throw new CliError(`${owner}/${repo} has no folder ${place.folder}.`);
    for (const addon of discoverAddons(from)) cpSync(addon.dir, path.join(target, addon.name), { recursive: true });
    return { version, missing: [] };
  }

  async download(url, work, tell) {
    const mb = (bytes) => (bytes / 1e6).toFixed(1);
    const data = await get(url, (received, size) => tell({ text: `Downloading ${mb(received)}${size ? ` of ${mb(size)}` : ''} MB`, share: size ? received / size : null }));
    if (!data) throw new CliError('There is no file at that address.');
    return this.unpack(data, work, tell);
  }

  /** Most archives hold the addon folders, some the files of one addon, and that of a repository has one folder around it. */
  async unpack(data, work, tell) {
    tell({ text: 'Unpacking' });
    const folder = path.join(work, 'zip');
    const target = path.join(work, ADDONS);
    unpack(data, folder);
    const [first, ...others] = existsSync(folder) ? readdirSync(folder) : [];
    if (!first) throw new CliError('The archive is empty.');
    const inner = path.join(folder, first);
    const isSource = readAddon(folder) || (!others.length && isFolder(inner) && !readAddon(inner));
    if (isSource) return { missing: await packageSource(readAddon(folder) ? folder : inner, target, 'Addon', (text) => tell({ text })) };
    renameSync(folder, target);
    return { missing: [] };
  }

  /** `{ url, version }` of the archive for this client, or null when there is no release with one. */
  async release(repository, { owner, repo, tag }) {
    const files = `${repository}/releases/${tag ? `download/${encodeURIComponent(tag)}` : 'latest/download'}`;
    const packaged = (await getJson(`${files}/release.json`))?.releases ?? [];
    const complete = packaged.filter(({ nolib, filename }) => !nolib && filename);
    const mine = complete.find(({ metadata }) => metadata?.some(({ flavor }) => flavor === FLAVOUR)) ?? complete[0];
    if (mine) return { url: `${files}/${encodeURIComponent(mine.filename)}`, version: mine.version ?? path.basename(mine.filename, '.zip') };
    const releases = `${this.api}/repos/${owner}/${repo}/releases`;
    const found = tag ? [await getJson(`${releases}/tags/${encodeURIComponent(tag)}`)] : await getJson(`${releases}?per_page=10`);
    for (const { tag_name: version, assets = [], draft } of (Array.isArray(found) ? found : []).filter(Boolean)) {
      const archives = draft ? [] : assets.filter(({ name }) => /\.zip$/i.test(name));
      const best = archives.find(({ name }) => !OTHER_CLIENT.test(name)) ?? archives[0];
      if (best) return { url: best.browser_download_url, version };
    }
    return null;
  }

  /** The version of the source that a link means, and the folder in it. The name of a branch can have a slash, like a path. */
  async place(repository, { ref, commit, pull }) {
    if (pull) return { ref: `pull/${pull}/head` };
    if (!ref) return { ref: commit ?? 'HEAD' };
    if (!ref.includes('/')) return { ref };
    const names = (await git('ls-remote', '--heads', '--tags', '--', repository)).split('\n').map((line) => /refs\/(?:heads|tags)\/(.+)$/.exec(line)?.[1]).filter(Boolean);
    const branch = names.filter((name) => ref === name || ref.startsWith(`${name}/`)).sort((a, b) => b.length - a.length)[0] ?? ref.split('/')[0];
    return { ref: branch, folder: ref.slice(branch.length + 1) || undefined };
  }
}
