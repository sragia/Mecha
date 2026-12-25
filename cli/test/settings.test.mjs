import assert from 'node:assert/strict';
import { test } from 'node:test';
import { settings } from '../../panel/settings.js';

const state = {
  session: {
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
