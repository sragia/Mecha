import assert from 'node:assert/strict';
import { mkdirSync, realpathSync, symlinkSync } from 'node:fs';
import path from 'node:path';
import { PassThrough } from 'node:stream';
import { test } from 'node:test';
import { foldersToOpen, openArguments } from '../src/commands/launch.mjs';
import { addonsMeantBy, findInstalled, installedAddons, knownAddons } from '../src/discover.mjs';
import { pickAddon, pickerAnswer, pickerChoices } from '../src/picker.mjs';
import { addonsFor, foldersFor, isTarget } from '../src/targets.mjs';
import { Workspaces } from '../src/workspaces.mjs';
import { folder, mecha } from './helpers.mjs';

const names = (addons) => addons.map(({ name }) => name);

test('without a terminal nothing opens a window', async (t) => {
  const dir = folder(t, { 'MyAddon/MyAddon.toc': '', 'dev/dev.toc': '' });
  const env = { MECHA_PANEL: '/no/panel', MECHA_ENGINE: '/no/engine' };
  const plain = await mecha([], { cwd: path.join(dir, 'MyAddon'), env });
  assert.equal(plain.code, 2);
  assert.match(plain.stdout, /^Usage: mecha  /);
  const given = await mecha(['./MyAddon'], { cwd: dir, env });
  assert.equal(given.code, 2);
  assert.match(given.stderr, /needs a terminal[\s\S]*mecha check \.\/MyAddon/);
  assert.match((await mecha(['MyAddon', '--scenario', 'combat'], { cwd: dir, env })).stderr, /mecha dev MyAddon --scenario/);
  assert.match((await mecha(['dev'], { cwd: dir, env })).stderr, /Give the path/, 'a command wins over a folder');
  assert.match((await mecha(['toString'], { cwd: dir, env })).stderr, /Unknown command/);
});

test('the addon that a folder means', (t) => {
  const dir = folder(t, {
    'my-addon/MyAddon/MyAddon.toc': '', 'my-addon/OtherTool/OtherTool.toc': '', 'my-addon/README.md': '',
    'one/Sub/Sub.toc': '',
    'suite/Big/Big.toc': '', 'suite/Big_Options/Big_Options.toc': '',
    'AddOns/A/A.toc': '', 'AddOns/B/B.toc': '',
    'empty/x': '',
  });
  const meant = (name) => names(addonsMeantBy(path.join(dir, name)));
  assert.deepEqual(meant('one/Sub'), ['Sub']);
  assert.deepEqual(meant('one'), ['Sub']);
  assert.deepEqual(meant('my-addon'), ['MyAddon']);
  assert.deepEqual(meant('suite'), ['Big', 'Big_Options']);
  assert.deepEqual(meant('AddOns'), []);
  assert.deepEqual(meant('empty'), []);
  assert.deepEqual(meant('gone'), []);

  assert.deepEqual(foldersToOpen([], path.join(dir, 'my-addon')), [path.join(dir, 'my-addon/MyAddon')]);
  assert.deepEqual(foldersToOpen([], path.join(dir, 'empty')), []);
  assert.deepEqual(foldersToOpen(['one'], dir), [path.join(dir, 'one/Sub')]);
  assert.throws(() => foldersToOpen(['AddOns'], dir), /not clear which/);
});

test('the name of a workspace stands for its addons', async (t) => {
  const root = folder(t);
  const workspaces = new Workspaces(path.join(root, 'workspaces'));
  const { id } = workspaces.save({ name: 'Raid night', paths: ['/a/One', '/a/Two'], names: ['One', 'Two'], choices: { scenario: 'raid', size: { width: 800, height: 600 } }, ownSettings: true });
  assert.deepEqual([isTarget('raid NIGHT', workspaces), isTarget('Raid', workspaces)], [true, false]);
  assert.deepEqual(foldersFor(['Raid night', '/a/Three'], workspaces), [workspaces.folder(id), '/a/Three']);
  assert.deepEqual(foldersToOpen([workspaces.folder(id)], root, workspaces), [workspaces.folder(id)]);
  assert.deepEqual(addonsFor(['/a/Three'], workspaces), { paths: ['/a/Three'], options: {} });
  const { paths, options } = addonsFor(['Raid night'], workspaces);
  assert.deepEqual([paths, options.scenario, options.size, options.workspace, options.settings], [['/a/One', '/a/Two'], 'raid', '800x600', id, path.join(workspaces.folder(id), 'settings')]);
  assert.equal(addonsFor(['Raid night', '/a/Three'], workspaces).options.workspace, undefined, 'with others it is no longer that workspace');

  const real = path.join(folder(t, { 'Mine/Mine.toc': '' }), 'Mine');
  new Workspaces(path.join(root, 'workspaces')).save({ name: 'Just mine', paths: [real], names: ['Mine'] });
  const checked = await mecha(['check', 'Just mine'], { cwd: root, env: { MECHA_DATA_DIR: root, MECHA_ENGINE: '/no/engine' } });
  assert.match(checked.stderr, /Engine not found/, 'the addon was found');
  assert.match((await mecha(['Just mine'], { cwd: root, env: { MECHA_DATA_DIR: root } })).stderr, /needs a terminal/);
});

