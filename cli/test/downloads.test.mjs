import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { existsSync, mkdirSync, readFileSync, readdirSync, statSync, utimesSync, writeFileSync } from 'node:fs';
import { createServer } from 'node:http';
import path from 'node:path';
import { test } from 'node:test';
import { describeLink, linkId, parseLink } from '../../panel/github.js';
import { Downloads } from '../src/downloads.mjs';
import { externalSource, parsePkgmeta } from '../src/packager.mjs';
import { withDownloads } from '../src/targets.mjs';
import { unpack } from '../src/zip.mjs';
import { folder, mecha, zip } from './helpers.mjs';

/** Serves a folder: files as they are, folders as a list of links, as a Subversion server does. Git reads a repository from it too. */
async function site(t, files = {}) {
  const root = folder(t, files);
  const asked = [];
  const server = createServer((request, response) => {
    const { pathname, search } = new URL(request.url, 'http://localhost');
    const file = path.join(root, ...`${decodeURIComponent(pathname)}${pathname.startsWith('/repos/') ? search.replace('?', '-') : ''}`.split('/'));
    asked.push(pathname);
    if (!existsSync(file)) return response.writeHead(404).end();
    if (!statSync(file).isDirectory()) return response.end(readFileSync(file));
    const names = readdirSync(file, { withFileTypes: true }).map((entry) => `<li><a href="${entry.name}${entry.isDirectory() ? '/' : ''}">x</a></li>`);
    response.end(`<ul><li><a href="../">..</a></li>${names.join('\n')}</ul>`);
  });
  await new Promise((resolve) => server.listen(0, '127.0.0.1', resolve));
  t.after(() => { server.closeAllConnections(); server.close(); });
  const address = `http://127.0.0.1:${server.address().port}`;
  const write = (name, content) => { mkdirSync(path.dirname(path.join(root, name)), { recursive: true }); writeFileSync(path.join(root, name), content); };
  /** Puts a repository at `name`; `branches` are `{ name: files }`, the first is the main one, `pull/1/head` is a pull request. */
  const repository = (name, branches) => {
    const work = folder(t);
    const git = (...args) => execFileSync('git', ['-C', work, '-c', 'user.name=Test', '-c', 'user.email=test@example.org', '-c', 'commit.gpgsign=false', '-c', 'core.autocrlf=false', ...args], { stdio: 'pipe' });
    git('init', '--quiet', '-b', Object.keys(branches)[0]);
    for (const [branch, content] of Object.entries(branches)) {
      if (branch !== Object.keys(branches)[0]) git('checkout', '--quiet', '-b', branch);
      for (const [file, text] of Object.entries(content)) { mkdirSync(path.dirname(path.join(work, file)), { recursive: true }); writeFileSync(path.join(work, file), text); }
      git('add', '-A');
      git('commit', '--quiet', '-m', branch);
      if (branch.startsWith('pull/')) git('update-ref', `refs/${branch}`, 'HEAD');
    }
    git('checkout', '--quiet', Object.keys(branches)[0]);
    const target = path.join(root, name);
    execFileSync('git', ['clone', '--quiet', '--mirror', work, target], { stdio: 'pipe' });
    execFileSync('git', ['-C', target, 'update-server-info'], { stdio: 'pipe' });
  };
  return { address, asked, write, repository, downloads: (dir = folder(t)) => new Downloads(path.join(dir, 'downloads'), { web: address, api: address }) };
}

const below = (dir) => readdirSync(dir, { recursive: true, withFileTypes: true }).filter((entry) => entry.isFile())
  .map((entry) => path.relative(dir, path.join(entry.parentPath, entry.name)).replaceAll('\\', '/')).sort();
const release = (version, files) => ({
  'releases/latest/download/release.json': JSON.stringify({ releases: [
    { name: 'A', version, filename: `A-${version}-classic.zip`, nolib: false, metadata: [{ flavor: 'classic', interface: 11507 }] },
    { name: 'A', version, filename: `A-${version}-nolib.zip`, nolib: true, metadata: [{ flavor: 'mainline', interface: 120200 }] },
    { name: 'A', version, filename: `A-${version}.zip`, nolib: false, metadata: [{ flavor: 'mainline', interface: 120200 }] },
  ] }),
  [`releases/latest/download/A-${version}.zip`]: zip(files),
});

