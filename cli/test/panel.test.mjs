import assert from 'node:assert/strict';
import { spawn } from 'node:child_process';
import { once } from 'node:events';
import { existsSync, readFileSync, statSync, writeFileSync } from 'node:fs';
import path from 'node:path';
import { test } from 'node:test';
import { listEvents } from '../src/api.mjs';
import { editorCommand, findEditors } from '../src/editor.mjs';
import { parseFrames } from '../src/frames.mjs';
import { checkLive, liveCode, slashCode } from '../src/livestate.mjs';
import { findPanel, wrapEngine } from '../src/panel.mjs';
import { Problems } from '../src/problems.mjs';
import { Recents } from '../src/recents.mjs';
import { listWtf, readWtf, replaceSaved, savedFiles } from '../src/savedvars.mjs';
import { folder } from './helpers.mjs';

test('frames: names parts after their parents and passes the creator on', () => {
  const frames = parseFrames([
    'MyFrame [Button] (31x30.5) visible MEDIUM:8 @MyAddon x=-4, y=2.5, alpha=1.00',
    '  [anchor] CENTER -> UIParent:CENTER offset(0,0) -> (1,2)',
    '  .icon [Texture] (0x0) [stored=1x1] hidden LOW:-1 x=0, y=0, alpha=1.00 font="a b"',
    '    (anonymous) [Frame] (1x1) visible LOW:2 @Other x=0, y=0, alpha=1.00',
    'not a frame',
    'Next [Frame] (1x1) visible LOW:2 x=0, y=0, alpha=1.00',
  ].join('\n'));
  assert.deepEqual(frames.map(({ name, addon, visible }) => [name, addon, visible]), [
    ['MyFrame', 'MyAddon', true], ['MyFrame.icon', 'MyAddon', false], [null, 'Other', true], ['Next', null, true],
  ]);
  assert.deepEqual([frames[0].height, frames[0].x, frames[1].level, frames[0].details.length], [30.5, -4, -1, 1]);
});

test('live state: only known settings with sound values become Lua', () => {
  assert.throws(() => checkLive({ xp: 2 }), /cannot be 2/);
  assert.throws(() => checkLive({ moving: 1 }), /cannot be 1/);
  assert.equal(liveCode(checkLive({ players: 1, moving: true })), 'A_Admin.SetPartySize(0)\nA_Admin.SetMoving(true)');
  assert.equal(liveCode(checkLive({ players: 5 })), 'A_Admin.SetPartySize(4)');
  assert.equal(liveCode(checkLive({ players: 30 })), 'A_Admin.SetRaidSize(30)');
  assert.equal(liveCode(checkLive({ enemies: 20 })), 'Mecha.SetEnemies(20)');
  assert.throws(() => checkLive({ enemies: 21 }), /cannot be 21/);
  assert.match(liveCode({ xp: 0.5 }), /return 50000 end/);
  assert.throws(() => slashCode('reload'), /starts with/);
  assert.ok(slashCode(' /x ]] y ').includes('[=[\n/x ]] y]=]'));
});

test('events: the documented ones, with their payload', { skip: !listEvents().length && 'no API manifest' }, () => {
  assert.deepEqual(listEvents().find(({ name }) => name === 'UNIT_HEALTH')?.payload, ['unitTarget']);
});

test('editors: a template, URL schemes and the system default', () => {
  const env = { MECHA_EDITOR: '"/My Apps/ed" --at {file}:{line}' };
  assert.deepEqual(editorCommand('custom', '/a b.lua', 4, { env }), ['/My Apps/ed', '--at', '/a b.lua:4']);
  assert.deepEqual(editorCommand('custom', '/a.lua', 4, { env: { MECHA_EDITOR: 'vi' } }), ['vi', '/a.lua']);
  if (process.platform !== 'win32') assert.deepEqual(editorCommand('vscode', '/a b.lua', 4, { platform: 'darwin', env: {} }), ['/usr/bin/open', 'vscode://file/a%20b.lua:4']);
  assert.deepEqual(editorCommand('default', '/a.lua', 4, { platform: 'linux', env: {} }), ['xdg-open', '/a.lua']);
  assert.deepEqual(findEditors({ platform: 'darwin', env: {}, find: () => undefined }).map(({ id }) => id), ['default']);
});

test('recents: newest first, by the set of folders, without folders that are gone', (t) => {
  const dir = folder(t, { 'A/x': '', 'B/x': '', 'damaged.json': '{' });
  const [a, b] = ['A', 'B'].map((name) => path.join(dir, name));
  const recents = new Recents(path.join(dir, 'recents.json'));
  recents.remember({ paths: [a, b], names: ['A', 'B'] });
  recents.remember({ paths: [a], names: ['A'] });
  recents.remember({ paths: [path.join(dir, 'gone')], names: ['gone'] });
  recents.remember({ paths: [b, a], names: ['B', 'A'] });
  assert.deepEqual(recents.list().map(({ names }) => names), [['B', 'A'], ['A']]);
  recents.forget([a]);
  assert.equal(recents.find([a]), null);
  assert.deepEqual(new Recents(path.join(dir, 'damaged.json')).list(), []);
});

test('problems: counted together, the addon apart from the rest', (t) => {
  const problems = new Problems({ addons: [{ name: 'My', dir: path.join(folder(t), 'My') }] }, () => {});
  const same = { kind: 'blocked', side: 'addon', owner: 'My', message: 'X()', path: 'My/a.lua', line: 1 };
  problems.add(same);
  problems.add(same);
  problems.add({ ...same, line: 2, side: 'simulator' });
  problems.hold([{ addon: 'My', message: 'oops', file: '/My/b.lua', path: 'b.lua', line: 3 }]);
  assert.deepEqual(problems.list().map(({ kind, side, count }) => [kind, side, count]), [['syntax', 'addon', 1], ['blocked', 'addon', 2], ['blocked', 'simulator', 1]]);
  problems.clear();
  assert.equal(problems.list().length, 1, 'a file that is held back stays');
});

