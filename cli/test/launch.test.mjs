import assert from 'node:assert/strict';
import { mkdirSync, realpathSync, symlinkSync } from 'node:fs';
import path from 'node:path';
import { PassThrough } from 'node:stream';
import { test } from 'node:test';
import { foldersToOpen, openArguments } from '../src/commands/launch.mjs';
import { addonsMeantBy, installedAddons } from '../src/discover.mjs';
import { pickAddon, pickerAnswer, pickerChoices } from '../src/picker.mjs';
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
    { name: 'Alpha', dir: path.join(addOns('_retail_'), 'Alpha'), clients: ['_retail_'] },
    { name: 'Mine', dir: path.join(dir, 'repo/Mine'), clients: ['_retail_', '_xptr_'] },
  ]);
  assert.deepEqual(installedAddons(null), []);
});

test('macOS: hands Mecha\'s own variables and the folders to the app', () => {
  assert.deepEqual(openArguments('/Mecha.app', ['/a b'], { MECHA_ENGINE: '/e', PATH: '/bin', WOW_SIM_NO_SOUND: '1' }),
    ['-a', '/Mecha.app', '--env', 'MECHA_ENGINE=/e', '--env', 'WOW_SIM_NO_SOUND=1', '/a b']);
});

test('picker: a number, a name, a folder or Enter', async (t) => {
  const dir = folder(t, { 'My Addon/Real.toc': '' });
  const choices = pickerChoices([{ names: ['Last'], paths: ['/r/Last'] }], [{ name: 'Last', dir: '/r/Last' }, { name: 'Other', dir: '/w/Other' }]);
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