test('links: what they mean', () => {
  const at = { owner: 'o', repo: 'My.Addon' };
  for (const [text, wanted] of Object.entries({
    'https://github.com/o/My.Addon': at, ' github.com/o/My.Addon/ ': at, 'http://www.github.com/o/My.Addon.git': at, 'git@github.com:o/My.Addon.git': at,
    'https://github.com/o/My.Addon/issues/4?x=1#y': at, 'https://github.com/o/My.Addon/releases': at,
    'https://github.com/o/My.Addon/releases/tag/v1.2': { ...at, tag: 'v1.2' }, 'https://github.com/o/My.Addon/tree/fix/bars/Sub': { ...at, ref: 'fix/bars/Sub' },
    'https://github.com/o/My.Addon/archive/refs/heads/main.zip': { ...at, ref: 'main' }, 'https://github.com/o/My.Addon/commit/0123abc': { ...at, commit: '0123abc' },
    'https://github.com/o/My.Addon/pull/12/files': { ...at, pull: '12' }, 'https://example.org/a/My%20Addon.zip?x': { zip: 'https://example.org/a/My%20Addon.zip?x' },
    'https://github.com/o/My.Addon/releases/download/v1/A.zip': { zip: 'https://github.com/o/My.Addon/releases/download/v1/A.zip' },
  })) assert.deepEqual(parseLink(text), wanted, text);
  for (const text of ['', 'cell', 'C:\\Addons\\Cell', '/a/b.zip', 'github.com', 'https://github.com/o', 'https://github.com/o/..%2F..', 'https://www.curseforge.com/wow/addons/x', 'file:///a.zip']) assert.equal(parseLink(text), null, text);
  assert.equal(linkId(parseLink('https://github.com/o/My.Addon/tree/fix/bars')), 'o-My.Addon-fix-bars');
  assert.deepEqual(describeLink(parseLink('https://example.org/a/My%20Addon.zip')), { name: 'My Addon', what: 'archive', from: 'example.org', isFixed: true });
  assert.equal(describeLink(parseLink('https://github.com/o/My.Addon/pull/12')).what, 'pull request 12');
});

test('downloads: the newest release for this client, and only what is new in the next', async (t) => {
  const { asked, write, downloads: make } = await site(t);
  const publish = (version, files) => Object.entries(release(version, files)).forEach(([name, content]) => write(`o/addon/${name}`, content));
  publish('1.0', { 'A/A.toc': 'A.lua', 'A/A.lua': 'x = 1', 'A/Old.lua': '', 'A_Options/A_Options.toc': '', '__MACOSX/A/._A.toc': '' });
  const downloads = make();
  const link = 'https://github.com/o/addon';
  assert.equal(downloads.known(link), null);
  const told = [];
  const first = await downloads.get(link, (now) => told.push(now));
  assert.deepEqual([first.id, first.version, first.was, first.from, first.missing, first.edited], ['o-addon', '1.0', null, 'GitHub', [], []]);
  assert.deepEqual(first.paths.map((dir) => path.basename(dir)), ['A', 'A_Options']);
  assert.equal(told[0].text, 'Looking for the newest release');
  assert.ok(told.some(({ text, share }) => /^Downloading 0\.\d of 0\.\d MB$/.test(text) && share === 1));

  asked.length = 0;
  assert.equal((await downloads.get(link)).was, '1.0');
  assert.deepEqual(asked, ['/o/addon/releases/latest/download/release.json'], 'the same version is not fetched again');

  const root = path.dirname(first.paths[0]);
  const long = new Date(2020, 1, 1);
  utimesSync(path.join(root, 'A/A.toc'), long, long);
  publish('1.1', { 'A/A.toc': 'A.lua', 'A/A.lua': 'x = 2', 'A/New/B.lua': '' });
  assert.deepEqual([(await downloads.get(link)).was, downloads.known(link).version], ['1.0', '1.1']);
  assert.deepEqual(below(root), ['A/A.lua', 'A/A.toc', 'A/New/B.lua']);
  assert.equal(statSync(path.join(root, 'A/A.toc')).mtimeMs, long.getTime(), 'what is the same is not written');

  // Somebody tries a change in it: that is never overwritten.
  const later = new Date(Date.now() + 1000);
  writeFileSync(path.join(root, 'A/A.lua'), 'x = 3');
  utimesSync(path.join(root, 'A/A.lua'), later, later);
  publish('1.2', { 'A/A.toc': 'A.lua' });
  const kept = await downloads.get(link);
  assert.deepEqual([kept.version, kept.edited.map((name) => path.basename(name))], ['1.1', ['A.lua']]);
  assert.equal(readFileSync(path.join(root, 'A/A.lua'), 'utf8'), 'x = 3');

  assert.deepEqual(downloads.list().map(({ id }) => id), ['o-addon']);
  downloads.remove('o-addon');
  assert.deepEqual(downloads.list(), []);
  assert.throws(() => downloads.remove('../x'), /gone already/);
});

