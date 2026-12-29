import assert from 'node:assert/strict';
import { existsSync, mkdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import path from 'node:path';
import { PassThrough } from 'node:stream';
import { test } from 'node:test';
import { fileURLToPath } from 'node:url';
import { copyFixture, folder, fixture, zip } from './helpers.mjs';
import { frontByMessage } from '../src/panel.mjs';

process.env.MECHA_CACHE_DIR = folder({ after: (work) => process.on('exit', work) });
delete process.env.WOW_SIM_NO_SOUND;
const { Backend, COMMAND_NAMES } = await import('../src/backend.mjs');
const { Downloads } = await import('../src/downloads.mjs');
const { Recents } = await import('../src/recents.mjs');
const { Workspaces } = await import('../src/workspaces.mjs');
const { useClient } = await import('../src/paths.mjs');
const { preferClient } = await import('../src/commands/launch.mjs');

const PROTOCOL_DOC = fileURLToPath(new URL('../../docs/CONTROL-PROTOCOL.md', import.meta.url));
const posix = { skip: process.platform === 'win32' && 'a script cannot stand in for an .exe' };

/** A backend and the other end of its streams. */
function connect(t, dir = folder(t), replaced = {}) {
  const opened = [];
  const backend = new Backend({
    program: () => fixture('fake-engine.mjs'), recents: new Recents(path.join(dir, 'recents.json')), workspaces: new Workspaces(path.join(dir, 'workspaces')), downloads: new Downloads(path.join(dir, 'downloads')),
    settingsFile: path.join(dir, 'settings.json'), openFile: async (...args) => void opened.push(args), ...replaced,
  });
  const input = new PassThrough();
  const output = new PassThrough();
  const messages = [];
  const waiting = new Set();
  let rest = '';
  output.setEncoding('utf8').on('data', (chunk) => {
    const lines = (rest + chunk).split('\n');
    rest = lines.pop();
    messages.push(...lines.map((line) => JSON.parse(line)));
    waiting.forEach((check) => check());
  });
  const gone = backend.attach(input, output);
  t.after(() => backend.quit());
  const last = (type) => messages.findLast((message) => message.type === type);
  const until = (what) => new Promise((resolve, reject) => {
    const timer = setTimeout(() => reject(new Error(`never: ${what}\n${JSON.stringify(last('state'))}`)), 10_000);
    const check = () => {
      const value = what();
      if (!value) return;
      clearTimeout(timer);
      waiting.delete(check);
      resolve(value);
    };
    waiting.add(check);
    check();
  });
  let id = 0;
  const call = async (command, args) => {
    const own = ++id;
    input.write(`${JSON.stringify({ id: own, command, args })}\n`);
    return until(() => messages.find((message) => message.type === 'reply' && message.id === own));
  };
  return { backend, input, messages, last, until, call, gone, opened, session: () => last('state')?.session };
}

/** The names in a value; those of list items below "name[]". */
function shape(value, prefix = '') {
  if (Array.isArray(value)) return value.length ? shape(value[0], `${prefix}[]`) : [];
  if (value === null || typeof value !== 'object') return [];
  return Object.entries(value).flatMap(([key, item]) => [`${prefix}.${key}`, ...shape(item, `${prefix}.${key}`)]);
}

test('protocol: refuses what it does not know, and keeps going', async (t) => {
  const { input, call, last, until } = connect(t);
  assert.equal((await until(() => last('hello'))).protocol, 1);
  input.write('nonsense\n');
  assert.deepEqual(await until(() => last('reply')), { type: 'reply', id: null, ok: false, error: 'Not a JSON line.' });
  assert.match((await call('toString')).error, /Unknown command/);
  assert.match((await call('reload')).error, /No addon is open/);
  assert.match((await call('open', { paths: 'x' })).error, /list of folders/);
  assert.match((await call('open', { paths: [folder(t, { 'A/A.toc': '', 'B/B.toc': '' })] })).error, /several addons in it.*A, B/);
  assert.equal(last('state').session, null);
});

test('protocol: the gear brings the window to the front, on Windows by a message to its app', async (t) => {
  const { call, until, last } = connect(t, folder(t), frontByMessage('win32'));
  assert.equal((await call('showOptions')).ok, true);
  await until(() => last('front'));
  assert.deepEqual(frontByMessage('darwin'), {});
});

test('protocol: every command is documented', () => {
  const doc = readFileSync(PROTOCOL_DOC, 'utf8');
  assert.deepEqual(COMMAND_NAMES.filter((name) => !doc.includes(`\`${name}\``)), []);
});

test('protocol: a session from opening to quitting', posix, async (t) => {
  const addon = copyFixture(t, 'MechaFixture');
  const { call, last, until, session, opened, messages } = connect(t);
  assert.equal((await call('open', { paths: [addon] })).error, undefined);
  assert.equal(session().phase, 'running');
  assert.ok(messages.some((message) => message.type === 'state' && message.session?.phase === 'starting'));
  assert.deepEqual(session().screen, { width: 1024, height: 768 });

  // The sample that the macOS app is tested with has to look like what is really sent.
  await call('saveWorkspace', { name: 'Mine', paths: [addon] });
  const sample = readFileSync(fixture('protocol.ndjson'), 'utf8').trim().split('\n').map((line) => JSON.parse(line));
  for (const type of ['hello', 'state']) {
    const real = shape(last(type));
    const sampled = shape(sample.find((message) => message.type === type));
    assert.deepEqual(sampled.filter((name) => !real.includes(name) && !name.includes('savedVariables.files[]')), []);
    assert.deepEqual(real.filter((name) => !sampled.includes(name)), []);
  }
  await call('deleteWorkspace', { id: 'mine' });

  await call('setCombat', { on: true });
  await until(() => session().combat === true);
  assert.equal((await call('setLive', { mounted: true })).ok, true);
  assert.equal(session().live.mounted, true);
  assert.match((await call('setLive', { players: 41 })).error, /cannot be 41/);
  assert.match((await call('setLive', { constructor: 1 })).error, /Unknown/);

  assert.equal((await call('runLua', { code: 'return Sound()', as: null })).result.values.length, 1);
  assert.deepEqual(messages.filter(({ type }) => type === 'console').slice(-2).map(({ entry }) => entry.source), ['input', 'result']);
  assert.match((await call('runLua', { code: 'x', as: 'Nobody' })).error, /not loaded/);
  assert.match((await call('runSlash', { text: 'reload' })).error, /starts with/);
  assert.match((await call('fireEvent', { name: 'x) os.exit(' })).error, /not an event/);
  assert.equal((await call('listFrames', { addon: 'MyAddon' })).result.frames[0].name, 'MyFrame');
  assert.equal((await call('listFrames', {})).result.total, 2, 'nothing without a size');
  assert.equal((await call('listFrames', { visible: false })).result.total, 3);
  assert.equal((await call('reload')).ok, true);

  const { pid } = session();
  await call('open', { paths: [addon] });
  assert.equal(session().pid, pid, 'opening what is open changes nothing');
  await call('setCharacter', { race: 'Dwarf' });
  assert.deepEqual(session().needsRestart, ['race']);
  await until(() => session().phase === 'running' && session().pid !== pid);
  await until(() => session().live.mounted && session().combat === true); // kept over the restart
  assert.deepEqual(session().needsRestart, []);

  await call('openFile', { file: '/x.lua', line: 3, editor: 'default' });
  assert.deepEqual(opened, [['default', '/x.lua', 3]]);
  await call('closeGame');
  assert.equal(session().phase, 'closed');
  assert.match((await call('screenshot', { output: '/tmp/x.png' })).error, /not open/);
  assert.equal((await call('quit')).ok, true);
  assert.equal(last('state').session, null);
  assert.ok(await until(() => last('bye')));
});

test('protocol: choices are remembered for the addon', posix, async (t) => {
  const addon = copyFixture(t, 'MechaFixture');
  const dir = folder(t);
  const first = connect(t, dir);
  await first.call('open', { paths: [addon] });
  await first.call('setScenario', { name: 'combat' });
  assert.match((await first.call('open', { paths: ['/no/such'] })).error, /Not a folder/);
  assert.equal(first.session().phase, 'running', 'a wrong choice closes nothing');
  await first.call('quit');

  const second = connect(t, dir);
  await second.call('open', { paths: [addon] });
  assert.equal(second.session().scenario, 'combat');
  assert.equal(second.session().workspace, null);
});

/** A session without a game, for what the backend decides on its own. */
class NoGame {
  constructor(options, own) {
    Object.assign(this, { options, own, addons: own, phase: 'closed', autoReload: true, sound: { muted: false, volume: 1 }, problems: { list: () => [], dropped: 0 } });
  }
  async start() { this.phase = 'running'; }
  async restart() { this.phase = 'running'; }
  async stop() { this.phase = 'closed'; }
  async setScenario(name) { this.options.scenario = name ?? undefined; }
  async setCharacter({ class: className, spec }) { Object.assign(this.options, { class: className, spec }); }
  state() {
    const { scenario, class: className, spec, settings } = this.options;
    return { phase: this.phase, toc: path.basename(this.own[0].toc), chosen: { scenario, class: className, spec }, settings, scenarios: [] };
  }
}
const withoutGame = (missing = {}) => ({ createSession: (options, own) => new NoGame(options, own), missing: (name) => missing[name] ?? [] });

test('protocol: the same addons in the game of another client', async (t) => {
  const dir = folder(t);
  const addon = path.join(folder(t, { 'Two/Two_Mainline.toc': '', 'Two/Two_Camelot.toc': '' }), 'Two');
  t.after(() => useClient('retail'));
  const first = connect(t, dir, withoutGame());
  assert.match((await first.call('setClient', { client: 'forever' })).error, /No addon is open/);
  await first.call('open', { paths: [addon] });
  assert.deepEqual([first.session().client, first.session().toc], ['retail', 'Two_Mainline.toc']);
  await first.call('setScenario', { name: 'combat' });
  await first.call('setCharacter', { class: 'Monk', spec: 'Windwalker' });
  assert.match((await first.call('setClient', { client: 'classic' })).error, /does not simulate/);

  assert.equal((await first.call('setClient', { client: 'forever' })).error, undefined);
  assert.deepEqual([first.session().client, first.session().toc], ['forever', 'Two_Camelot.toc']);
  assert.deepEqual(first.session().chosen, { scenario: 'combat', class: 'Monk' }, 'a specialization of Retail is none of Forever');
  await first.call('setCharacter', { class: 'Monk', spec: 'Monk' });
  await first.call('quit');
  useClient('retail');

  const second = connect(t, dir, withoutGame());
  await second.call('open', { paths: [addon] });
  assert.deepEqual([second.session().client, second.session().chosen.spec], ['forever', 'Monk'], 'it is remembered');
  await second.call('setClient', { client: 'retail' });
  assert.deepEqual([second.session().client, second.session().chosen.spec], ['retail', 'Windwalker']);

  // `mecha --client forever` in the folder of the open addon.
  preferClient([addon], 'forever', new Workspaces(path.join(dir, 'workspaces')), new Recents(path.join(dir, 'recents.json')));
  await second.call('open', { paths: [addon] });
  assert.deepEqual([second.session().client, second.session().chosen], ['forever', { scenario: 'combat', class: 'Monk', spec: 'Monk' }]);

  const { id } = (await second.call('saveWorkspace', { name: 'Both', paths: [addon], ownSettings: true })).result;
  assert.equal(second.session().settings, path.join(dir, 'workspaces', id, 'settings-forever'));
  await second.call('setClient', { client: 'retail' });
  assert.equal(second.session().settings, path.join(dir, 'workspaces', id, 'settings'));
  assert.equal(second.session().workspace, id);
});

test('protocol: a client that is not set up closes nothing', async (t) => {
  t.after(() => useClient('retail'));
  const addon = copyFixture(t, 'MechaFixture');
  const { call, session, last } = connect(t, folder(t), withoutGame({ forever: ['engine', 'spell data'] }));
  await call('open', { paths: [addon] });
  assert.match((await call('setClient', { client: 'forever' })).error, /WoW Forever is not set up: its engine and spell data are missing\. Run: mecha setup --client forever/);
  assert.deepEqual([session().client, session().phase], ['retail', 'running']);
  assert.deepEqual(last('state').clients.map(({ missing }) => missing.length), [0, 2]);
});

test('protocol: a workspace keeps its addons and the choices made in it', posix, async (t) => {
  const dir = folder(t);
  const [addon, other] = [copyFixture(t, 'MechaFixture'), path.join(folder(t, { 'Other/Other.toc': '## Interface: 120200' }), 'Other')];
  const { call, session, last } = connect(t, dir);
  const listed = () => last('state').workspaces.map(({ name, names }) => [name, names]);
  await call('open', { paths: [addon, other] });
  await call('setScenario', { name: 'combat' });
  const { pid } = session();
  const { id } = (await call('saveWorkspace', { name: ' Raid  night ', paths: [other, addon] })).result;
  assert.equal(id, 'raid-night');
  assert.equal(session().pid, pid, 'what runs already is not started again');
  assert.equal(session().workspace, id);
  assert.deepEqual(listed(), [['Raid night', ['Other', 'MechaFixture']]]);
  await call('setCharacter', { race: 'Dwarf' });

  await call('open', { paths: [addon] });
  assert.deepEqual([session().workspace, session().scenario, session().addons.length], [null, null, 1]);
  assert.deepEqual((await call('openWorkspace', { id })).result, { missing: [] });
  assert.deepEqual([session().workspace, session().scenario, session().character.race, session().addons.length], [id, 'combat', 'Dwarf', 2]);

  // An addon that is gone does not stop the others.
  rmSync(other, { recursive: true });
  await call('close');
  assert.deepEqual((await call('open', { paths: [path.join(dir, 'workspaces', id)] })).result, { missing: ['Other'] });
  assert.equal(session().addons.length, 1);

  assert.match((await call('renameWorkspace', { id, name: '  ' })).error, /Give the workspace a name/);
  await call('renameWorkspace', { id, name: 'Dungeons' });
  assert.deepEqual(listed(), [['Dungeons', ['Other', 'MechaFixture']]]);
  await call('deleteWorkspace', { id });
  assert.deepEqual(listed(), []);
  assert.deepEqual([session().phase, session().workspace], ['running', null]);
  assert.match((await call('openWorkspace', { id })).error, /does not exist any more/);
});

test('protocol: addons from a link or an archive', posix, async (t) => {
  const dir = folder(t);
  const { call, session, messages } = connect(t, dir);
  const file = path.join(dir, 'Mine-1.0.zip');
  writeFileSync(file, zip({ 'Mine/Mine.toc': '', 'Mine_Options/Mine_Options.toc': '## Dependencies: Mine' }));
  assert.match((await call('download', { link: 'https://www.curseforge.com/wow/addons/x' })).error, /download the \.zip file/);
  const { id, version, was, missing, edited } = (await call('download', { link: file })).result;
  assert.deepEqual({ id, version, was, missing, edited }, { id: 'zip-Mine-1.0', version: 'Mine-1.0', was: null, missing: [], edited: [] });
  assert.deepEqual(messages.filter(({ type }) => type === 'download'), [{ type: 'download', link: file, text: 'Unpacking', share: null }]);
  assert.equal(session(), null, 'nothing is opened');
  const listed = async () => (await call('findAddons')).result.addons.filter(({ download }) => download);
  const [{ name, parts, paths, download }] = await listed();
  assert.deepEqual([name, parts, download.id, download.version, download.from, download.isFixed], ['Mine', ['Mine_Options'], id, version, 'a file', true]);

  assert.equal((await call('open', { paths: [file] })).ok, true); // as when it is dropped on the window
  assert.deepEqual(session().addons.map((addon) => addon.dir), paths);
  assert.match((await call('removeDownload', { id })).error, /Mine is loaded now/);
  await call('close');
  assert.equal((await call('removeDownload', { id })).ok, true);
  assert.deepEqual(await listed(), []);
  assert.match((await call('removeDownload', { id })).error, /gone already/);
});

test('protocol: a workspace can have settings of its own', posix, async (t) => {
  const dir = folder(t);
  const addon = copyFixture(t, 'MechaFixture');
  const { call, session, last } = connect(t, dir);
  const saved = () => session().savedVariables;
  await call('open', { paths: [addon] });
  const shared = saved().dir;
  mkdirSync(path.join(shared, 'SavedVariables'), { recursive: true });
  writeFileSync(path.join(shared, 'SavedVariables/MechaFixture.lua'), 'MechaFixtureDB = 1');
  const { id } = (await call('saveWorkspace', { name: 'Bug report', paths: [addon], ownSettings: true })).result;
  assert.equal(saved().dir, path.join(dir, 'workspaces', id, 'settings'));
  assert.equal(readFileSync(saved().files[0].file, 'utf8'), 'MechaFixtureDB = 1', 'it starts with the settings that the addon has');
  assert.equal(last('state').workspaces[0].ownSettings, true);
  await call('open', { paths: [addon] });
  assert.equal(saved().dir, shared);
  await call('openWorkspace', { id });
  await call('deleteWorkspace', { id });
  assert.equal(session(), null, 'its settings are gone, so it is closed');
  assert.equal(existsSync(path.join(dir, 'workspaces', id)), false);
});

test('protocol: the background is remembered, and only pictures that exist are taken', posix, async (t) => {
  const dir = folder(t);
  const first = connect(t, dir);
  const choice = () => first.last('state').background;
  assert.deepEqual(choice(), { kind: 'default', file: null });
  assert.match((await first.call('setBackground', { kind: 'image' })).error, /Choose a picture/);
  assert.match((await first.call('setBackground', { kind: 'image', file: '/nowhere/a.png' })).error, /does not exist/);
  assert.match((await first.call('setBackground', { kind: 'image', file: import.meta.filename })).error, /PNG or JPEG/);
  const picture = path.join(dir, 'mine.png');
  writeFileSync(picture, '');
  await first.call('open', { paths: [copyFixture(t, 'MechaFixture')] });
  assert.equal((await first.call('setBackground', { kind: 'image', file: picture })).ok, true);
  assert.deepEqual(choice(), { kind: 'image', file: picture });
  await first.call('setBackground', { kind: 'black' });
  await first.call('quit');
  assert.deepEqual(connect(t, dir).last('state').background, { kind: 'black', file: picture });
});

test('protocol: each window can bring the other to the front', posix, async (t) => {
  let shown;
  const seen = new Promise((resolve) => (shown = resolve));
  const { call } = connect(t, folder(t), { showOptions: shown });
  assert.equal((await call('showGame')).ok, false, 'no game yet');
  await call('open', { paths: [copyFixture(t, 'MechaFixture')] });
  assert.equal((await call('showGame')).ok, true);
  assert.equal(await seen, 'MechaFixture');
});

test('protocol: a choice in the menu of the game window is a change like any other', posix, async (t) => {
  let shown;
  const seen = new Promise((resolve) => (shown = resolve));
  const { call, until, session } = connect(t, folder(t), { showOptions: shown });
  const menu = async () => JSON.parse((await call('runLua', { code: 'return Menu()' })).result.values[0]);
  const eventually = async (check) => {
    for (const end = Date.now() + 5000; Date.now() < end;) {
      const now = await menu();
      if (check(now)) return now;
    }
    throw new Error(`never: ${check}`);
  };
  const value = ({ groups }, id) => groups.flatMap(({ items }) => items).find((item) => item.id === id).value;
  const choose = (choice) => call('runLua', { code: `-- choose:${encodeURIComponent(JSON.stringify(choice))}:` });

  await call('open', { paths: [copyFixture(t, 'MechaFixture')] });
  const first = await eventually((now) => now);
  assert.equal(value(first, 'mounted'), false);
  assert.equal(first.open, false);
  await choose({ id: 'mounted', value: true });
  await until(() => session().live.mounted);
  await eventually((now) => value(now, 'mounted'));

  // The window has shown the new value already, so it is told again when it was not taken.
  await choose({ id: 'players', value: 'many' });
  assert.equal(value(await eventually(({ problem }) => /cannot be "many"/.test(problem)), 'players'), 5);
  await choose({ id: 'place', value: 'combat' });
  await until(() => session().scenario === 'combat');
  await eventually(({ problem }) => problem === null);

  await choose({ open: true });
  const { pid } = session();
  await choose({ id: 'race', value: 'Dwarf' });
  await until(() => session().phase === 'running' && session().pid !== pid);
  assert.equal(value(await eventually((now) => now), 'race'), 'Dwarf');
  await choose({ id: 'options', value: null });
  assert.equal(await seen, 'MechaFixture');
});

test('protocol: sound is changed at once and remembered', posix, async (t) => {
  const addon = copyFixture(t, 'MechaFixture');
  const dir = folder(t);
  const first = connect(t, dir);
  const heard = async ({ call }) => JSON.parse((await call('runLua', { code: 'return Sound()' })).result.values[0]);
  await first.call('open', { paths: [addon] });
  assert.deepEqual(first.last('state').sound, { muted: false, volume: 1, live: true });
  await first.call('setSound', { muted: true });
  await first.call('setSound', { volume: 0.25 });
  assert.deepEqual(await heard(first), { muted: true, volume: 0.25 });
  assert.match((await first.call('setSound', { volume: 3 })).error, /0 to 1/);
  await first.call('quit');

  process.env.FAKE_ENGINE_IS_OLD = '1';
  t.after(() => delete process.env.FAKE_ENGINE_IS_OLD);
  const second = connect(t, dir);
  await second.call('open', { paths: [addon] });
  assert.equal((await heard(second)).muted, true, 'silent from the start');
  assert.deepEqual(second.last('state').sound, { muted: true, volume: 0.25, live: false });
  assert.equal((await second.call('setSound', { muted: false })).ok, true);
  assert.equal((await heard(second)).muted, true);
  await second.call('restart');
  assert.equal((await heard(second)).muted, false, 'counts from the next start');
});

test('protocol: a crash is reported, and saving reopens the game', posix, async (t) => {
  const addon = copyFixture(t, 'MechaFixture');
  const { call, until, session, last } = connect(t);
  await call('open', { paths: [addon] });
  await call('runLua', { code: '-- crash the engine' });
  await until(() => session().phase === 'crashed');
  assert.match(session().message, /crashed/);

  const main = path.join(addon, 'MechaFixture.lua');
  const source = readFileSync(main, 'utf8');
  writeFileSync(main, 'local = 1');
  await until(() => last('problems').problems.some(({ kind, path: file, line }) => kind === 'syntax' && file === 'MechaFixture/MechaFixture.lua' && line === 1));
  assert.equal(session().held, true);
  writeFileSync(main, `${source}\n`);
  await until(() => session().phase === 'running' && !session().held);
});

test('protocol: when the window goes away, the game ends', posix, async (t) => {
  const { call, input, gone, backend, session } = connect(t);
  await call('open', { paths: [copyFixture(t, 'MechaFixture')] });
  const { pid } = session();
  input.end();
  assert.equal(await gone, false);
  await backend.quit();
  assert.throws(() => process.kill(pid, 0));
  assert.equal(existsSync(path.join(process.env.MECHA_CACHE_DIR, 'sessions', `${pid}.json`)), false);
});
