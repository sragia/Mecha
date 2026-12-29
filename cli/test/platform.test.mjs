import assert from 'node:assert/strict';
import { test } from 'node:test';
import { chosenClient, withoutClient } from '../src/clients.mjs';
import { cacheRoot, dataRoot, engineBinary, enginePath, stageParent, wowInstallCandidates } from '../src/platform.mjs';

test('cache folder on each platform', () => {
  assert.equal(cacheRoot('win32', { LOCALAPPDATA: 'D:\\Data\\Local' }, 'C:\\Users\\me'), 'D:\\Data\\Local\\mecha');
  assert.equal(cacheRoot('win32', {}, 'C:\\Users\\me'), 'C:\\Users\\me\\AppData\\Local\\mecha');
  assert.equal(cacheRoot('darwin', { XDG_CACHE_HOME: '/x' }, '/Users/me'), '/Users/me/Library/Caches/mecha');
  assert.equal(cacheRoot('linux', {}, '/home/me'), '/home/me/.cache/mecha');
  assert.equal(cacheRoot('linux', { XDG_CACHE_HOME: '/x' }, '/home/me'), '/x/mecha');
  assert.equal(cacheRoot('win32', { MECHA_CACHE_DIR: 'E:\\cache' }, 'C:\\Users\\me'), 'E:\\cache');
  for (const platform of ['darwin', 'linux']) assert.equal(cacheRoot(platform, { MECHA_CACHE_DIR: '/c' }, '/h'), '/c');
});

test('what people made is not kept among caches', () => {
  assert.equal(dataRoot('darwin', {}, '/Users/me'), '/Users/me/Library/Application Support/mecha');
  assert.equal(dataRoot('linux', {}, '/home/me'), '/home/me/.local/share/mecha');
  assert.equal(dataRoot('linux', { XDG_DATA_HOME: '/x' }, '/home/me'), '/x/mecha');
  assert.equal(dataRoot('win32', {}, 'C:\\Users\\me'), 'C:\\Users\\me\\AppData\\Local\\mecha', 'nothing cleans that one up');
  assert.equal(dataRoot('darwin', { MECHA_CACHE_DIR: '/c' }, '/h'), '/c', 'one folder for everything');
  assert.equal(dataRoot('darwin', { MECHA_CACHE_DIR: '/c', MECHA_DATA_DIR: '/d' }, '/h'), '/d');
});

test('engine name and temporary folder', () => {
  assert.equal(engineBinary('win32'), 'wow-sim.exe');
  assert.equal(engineBinary('darwin'), 'wow-sim');
  assert.equal(engineBinary('linux'), 'wow-sim');
  assert.equal(stageParent('win32', 'C:\\Temp'), 'C:\\Temp');
  assert.equal(stageParent('linux', '/var/tmp'), '/tmp');
});

test('the engine asked for, the packed one, or the one built here', () => {
  const built = () => false;
  const packed = (file) => file === 'C:\\mecha\\bin\\wow-sim.exe';
  assert.equal(enginePath('linux', {}, '/mecha', built), '/mecha/engine/target/release/wow-sim');
  assert.equal(enginePath('win32', {}, 'C:\\mecha', packed), 'C:\\mecha\\bin\\wow-sim.exe');
  assert.equal(enginePath('win32', { MECHA_ENGINE: 'D:\\e.exe' }, 'C:\\mecha', packed), 'D:\\e.exe');
});

test('places to look for the game', () => {
  const windows = wowInstallCandidates('win32', { WOW_INSTALL_PATH: 'X:\\WoW', 'ProgramFiles(x86)': 'C:\\Program Files (x86)' }, 'C:\\Users\\me');
  assert.equal(windows[0], 'X:\\WoW');
  assert.equal(windows[1], 'C:\\Program Files (x86)\\World of Warcraft');
  assert.ok(windows.includes('D:\\World of Warcraft'));
  assert.ok(windows.includes('D:\\Games\\World of Warcraft'));
  assert.equal(new Set(windows).size, windows.length);
  assert.equal(wowInstallCandidates('darwin', {}, '/Users/me')[0], '/Applications/World of Warcraft');
  assert.ok(wowInstallCandidates('linux', {}, '/home/me').every((dir) => dir.startsWith('/home/me/')));
});

test('each client has its own engine', () => {
  const [none, all] = [() => false, () => true];
  assert.equal(enginePath('win32', {}, 'C:\\mecha', none, 'forever'), 'C:\\mecha\\engine\\target\\forever\\release\\wow-sim.exe');
  assert.equal(enginePath('linux', {}, '/mecha', all, 'forever'), '/mecha/bin/wow-sim-forever');
  assert.equal(enginePath('linux', { MECHA_ENGINE: '/e' }, '/mecha', all, 'forever'), '/e');
});

test('the choice of a client can be taken out of the arguments', () => {
  assert.deepEqual(withoutClient(['--client', 'forever', 'A', 'B']), ['A', 'B']);
  assert.deepEqual(withoutClient(['A', '--client=forever']), ['A']);
  assert.deepEqual(withoutClient(['A', '--', '--client', 'x']), ['A', '--', '--client', 'x']);
});

test('the command line chooses the client, then MECHA_CLIENT', () => {
  assert.equal(chosenClient(['check', 'A'], {}), 'retail');
  assert.equal(chosenClient(['check', 'A'], { MECHA_CLIENT: 'forever' }), 'forever');
  assert.equal(chosenClient(['check', '--client', 'retail', 'A'], { MECHA_CLIENT: 'forever' }), 'retail');
  assert.equal(chosenClient(['check', '--client=forever'], {}), 'forever');
  assert.equal(chosenClient(['check', 'A', '--', '--client', 'x'], {}), 'retail');
});