test('downloads: releases without the packager, a certain release, and none', async (t) => {
  const { address, write, downloads } = await site(t);
  const asset = (name) => ({ name, browser_download_url: `${address}/files/${name}` });
  write('files/B-2.zip', zip({ 'B/B.toc': '' }));
  write('files/B-1.zip', zip({ 'B/B.toc': '', 'B/One.lua': '' }));
  write('repos/o/b/releases-per_page=10', JSON.stringify([{ tag_name: 'v3', assets: [asset('notes.txt')] }, { tag_name: 'v2', assets: [asset('B-2-classic.zip'), asset('B-2.zip')] }]));
  write('repos/o/b/releases/tags/v1', JSON.stringify({ tag_name: 'v1', assets: [asset('B-1.zip')] }));
  const all = downloads();
  assert.equal((await all.get('https://github.com/o/b')).version, 'v2');
  const old = await all.get('https://github.com/o/b/releases/tag/v1');
  assert.deepEqual([old.version, old.isFixed, below(old.paths[0])], ['v1', true, ['B.toc', 'One.lua']]);
  await assert.rejects(all.get('https://github.com/o/b/releases/tag/v9'), /has no release v9/);
  await assert.rejects(all.get('https://github.com/o/nothing'), /no repository o\/nothing/);
  await assert.rejects(all.get('https://www.curseforge.com/wow/addons/x'), /download the \.zip file/);
  await assert.rejects(new Downloads(folder(t), { web: 'http://127.0.0.1:1', api: 'http://127.0.0.1:1' }).get('https://github.com/o/b'), /does not answer/);
});

test('downloads: a source with its libraries, as the packager puts them together', async (t) => {
  const { address, write, repository, downloads } = await site(t);
  repository('libs/LibStub', { main: { 'LibStub.lua': 'stub', 'tests/x.lua': '' } });
  write('svn/LibOld/trunk/LibOld.lua', 'old');
  write('svn/LibOld/trunk/sub/More.lua', 'more');
  repository('o/src', {
    main: {
      'Src.toc': 'Core.lua', 'Core.lua': 'main', 'Src_Options/Src_Options.toc': '', 'docs/readme.md': '',
      '.pkgmeta': `package-as: Src
externals:
    Libs/LibStub:  # comment
        url: ${address}/libs/LibStub
        branch: main
    "Libs/LibOld":
        url: ${address}/svn/LibOld/trunk
        type: svn
    Libs/Gone: ${address}/libs/Gone
move-folders:
    Src/Src_Options: Src_Options
`,
    },
    'fix/bars': { 'Core.lua': 'fixed', 'tools/Extra/Extra.toc': '', 'tools/readme.md': '' },
    'pull/7/head': { 'Core.lua': 'proposed' },
  });
  const all = downloads();
  const link = 'https://github.com/o/src';
  const found = await all.get(link);
  const root = path.dirname(found.paths[0]);
  assert.deepEqual(below(root).filter((name) => !/docs|pkgmeta/.test(name)), ['Src/Core.lua', 'Src/Libs/LibOld/LibOld.lua', 'Src/Libs/LibOld/sub/More.lua', 'Src/Libs/LibStub/LibStub.lua', 'Src/Libs/LibStub/tests/x.lua', 'Src/Src.toc', 'Src_Options/Src_Options.toc']);
  assert.match(found.version, /^[0-9a-f]{7,}$/);
  assert.deepEqual(found.missing.map(({ path: name }) => name), ['Libs/Gone']);
  repository('libs/Gone', { main: { 'Gone.lua': '' } });
  assert.deepEqual((await all.get(link)).missing, [], 'what was missing is tried again');
  assert.ok(existsSync(path.join(root, 'Src/Libs/Gone/Gone.lua')));

  const core = ({ paths: [dir] }) => readFileSync(path.join(dir, 'Core.lua'), 'utf8');
  const branch = await all.get(`${link}/tree/fix/bars`);
  assert.deepEqual([core(branch), branch.version.split(' ')[0]], ['fixed', 'fix/bars']);
  const pull = await all.get(`${link}/pull/7`);
  assert.deepEqual([core(pull), pull.version.replace(/ \w+$/, '')], ['proposed', 'pull request 7']);
  const inFolder = await all.get(`${link}/tree/fix/bars/tools`);
  assert.deepEqual(inFolder.paths.map((dir) => path.basename(dir)), ['Extra']);
  await assert.rejects(all.get(`${link}/tree/nope`), /has no branch or tag nope/);
  await assert.rejects(all.get(`${link}/pull/8`), /has no pull request 8/);
  await assert.rejects(all.get(`${link}/tree/main/docs`), /No addon in/);
});

