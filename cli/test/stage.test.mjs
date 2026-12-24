import assert from 'node:assert/strict';
import { existsSync, readFileSync, readdirSync, renameSync, rmSync, writeFileSync } from 'node:fs';
import path from 'node:path';
import { test } from 'node:test';
import { discoverAddons } from '../src/addons.mjs';
import { Stage } from '../src/stage.mjs';
import { folder } from './helpers.mjs';

function setup(t, files, options) {
  const dir = path.join(folder(t, Object.fromEntries(Object.entries(files).map(([name, text]) => [`Foo/${name}`, text]))), 'Foo');
  const stage = new Stage(discoverAddons(dir), options);
  t.after(() => stage.remove());
  const update = () => {
    const changes = stage.diff();
    stage.apply(changes);
    return changes.map(({ file, removed }) => (removed ? `-${file}` : file)).sort();
  };
  return { dir, stage, update, staged: (file) => path.join(stage.addonsDir, 'Foo', file) };
}

test('copies the addon and the bridge, and nothing hidden', (t) => {
  const { stage, staged } = setup(t, { 'Foo.toc': 'a.lua', 'a.lua': 'x = 1', '.git/HEAD': 'x', 'a.lua.swp': '', 'a.lua~': '' });
  assert.deepEqual(readdirSync(stage.addonsDir).sort(), ['!Mecha', 'Foo']);
  assert.deepEqual(readdirSync(staged('.')).sort(), ['Foo.toc', 'a.lua']);
  stage.remove();
  assert.ok(!existsSync(stage.root));
});

test('sees edits, files replaced on save, new and removed files', (t) => {
  const { dir, update, staged } = setup(t, { 'Foo.toc': 'a.lua', 'a.lua': 'one', 'art/x.tga': 'x' });
  assert.deepEqual(update(), []);
  writeFileSync(path.join(dir, 'a.lua'), 'edited');
  assert.deepEqual(update(), ['a.lua']);
  writeFileSync(path.join(dir, 'a.lua.tmp~'), 'replaced');
  renameSync(path.join(dir, 'a.lua.tmp~'), path.join(dir, 'a.lua'));
  assert.deepEqual(update(), ['a.lua']);
  assert.equal(readFileSync(staged('a.lua'), 'utf8'), 'replaced');
  rmSync(path.join(dir, 'art'), { recursive: true });
  writeFileSync(path.join(dir, 'b.lua'), 'new');
  assert.deepEqual(update(), ['-art/x.tga', 'b.lua']);
  assert.ok(!existsSync(staged('art')));
});

test('opens the private table in the copy only', (t) => {
  const { dir, staged } = setup(t, { 'Foo.toc': '\uFEFF## Title: Foo\r\na.lua\r\n', 'a.lua': '' }, { accessTables: true });
  assert.match(readFileSync(staged('Foo.toc'), 'utf8'), /^\uFEFF## AllowAddOnTableAccess: 1\n## Title: Foo\r\n/);
  assert.doesNotMatch(readFileSync(path.join(dir, 'Foo.toc'), 'utf8'), /AllowAddOnTableAccess/);
});

test('finds the author\'s file for a path in an error', (t) => {
  const { dir, stage } = setup(t, { 'Foo.toc': '', 'Sub/Bar.lua': '', 'Sub/FooBar.lua': '' });
  const expected = path.join(dir, 'Sub', 'Bar.lua');
  for (const reference of [
    'Interface/AddOns/Foo/Sub/Bar.lua',
    'Interface\\AddOns\\Foo\\Sub\\Bar.lua',
    'C:\\Users\\Me\\AppData\\Local\\Temp\\mecha-Ab12\\Interface\\AddOns\\Foo\\Sub\\Bar.lua',
    'interface/addons/foo/sub/bar.LUA',
    '...ace/AddOns/Foo/Sub/Bar.lua',
    '...Ons\\Foo\\Sub\\Bar.lua',
  ]) assert.equal(stage.locate(reference)?.file, expected, reference);
  assert.equal(stage.locate('Interface/AddOns/Other/Sub/Bar.lua'), null);
});
