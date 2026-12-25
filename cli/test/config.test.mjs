import assert from 'node:assert/strict';
import path from 'node:path';
import { test } from 'node:test';
import { loadConfig, parseSize, resolveAddons, withConfig } from '../src/config.mjs';
import { folder } from './helpers.mjs';

test('uses the config of the nearest parent, with paths relative to it', (t) => {
  const root = folder(t, {
    'mecha.config.json': JSON.stringify({ addons: ['A'], dependencies: ['Lib'], scenario: 'raid-boss', size: '800x600' }),
    'A/A.toc': '', 'A/deep/x.lua': '', 'Lib/Lib.toc': '', 'Extra/Extra.toc': '',
  });
  const config = loadConfig(path.join(root, 'A', 'deep'));
  const options = withConfig({ scenario: 'combat', dep: ['Extra'] }, [], config);
  assert.equal(options.scenario, 'combat');
  assert.deepEqual(options.size, { width: 800, height: 600 });
  const { addons, dependencies } = resolveAddons(options);
  assert.deepEqual(addons.map(({ name }) => name), ['A']);
  assert.deepEqual(dependencies.map(({ name }) => name), ['Lib', 'Extra']);
  assert.deepEqual(withConfig({}, ['other'], config).paths, ['other']);
});

test('loads what a .toc requires when it lies next to the addon, and what that requires', (t) => {
  const root = folder(t, {
    'AddOns/Sack/Sack.toc': '## Dependencies: !GRABBER, Blizzard_Console, Absent', 'AddOns/!Grabber/!Grabber.toc': '## RequiredDeps: LibA',
    'AddOns/LibA/LibA.toc': '## Dependencies: !Grabber', 'AddOns/Unrelated/Unrelated.toc': '', 'else/Absent/Absent.toc': '',
  });
  const paths = [path.join(root, 'AddOns/Sack')];
  const loaded = (options, more) => resolveAddons({ paths, dependencies: [], ...options }, more).dependencies.map(({ name }) => name);
  assert.deepEqual(loaded(), ['!Grabber', 'LibA']);
  assert.deepEqual(loaded({ dependencies: ['LibA'] }), ['LibA', '!Grabber'], 'each once');
  const find = (name) => (name === 'Absent' ? { name, dir: path.join(root, 'else/Absent'), toc: path.join(root, 'else/Absent/Absent.toc') } : null);
  assert.deepEqual(loaded({}, { find }), ['!Grabber', 'Absent', 'LibA']);
});

test('names the mistake in a config file', (t) => {
  const load = (text) => () => loadConfig(folder(t, { 'mecha.config.json': text }));
  assert.throws(load('{"addon": []}'), /unknown key "addon"/);
  assert.throws(load('{"addons": "A"}'), /must be an array/);
  assert.throws(load('{'), /mecha\.config\.json/);
});

test('reads sizes', () => {
  assert.deepEqual(parseSize('1920x1080'), { width: 1920, height: 1080 });
  for (const bad of ['1920', '0x5', 'axb']) assert.throws(() => parseSize(bad), /must look like/);
});

test('refuses two addons with one name', (t) => {
  const root = folder(t, { 'x/A/A.toc': '', 'y/A/A.toc': '' });
  assert.throws(() => resolveAddons({ paths: [path.join(root, 'x'), path.join(root, 'y')], dependencies: [] }), /Two addons are named A/);
});