test('installed addons: each once, under its real folder', (t) => {
  const dir = realpathSync(folder(t, {
    'WoW/_retail_/Interface/AddOns/Alpha/Alpha.toc': '', 'WoW/_retail_/Interface/AddOns/Blizzard_X/Blizzard_X.toc': '',
    'WoW/_retail_/Interface/AddOns/NoToc/x.lua': '', 'WoW/_retail_/Interface/AddOns/file.txt': '',
    'WoW/Data/x': '', 'repo/Mine/Mine.toc': '',
  }));
  const addOns = (client) => path.join(dir, 'WoW', client, 'Interface/AddOns');
  mkdirSync(addOns('_xptr_'), { recursive: true });
  for (const client of ['_retail_', '_xptr_']) symlinkSync(path.join(dir, 'repo/Mine'), path.join(addOns(client), 'Mine'), 'junction');
  symlinkSync(path.join(dir, 'gone'), path.join(addOns('_xptr_'), 'Gone'), 'junction');
  assert.deepEqual(installedAddons(path.join(dir, 'WoW')), [
    { name: 'Alpha', paths: [path.join(addOns('_retail_'), 'Alpha')], parts: [], clients: ['_retail_'] },
    { name: 'Mine', paths: [path.join(dir, 'repo/Mine')], parts: [], clients: ['_retail_', '_xptr_'] },
  ]);
  assert.deepEqual(installedAddons(null), []);
  const known = knownAddons([path.join(dir, 'repo/Mine'), path.join(dir, 'gone'), path.join(addOns('_retail_'), 'NoToc')], path.join(dir, 'WoW'));
  assert.deepEqual(names(known), ['Alpha', 'Mine'], 'an installed addon that was opened before is there once, and nothing that is gone');
  assert.equal(findInstalled('ALPHA', path.join(dir, 'WoW')).name, 'Alpha');
  assert.equal(findInstalled('Beta', path.join(dir, 'WoW')), null);
});

test('known addons: the parts of an addon stand under it, as in the list of the game', (t) => {
  const dir = realpathSync(folder(t, {
    'Big/Big.toc': '', 'Big_Core/Big_Core.toc': '## Dependencies: Big', 'Big_Raid/Big_Raid.toc': '## RequiredDeps: Big_Core',
    'Other/Other.toc': '## Dependencies: Big', // needs it, and is still another addon
    'Voice1/Voice1.toc': '## Group: Voices', 'Voice2/Voice2.toc': '## Group: Voices',
  }));
  const rows = knownAddons(['Voice2', 'Big_Raid', 'Big', 'Other', 'Big_Core', 'Voice1'].map((name) => path.join(dir, name)), null);
  assert.deepEqual(rows.map(({ name, parts }) => [name, parts]), [['Big', ['Big_Raid', 'Big_Core']], ['Other', []], ['Voices', ['Voice2', 'Voice1']]]);
  assert.deepEqual(rows[0].paths, ['Big', 'Big_Raid', 'Big_Core'].map((name) => path.join(dir, name)));
});

test('macOS: hands Mecha\'s own variables and the folders to the app', () => {
  assert.deepEqual(openArguments('/Mecha.app', ['/a b'], { MECHA_ENGINE: '/e', PATH: '/bin', WOW_SIM_NO_SOUND: '1' }),
    ['-a', '/Mecha.app', '--env', 'MECHA_ENGINE=/e', '--env', 'WOW_SIM_NO_SOUND=1', '/a b']);
});

test('picker: a number, a name, a folder or Enter', async (t) => {
  const dir = folder(t, { 'My Addon/Real.toc': '' });
  const choices = pickerChoices([], [{ names: ['Last'], paths: ['/r/Last'] }], [{ name: 'Last', paths: ['/r/Last'] }, { name: 'Other', paths: ['/w/Other'] }]);
  assert.deepEqual(pickerChoices([{ name: 'Raid night', names: ['A', 'B'], folder: '/w/raid-night' }], [], []), [{ name: 'Raid night', paths: ['/w/raid-night'], note: 'A, B' }]);
  assert.deepEqual(names(choices), ['Last', 'Other']);
  assert.deepEqual(pickerAnswer('', choices), ['/r/Last']);
  assert.deepEqual(pickerAnswer('2', choices), ['/w/Other']);
  assert.deepEqual(pickerAnswer(' other ', choices), ['/w/Other']);
  assert.deepEqual(pickerAnswer(`"${path.join(dir, 'My Addon')}"`, choices), [path.join(dir, 'My Addon')]);
  assert.equal(pickerAnswer('9', choices), null);
  assert.equal(pickerAnswer('', []), null);

  const ask = async (text) => {
    const input = new PassThrough();
    const output = new PassThrough();
    let shown = '';
    output.on('data', (chunk) => (shown += chunk));
    const picked = pickAddon({ input, output, choices });
    for (const line of text) {
      await new Promise((resolve) => setImmediate(resolve));
      if (line === null) input.end();
      else input.write(line);
    }
    return { picked: await picked, shown };
  };
  const wrong = await ask(['77\n', '2\n']);
  assert.deepEqual(wrong.picked, ['/w/Other']);
  assert.match(wrong.shown, /1.*Last[\s\S]*2.*Other[\s\S]*No addon there/);
  assert.equal((await ask([null])).picked, null, 'Ctrl+D leaves');
});
