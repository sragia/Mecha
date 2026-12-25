import assert from 'node:assert/strict';
import { existsSync, mkdirSync, readFileSync, utimesSync, writeFileSync } from 'node:fs';
import path from 'node:path';
import { test } from 'node:test';
import { bringSettings, emptySession, sessionFolder } from '../src/savedvars.mjs';
import { folder } from './helpers.mjs';

const addon = (name, dir = `/addons/${name}`) => ({ name, dir });
let clock = Date.now() / 1000 - 10_000;

/** What the game leaves behind: the settings of these addons, saved now. */
function save(session, files) {
  clock += 10;
  for (const [name, text] of Object.entries(files)) {
    const file = path.join(session, name);
    mkdirSync(path.dirname(file), { recursive: true });
    writeFileSync(file, text);
    utimesSync(file, clock, clock);
  }
}
const read = (session, file) => (existsSync(path.join(session, file)) ? readFileSync(path.join(session, file), 'utf8') : null);

test('settings: an addon has the same ones whatever else is loaded with it', (t) => {
  const root = folder(t);
  const [a, b, c] = ['A', 'B', 'C'].map((name) => addon(name));
  const open = (...addons) => {
    const session = sessionFolder(root, addons);
    bringSettings(session, addons, root);
    return session;
  };
  const alone = open(a);
  save(alone, { 'SavedVariables/A.lua': 'a1', 'SavedVariables/Burning Blade/Haky/A.lua': 'mine', 'SavedVariables/Blizzard_Console.lua': 'log', 'cvars.json': '{"x":1}' });
  save(open(b, c), { 'SavedVariables/B.lua': 'b1', 'SavedVariables/C.lua': 'c1', 'cvars.json': '{"x":2}' });

  const both = open(a, b);
  assert.equal(open(b, a), both, 'the order does not matter');
  assert.deepEqual(['SavedVariables/A.lua', 'SavedVariables/Burning Blade/Haky/A.lua', 'SavedVariables/B.lua'].map((file) => read(both, file)), ['a1', 'mine', 'b1']);
  assert.equal(read(both, 'SavedVariables/C.lua'), null, 'nothing of an addon that is not there');
  assert.equal(read(open(a, c), 'cvars.json'), '{"x":2}', 'the first time, the rest comes along from the last session');

  save(both, { 'SavedVariables/A.lua': 'a2' });
  assert.equal(read(open(a), 'SavedVariables/A.lua'), 'a2', 'what was saved last counts');
  assert.equal(read(open(a), 'SavedVariables/Burning Blade/Haky/A.lua'), 'mine');
  save(open(a), { 'SavedVariables/A.lua': 'a3' });
  assert.equal(read(open(a), 'SavedVariables/A.lua'), 'a3');
});

test('settings: emptied ones do not come back, and a copy of an addon has its own', (t) => {
  const root = folder(t);
  const [a, b, copy] = [addon('A'), addon('B'), addon('A', '/elsewhere/A')];
  const open = (addons, options) => {
    const session = sessionFolder(root, addons);
    bringSettings(session, addons, root, options);
    return session;
  };
  save(open([a]), { 'SavedVariables/A.lua': 'a1' });
  open([a, b]);
  emptySession(open([a]));
  assert.equal(read(open([a]), 'SavedVariables/A.lua'), null);

  save(open([a]), { 'SavedVariables/A.lua': 'a2' });
  const other = open([copy]);
  assert.equal(read(other, 'SavedVariables/A.lua'), 'a2', 'a copy starts with the settings of the first one');
  save(open([a]), { 'SavedVariables/A.lua': 'a3' });
  assert.equal(read(open([copy]), 'SavedVariables/A.lua'), 'a2');
  save(other, { 'SavedVariables/A.lua': 'other' });
  assert.equal(read(open([a]), 'SavedVariables/A.lua'), 'a3');

  const workspace = path.join(folder(t), 'settings');
  bringSettings(workspace, [a], root, { follow: false });
  save(open([a]), { 'SavedVariables/A.lua': 'a4' });
  bringSettings(workspace, [a, b], root, { follow: false });
  assert.equal(read(workspace, 'SavedVariables/A.lua'), 'a3', 'a workspace with its own settings goes its own way');
});
