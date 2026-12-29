import assert from 'node:assert/strict';
import { test } from 'node:test';
import { loadedSetting, settings } from '../../panel/settings.js';
import { gameMenu, menuCommand } from '../src/gamemenu.mjs';

const state = {
  workspaces: [], recents: [], clients: [{ name: 'retail', label: 'Retail', missing: [] }, { name: 'forever', label: 'WoW Forever', missing: ['engine'] }],
  session: {
    client: 'retail',
    addons: [{ name: 'Mine', dir: '/a/Mine', role: 'addon' }, { name: 'Lib', dir: '/a/Lib', role: 'dependency' }], workspace: null,
    scenario: null, combat: null, scenarios: [{ name: 'dead' }, { name: 'brand-new' }, { name: 'solo-idle' }],
    classes: [{ name: 'Monk', specs: ['Brewmaster', 'Windwalker'] }, { name: 'Mage', specs: ['Fire'] }], races: ['Human', 'Orc'],
    character: { class: 'Monk', spec: 'Windwalker', race: 'Orc' }, display: { width: 1600, height: 900, uiScale: 0.75 }, screen: { width: 3024, height: 1964 },
    live: { players: 12, enemies: 2, rotDamage: 0, xp: 0.5, moving: true, mounted: false, flying: false, falling: false, swimming: false },
  },
  background: { kind: 'image', file: 'C:\\Pictures\\dawn.png' }, sound: { muted: true, volume: 1 },
};
const find = (id, from = state) => settings(from).flatMap(({ items }) => items).find((item) => item.id === id);

test('every setting has its current value among its options', () => {
  for (const { items } of settings(state)) {
    for (const { id, kind, value, options } of items) {
      if (kind === 'switch') assert.equal(typeof value, 'boolean', id);
      else assert.ok(options.some(([each]) => JSON.stringify(each) === JSON.stringify(value)), `${id}: ${JSON.stringify(value)}`);
    }
  }
  assert.equal(new Set(settings(state).flatMap(({ items }) => items.map(({ id }) => id))).size, settings(state).flatMap(({ items }) => items).length);
});

test('a setting names the command that changes it', () => {
  assert.deepEqual(find('client').act('forever'), ['setClient', { client: 'forever' }]);
  assert.deepEqual(find('client').options, [['retail', 'Retail'], ['forever', 'WoW Forever (not set up)']]);
  assert.deepEqual(find('place').act('raid'), ['setScenario', { name: 'raid' }]);
  assert.deepEqual(find('combat').act(true), ['setCombat', { on: true }]);
  assert.deepEqual(find('players').act(20), ['setLive', { players: 20 }]);
  assert.deepEqual(find('spec').act('Brewmaster'), ['setCharacter', { spec: 'Brewmaster' }]);
  assert.deepEqual(find('size').act([1280, 720]), ['setDisplay', { size: { width: 1280, height: 720 } }]);
  assert.deepEqual(find('size').act(null), ['setDisplay', { size: null }]);
  assert.deepEqual(find('background').act('choose'), ['chooseBackground', {}]);
  assert.deepEqual(find('sound').act(true), ['setSound', { muted: false }]);
});

test('unknown places come last, values of their own are offered too', () => {
  assert.deepEqual(find('place').options, [['solo-idle', 'Open world'], ['dead', 'Dead'], ['brand-new', 'brand-new']]);
  assert.ok(find('players').options.some(([value, label]) => value === 12 && label === 'Raid of 12'));
  assert.ok(find('xp').options.some(([value, label]) => value === 0.5 && label === '50 %'));
  assert.deepEqual(find('spec').options, [['Brewmaster', 'Brewmaster'], ['Windwalker', 'Windwalker']]);
  assert.ok(find('background').options.some(([value, label]) => value === 'image' && label === 'dawn.png'));
});

test('the menu of the game window can open a workspace, or what was open before', () => {
  const recents = [{ names: ['Mine'], paths: ['/a/Mine'] }, { names: ['Another Addon', 'Something Else', 'More'], paths: ['/a/1', '/a/2', '/a/3'] }];
  assert.equal(loadedSetting({ ...state, recents: recents.slice(0, 1) }), null, 'nothing else to open');
  const workspaces = [{ id: 'raid-night', name: 'Raid night', paths: ['/a/Mine'] }];
  const outside = loadedSetting({ ...state, recents, workspaces });
  assert.deepEqual(outside.options.map(([, label]) => label), ['Raid night', 'Mine', 'Another Addon and 2 more']);
  assert.deepEqual(outside.value, { paths: ['/a/Mine'] });
  assert.deepEqual(outside.act({ workspace: 'raid-night' }), ['openWorkspace', { id: 'raid-night' }]);
  const inside = { ...state, recents, workspaces, session: { ...state.session, workspace: 'raid-night' } };
  assert.deepEqual(loadedSetting(inside).options.map(([, label]) => label), ['Raid night', 'Mine', 'Another Addon and 2 more']);
  assert.deepEqual(menuCommand(inside, { id: 'loaded', value: { paths: ['/a/Mine'] } }), ['open', { paths: ['/a/Mine'] }]);
  assert.throws(() => menuCommand(inside, { id: 'loaded', value: { paths: ['/etc'] } }), /cannot be/);
  assert.equal(gameMenu(inside, [], null).groups[0].title, 'Addons');
});

test('the menu of the game window: the same settings, as data, with the problems of the addon', () => {
  const menu = gameMenu(state, [{ side: 'addon', severity: 'error' }, { side: 'addon', severity: 'note' }, { side: 'simulator', severity: 'error' }], null);
  assert.deepEqual(JSON.parse(JSON.stringify(menu)), menu, 'nothing in it is lost on the way');
  assert.deepEqual(menu.groups.map(({ title }) => title), settings(state).map(({ title }) => title));
  assert.deepEqual(menu.actions.at(-1), { id: 'options', label: 'Show 1 problem', problem: true });
  assert.equal(gameMenu(state, [], 'No.').problem, 'No.');
  assert.equal(gameMenu({ ...state, session: { ...state.session, scenarios: [] } }, [], null), null);
  assert.equal(gameMenu({ ...state, session: null }, [], null), null);
});

test('the menu of the game window: only what was offered is done', () => {
  assert.deepEqual(menuCommand(state, { id: 'size', value: [1280, 720] }), ['setDisplay', { size: { width: 1280, height: 720 } }]);
  assert.deepEqual(menuCommand(state, { id: 'combat', value: true }), ['setCombat', { on: true }]);
  assert.deepEqual(menuCommand(state, { id: 'reload', value: null }), ['reload', {}]);
  for (const wrong of [{ id: 'combat', value: 1 }, { id: 'race', value: 'Pandaren' }, { id: 'quit', value: true }]) assert.throws(() => menuCommand(state, wrong), /cannot be/);
});