test('problems: a call that got a default answer replaces the note about that function', () => {
  const file = '/My/a.lua';
  const problems = new Problems({ addons: [{ name: 'My' }], locate: (source) => (source.endsWith('My/a.lua') ? { addon: 'My', path: 'a.lua', file } : null) }, () => {});
  for (const name of ['C_X.Y', 'C_X.YetAnother']) problems.add({ kind: 'unmodelledApi', side: 'simulator', owner: 'My', message: `${name} gives a default answer`, file, path: 'My/a.lua', line: 2 });
  assert.equal(problems.addItem({ t: 'unmodelled', name: 'C_X.Y', source: 'Interface/AddOns/Blizzard_Foo/b.lua', line: 9 }), false);
  assert.equal(problems.addItem({ t: 'unmodelled', name: 'C_X.Y', source: 'Interface/AddOns/My/a.lua', line: 9 }), true);
  assert.deepEqual(problems.list().map(({ kind, message, line }) => [kind, message, line]), [
    ['unmodelledApi', 'C_X.YetAnother gives a default answer', 2], ['unmodelledCall', 'C_X.Y gave a default answer', 9],
  ]);
});

test('saved variables: imports one character and leaves the WTF folder alone', (t) => {
  const dir = folder(t, {
    'WTF/Account/ACC#1/SavedVariables/My.lua': 'MyDB = { "real" }',
    'WTF/Account/ACC#1/SavedVariables/Other.lua': 'x = 1',
    'WTF/Account/ACC#1/Realm One/Hero/SavedVariables/My.lua': 'MyCharDB = 1',
    'session/SavedVariables/My.lua': 'MyDB = {}',
    'session/SavedVariables/Keep.lua': 'KeepDB = {}',
  });
  const wtf = path.join(dir, 'WTF');
  const session = path.join(dir, 'session');
  const hero = listWtf(wtf, ['My']).find(({ realm, character }) => realm === 'Realm One' && character === 'Hero');
  assert.throws(() => listWtf(dir, ['My']), /not a WTF folder/);
  assert.throws(() => readWtf(wtf, ['My'], { account: 'none' }), /No settings/);
  replaceSaved(session, ['My'], readWtf(wtf, ['My'], hero));
  assert.ok(savedFiles(session, ['My']).some(({ scope, file }) => scope === 'character' && readFileSync(file, 'utf8') === 'MyCharDB = 1'));
  assert.equal(readFileSync(path.join(session, 'SavedVariables/Keep.lua'), 'utf8'), 'KeepDB = {}');
  assert.equal(readFileSync(path.join(wtf, 'Account/ACC#1/SavedVariables/My.lua'), 'utf8'), 'MyDB = { "real" }');
});

test('panel: only when it is built', (t) => {
  const app = path.join(folder(t, { 'Mecha.app/Contents/MacOS/Mecha': '' }), 'Mecha.app');
  assert.ok(findPanel('darwin', app));
  assert.equal(findPanel('win32', app), null, 'a folder');
  const program = path.join(app, 'Contents/MacOS/Mecha');
  assert.equal(findPanel('win32', program), program);
  assert.equal(findPanel('linux', program), null);
  assert.equal(findPanel('darwin', path.join(app, 'none')), null);
});

test('panel: the engine becomes an app without a Dock icon, and follows new builds', { skip: process.platform !== 'darwin' }, (t) => {
  const dir = folder(t, { engine: 'one' });
  const app = path.join(dir, 'Game.app');
  const engine = path.join(dir, 'engine');
  const program = wrapEngine(app, engine);
  assert.match(readFileSync(path.join(app, 'Contents/Info.plist'), 'utf8'), /LSUIElement<\/key><true/);
  assert.ok(existsSync(path.join(app, 'Contents/Resources/icon.icns')));
  const { ino } = statSync(program);
  wrapEngine(app, engine);
  assert.equal(statSync(program).ino, ino, 'not copied again');
  writeFileSync(engine, 'newer');
  assert.equal(readFileSync(wrapEngine(app, engine), 'utf8'), 'newer');
});

test('guard: ends the game when its owner is killed', async (t) => {
  const leftover = path.join(folder(t, { 'stage/x': '' }), 'stage');
  const owner = spawn(process.execPath, ['--input-type=module', '-e', `
    import { spawn } from 'node:child_process';
    import { Guard } from ${JSON.stringify(new URL('../src/guard.mjs', import.meta.url).href)};
    const game = spawn(process.execPath, ['-e', 'setInterval(() => {}, 1000)'], { stdio: 'ignore', detached: true });
    new Guard().watch({ pid: game.pid, endpoint: null, folder: ${JSON.stringify(leftover)} });
    console.log(game.pid);
    setInterval(() => {}, 1000);`]);
  const pid = Number(String((await once(owner.stdout, 'data'))[0]));
  process.kill(pid, 0);
  await new Promise((resolve) => setTimeout(resolve, 300)); // until the guard has read the line
  owner.kill('SIGKILL');
  const deadline = Date.now() + 5000;
  while (existsSync(leftover) && Date.now() < deadline) await new Promise((resolve) => setTimeout(resolve, 20));
  assert.equal(existsSync(leftover), false);
  assert.throws(() => process.kill(pid, 0));
});
