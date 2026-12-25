import assert from 'node:assert/strict';
import { existsSync, readFileSync, writeFileSync } from 'node:fs';
import path from 'node:path';
import { PassThrough } from 'node:stream';
import { test } from 'node:test';
import { fileURLToPath } from 'node:url';
import { copyFixture, folder, fixture } from './helpers.mjs';

process.env.MECHA_CACHE_DIR = folder({ after: (work) => process.on('exit', work) });
delete process.env.WOW_SIM_NO_SOUND;
const { Backend, COMMAND_NAMES } = await import('../src/backend.mjs');
const { Recents } = await import('../src/recents.mjs');

const PROTOCOL_DOC = fileURLToPath(new URL('../../docs/CONTROL-PROTOCOL.md', import.meta.url));
const posix = { skip: process.platform === 'win32' && 'a script cannot stand in for an .exe' };

/** A backend and the other end of its streams. */
function connect(t, dir = folder(t), replaced = {}) {
  const opened = [];
  const backend = new Backend({
    program: () => fixture('fake-engine.mjs'), recents: new Recents(path.join(dir, 'recents.json')), settingsFile: path.join(dir, 'settings.json'),
    openFile: async (...args) => void opened.push(args), ...replaced,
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
  const sample = readFileSync(fixture('protocol.ndjson'), 'utf8').trim().split('\n').map((line) => JSON.parse(line));
  for (const type of ['hello', 'state']) {
    const real = shape(last(type));
    const sampled = shape(sample.find((message) => message.type === type));
    assert.deepEqual(sampled.filter((name) => !real.includes(name) && !name.includes('savedVariables.files[]')), []);
    assert.deepEqual(real.filter((name) => !sampled.includes(name)), []);
  }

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

test('protocol: choices and dependencies are remembered for the addon', posix, async (t) => {
  const addon = copyFixture(t, 'MechaFixture');
  const library = path.join(folder(t, { 'LibX/LibX.toc': '## Interface: 120200' }), 'LibX');
  const dir = folder(t);
  const first = connect(t, dir);
  await first.call('open', { paths: [addon] });
  await first.call('setScenario', { name: 'combat' });
  assert.match((await first.call('setDependencies', { paths: ['/no/such'] })).error, /neither a folder/);
  assert.equal(first.session().phase, 'running', 'a wrong choice closes nothing');
  assert.equal((await first.call('setDependencies', { paths: [library] })).ok, true);
  await first.call('quit');

  const second = connect(t, dir);
  await second.call('open', { paths: [addon] });
  assert.equal(second.session().scenario, 'combat');
  assert.deepEqual(second.session().addons.map(({ name, role }) => [name, role]), [['MechaFixture', 'addon'], ['LibX', 'dependency']]);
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
