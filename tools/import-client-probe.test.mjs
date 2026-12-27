import assert from 'node:assert/strict';
import { test } from 'node:test';
import { anonymize, readSaved } from '../tests/conformance/import-client-probe.mjs';

test('reads what the game saves', () => {
  const saved = readSaved('\r\nMechaProbeDB = {\r\n["a b"] = {\r\n"one", -- [1]\r\n-2.5e-05, -- [2]\r\nfalse,\r\n},\r\n["x"] = "q\\"\\\\ \\195\\164ä\\\nz\\n",\r\n}\r\nOther = nil\r\n');
  assert.deepEqual(saved, { MechaProbeDB: { 'a b': { 1: 'one', 2: -2.5e-5, 3: false }, x: 'q"\\ ää\nz\n' }, Other: null });
  assert.throws(() => readSaved('A = {\n["b"] = print()'), /line 2: a value expected/);
  assert.throws(() => readSaved('A = 1 }'), /a variable expected/);
});

test('leaves out who played', () => {
  const run = {
    'unit.player.UnitName': 'ok: "Uma", nil', 'unit.player.UnitGUID': 'ok: "Player-1084-0A1B2C3D"',
    'unit.party1.UnitName': 'ok: "Bob", "Far Realm"', 'unit.party1.UnitGUID': 'ok: "Player-7-0FF"',
    'unit.target.UnitName': 'ok: "Boar", nil', 'unit.target.UnitGUID': 'ok: "Creature-0-1-2"',
    text: 'Uma-Realm hits Bobby, Bob and Boar',
  };
  const { runs } = anonymize({ client: 'c', runs: { none: run } }, ['Uma', 'Realm']);
  assert.equal(runs.none.text, '<character>-<character> hits Bobby, <name 1> and Boar');
  assert.equal(runs.none['unit.party1.UnitName'], 'ok: "<name 1>", "<realm 1>"');
  assert.equal(runs.none['unit.player.UnitGUID'], 'ok: "Player-0-00000000"');
  assert.match(runs.none['unit.target.UnitName'], /Boar/);
});