test('packager: where libraries come from', () => {
  assert.deepEqual(parsePkgmeta('package-as: "X"\nexternals:\n  Libs/A: https://a/b\n  Libs/C:\n    url: https://c\n    tag: latest\nignore:\n  - x: y\nmove-folders:\n  X/Y: Y\n'),
    { name: 'X', externals: [{ into: 'Libs/A', url: 'https://a/b' }, { into: 'Libs/C', url: 'https://c', tag: 'latest' }], moves: [{ from: 'X/Y', to: 'Y' }] });
  const source = (url, more) => externalSource({ url, ...more });
  assert.deepEqual(source('https://repos.wowace.com/wow/libstub/trunk'), { svn: 'https://repos.wowace.com/wow/libstub/trunk' });
  assert.deepEqual(source('https://repos.curseforge.com/wow/ace3/trunk/AceGUI-3.0', { tag: 'r1' }), { svn: 'https://repos.curseforge.com/wow/ace3/tags/r1/AceGUI-3.0' });
  assert.deepEqual(source('https://repos.curseforge.com/wow/libfoo', { tag: 'latest' }), { git: 'https://repos.curseforge.com/wow/libfoo', ref: 'latest', folder: undefined });
  assert.deepEqual(source('git://git.wowace.com/wow/libfoo/mainline.git'), { git: 'https://repos.wowace.com/wow/libfoo', ref: 'HEAD', folder: undefined });
  assert.deepEqual(source('https://github.com/o/r/Sub/Folder', { commit: 'abc' }), { git: 'https://github.com/o/r', ref: 'abc', folder: 'Sub/Folder' });
  assert.deepEqual([source('git@example.org:x'), source('https://a/b.zip'), source('file:///etc')], [null, null, null]);
});

test('archives: only files that belong to an addon are unpacked', async (t) => {
  const dir = folder(t);
  const into = (files, options) => () => unpack(zip(files, options), path.join(dir, 'x'));
  for (const name of ['../a.lua', 'A/../../a.lua', '/a.lua', 'C:/a.lua', 'A\\..\\..\\a.lua']) assert.throws(into({ [name]: '' }), /does not belong/, name);
  assert.throws(into({ link: 'target' }, { attributes: (0xa1ff << 16) >>> 0 }), /does not belong/);
  assert.throws(() => unpack(Buffer.from('nothing like it at all, just text'), dir), /not a zip/);
  const bad = zip({ 'A/A.toc': 'long enough to be packed, long enough to be packed' });
  bad[40] ^= 0xff;
  assert.throws(() => unpack(bad, path.join(dir, 'y')), /damaged/);
  assert.deepEqual(readdirSync(dir).filter((name) => name.endsWith('.lua')), []);

  // An archive from another site, saved by a browser: `mecha check it.zip`.
  const file = path.join(dir, 'Mine-1.0.zip');
  writeFileSync(file, zip({ 'Mine/Mine.toc': '' }));
  const { code, stderr } = await mecha(['check', file], { cwd: dir, env: { MECHA_DATA_DIR: dir, MECHA_ENGINE: '/no/engine' } });
  assert.match(stderr, /Mine-1\.0 from a file\n[\s\S]*Engine not found/);
  assert.equal(code, 3);
  assert.ok(existsSync(path.join(dir, 'downloads/zip-Mine-1.0/addons/Mine/Mine.toc')));
  writeFileSync(file, zip({ 'x.txt': '' }));
  await assert.rejects(new Downloads(path.join(dir, 'downloads')).get(file), /no folder has a \.toc/);
});

test('links on the command line: the copy from last time is used when there is no way to get another', async (t) => {
  const { write, downloads: make } = await site(t);
  Object.entries(release('1.0', { 'A/A.toc': '' })).forEach(([name, content]) => write(`o/a/${name}`, content));
  const dir = folder(t);
  const written = [];
  const output = { write: (text) => void written.push(text) };
  const link = 'https://github.com/o/a';
  const found = await withDownloads(['/x', link], { downloads: make(dir), output });
  assert.deepEqual([found[0], path.basename(found[1])], ['/x', 'A']);
  assert.equal(written.at(-1), '1.0 from GitHub\n');
  const offline = new Downloads(path.join(dir, 'downloads'), { web: 'http://127.0.0.1:1', api: 'http://127.0.0.1:1' });
  assert.deepEqual(await withDownloads([link], { downloads: offline, output }), found.slice(1));
  assert.match(written.at(-1), /does not answer[\s\S]*Using 1\.0 from last time/);
  await assert.rejects(withDownloads(['https://github.com/o/b'], { downloads: offline, output }), /does not answer/);
});
