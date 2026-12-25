import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import path from 'node:path';
import { test } from 'node:test';
import { commitTo, describe, mergeSources, pinnedRevision } from './upstream.mjs';

const LINES = ['one', 'two', 'three', 'four', 'five', 'six', 'seven', 'eight', 'nine'];

function repository(root, name) {
  const dir = path.join(root, name);
  mkdirSync(dir, { recursive: true });
  const git = (...args) => execFileSync('git', ['-c', 'user.name=t', '-c', 'user.email=t@t', '-c', 'core.autocrlf=false', ...args], { cwd: dir, encoding: 'utf8' }).trim();
  git('init', '-q', '-b', 'main');
  const commit = (files, message) => {
    for (const [file, text] of Object.entries(files)) {
      mkdirSync(path.dirname(path.join(dir, file)), { recursive: true });
      if (text === null) rmSync(path.join(dir, file));
      else writeFileSync(path.join(dir, file), text);
    }
    git('add', '-A');
    git('commit', '-q', '-m', message);
    return git('rev-parse', 'HEAD');
  };
  return { dir, git, commit };
}

const changed = (line, to) => `${LINES.map((text) => (text === line ? to : text)).join('\n')}\n`;

/** Upstream at `base`, and Mecha with a copy of it in engine/ that was changed since. */
function setUp(t) {
  const root = mkdtempSync(path.join(tmpdir(), 'mecha-upstream-test-'));
  t.after(() => rmSync(root, { recursive: true, force: true }));
  const theirs = repository(root, 'theirs');
  const base = theirs.commit({ 'a.txt': changed(), 'gone.txt': 'x\n', 'dir/b.txt': changed() }, 'first');
  const ours = repository(root, 'ours');
  ours.commit({
    'README.md': 'mecha\n', 'engine/UPSTREAM': `${base}\n`, 'engine/a.txt': changed('one', 'ONE'), 'engine/gone.txt': 'x\n',
    'engine/dir/b.txt': changed('five', 'ours'), 'engine/own.txt': 'own\n',
  }, 'mecha');
  return { theirs, ours, source: { name: 'theirs', folder: 'engine', url: theirs.dir, branch: 'main' } };
}

test('nothing new', (t) => {
  const { ours, source } = setUp(t);
  const [merge] = mergeSources(ours.dir, [source]);
  assert.deepEqual([merge.commits, merge.conflicts, merge.tree], [[], [], null]);
});

test('changes of both sides come together on a branch', (t) => {
  const { theirs, ours, source } = setUp(t);
  const tip = theirs.commit({ 'a.txt': changed('nine', 'NINE'), 'gone.txt': null, 'new.txt': 'new\n' }, 'second <b> #3');
  const merges = mergeSources(ours.dir, [source]);
  assert.deepEqual(merges[0].conflicts, []);
  commitTo(ours.dir, 'upstream', merges);
  const show = (file) => ours.git('show', `upstream:${file}`);
  assert.equal(show('engine/a.txt'), changed('one', 'ONE').replace('nine', 'NINE').trim());
  assert.deepEqual(ours.git('ls-tree', '-r', '--name-only', 'upstream').split('\n'),
    ['README.md', 'engine/UPSTREAM', 'engine/a.txt', 'engine/dir/b.txt', 'engine/new.txt', 'engine/own.txt']);
  assert.equal(show('engine/UPSTREAM'), tip);
  assert.equal(ours.git('rev-parse', 'upstream^'), ours.git('rev-parse', 'main'));
  assert.equal(ours.git('status', '--porcelain'), '', 'the working tree stays as it is');
  assert.equal(readFileSync(path.join(ours.dir, 'engine/gone.txt'), 'utf8'), 'x\n');
  const text = describe(merges);
  assert.match(text, /1 commits up to/);
  assert.match(text, /second \\<b\\> \\#3/);
  assert.match(text, /without conflicts/);
});

test('the same lines changed on both sides are marked', (t) => {
  const { theirs, ours, source } = setUp(t);
  theirs.commit({ 'dir/b.txt': changed('five', 'theirs') }, 'second');
  const merges = mergeSources(ours.dir, [source]);
  assert.deepEqual(merges[0].conflicts, ['engine/dir/b.txt']);
  commitTo(ours.dir, 'upstream', merges);
  assert.match(ours.git('show', 'upstream:engine/dir/b.txt'), /<<<<<<<[^]*ours[^]*=======[^]*theirs[^]*>>>>>>>/);
  assert.match(describe(merges), /1 files have conflict marks/);
});

test('the Lua machine is the revision that wow-ui-sim uses, also on another branch', (t) => {
  const { theirs, ours, source } = setUp(t);
  const lua = repository(path.dirname(theirs.dir), 'lua');
  const first = lua.commit({ 'vm.txt': changed() }, 'first');
  lua.git('switch', '-q', '-c', 'lane');
  const used = lua.commit({ 'vm.txt': changed('two', 'TWO') }, 'used');
  lua.git('switch', '-q', 'main');
  lua.commit({ 'vm.txt': changed('three', 'THREE') }, 'not used');
  theirs.commit({ 'Cargo.toml': `[dependencies]\nlua = { git = "x", rev = "${used}" }\n` }, 'second');
  ours.commit({ 'vm/UPSTREAM': `${first}\n`, 'vm/vm.txt': changed('nine', 'ours') }, 'lua');
  const merges = mergeSources(ours.dir, [source, { name: 'lua', folder: 'vm', url: lua.dir, pinnedBy: 'theirs' }]);
  assert.deepEqual([merges[1].tip, merges[1].commits.length, merges[1].conflicts], [used, 1, []]);
  commitTo(ours.dir, 'upstream', merges);
  assert.equal(ours.git('show', 'upstream:vm/vm.txt'), changed('nine', 'ours').replace('two', 'TWO').trim());
  assert.throws(() => pinnedRevision('lua = "1.0"\n', 'lua'), /names no revision of lua/);
});
