import assert from 'node:assert/strict';
import { existsSync, readdirSync, readFileSync } from 'node:fs';
import { join } from 'node:path';
import test from 'node:test';
import {
  applyObserved, buildManifest, counts, defaultUiDir, generate, parseDocFile, parseMaps, removedSince, secureFunctions, userCacheDir, widgetTypes,
} from './gen-api-manifest.mjs';

const SAMPLE = `
local Sample = -- comment
{
	Name = "Sample", Type = "System", Namespace = "C_Sample", Environment = "SecureOnly",
	Functions = {
		{ Name = "Get", Type = "Function", SecretArguments = "AllowedWhenUntainted",
			ChecksForbiddenAspects = { { Argument = "self", Aspect = Enum.ForbiddenAspect.SetTexture } },
			Arguments = { { Name = "unit", Type = "UnitToken", Nilable = false, Default = OTHER, NeverSecret = true, Documentation = { "a \\"quoted\\" = { word" } }, },
			Returns = { { Name = "x", Type = "number", Nilable = true, SecretCaps = { "Toggle" } } } },
	},
	Events = { { Name = "SampleEvent", Type = "Event", LiteralName = "SAMPLE_EVENT", SynchronousEvent = true, Payload = { { Name = "a", Type = "bool", Nilable = false } } } },
	Tables = {
		{ Name = "Flags", Type = "Enumeration", NumValues = 2, MinValue = -1, MaxValue = 2, Fields = { { Name = "A", Type = "Flags", EnumValue = -1 }, { Name = "B", Type = "Flags", EnumValue = 2 } } },
		{ Name = "Consts_Retail", Type = "Constants", Values = { { Name = "OTHER", Type = "number", Value = 3 }, { Name = "SUM", Type = "number", Value = Constants.Consts.OTHER * 2 + Enum.Flags.B } } },
	},
};
APIDocumentation:AddDocumentationTable(Sample);`;

test('maps one documentation file onto the contract shape', () => {
  const { manifest, unresolved } = buildManifest(parseDocFile(SAMPLE), '12.2.0.1');
  assert.deepEqual(unresolved, []);
  assert.equal(manifest.interface, 120200);
  assert.deepEqual(JSON.parse(JSON.stringify(manifest.functions)), { 'C_Sample.Get': {
    args: [{ name: 'unit', type: 'UnitToken', nilable: false, default: 3, NeverSecret: true }],
    returns: [{ name: 'x', type: 'number', nilable: true, SecretCaps: ['Toggle'] }],
    Environment: 'SecureOnly', SecretArguments: 'AllowedWhenUntainted',
    ChecksForbiddenAspects: [{ Argument: 'self', Aspect: 'Enum.ForbiddenAspect.SetTexture' }],
  } });
  assert.deepEqual(manifest.events.SAMPLE_EVENT, { system: 'Sample', synchronous: true, payload: [{ name: 'a', type: 'bool', nilable: false }] });
  assert.deepEqual(manifest.enums, { Flags: { A: -1, B: 2 }, FlagsMeta: { NumValues: 2, MinValue: -1, MaxValue: 2 } });
  assert.deepEqual(manifest.constants, { Consts: { OTHER: 3, SUM: 8 } });
});

test('lists what an older client documented and this one does not', () => {
  const empty = { enums: {}, constants: {}, events: {}, functions: {} };
  const old = { ...empty, enums: { A: {}, B: {} }, constants: { C: { X: 1, Y: 2 }, D: {} }, functions: { 'C_X.Old': {} } };
  assert.deepEqual(removedSince([old], { ...empty, enums: { A: {} }, constants: { C: { X: 1 } } }),
    { enums: ['B'], constants: ['C.Y', 'D'], events: [], functions: ['C_X.Old'] });
});

test('observed values fill gaps and replace documented zeros only', () => {
  const constants = parseMaps("Constants:\n  C:\n    Zero: 5\n    Same: 1\n    Newer: 2\n    Mask: -1\nOTHER: 'x'\n").Constants;
  const manifest = { enums: { A: { X: 1 } }, constants: { C: { Zero: 0, Same: 1, Newer: 3, Mask: 4294967295 } } };
  const enums = parseMaps('A:\n  values:\n    X: 9\nB:\n  values:\n    Y: 2\n');
  assert.deepEqual(applyObserved(manifest, { enums, constants }), ['Enum.B', 'Constants.C.Zero', 'Constants.C.Mask']);
  assert.deepEqual(manifest, { enums: { A: { X: 1 }, B: { Y: 2 } }, constants: { C: { Zero: 5, Same: 1, Newer: 3, Mask: -1 } }, undocumentedFunctions: [] });
});

test('lists what a widget type adds to those it inherits from', () => {
  const types = parseMaps(`Actor:
  objectType: ModelSceneActor
  inherits:
    RegionBase:
  methods:
    Attach:
      inputs:
      - name: rider
        type: number
    Hide:
  scripts:
    OnLoad:
RegionBase:
  virtual: true
  methods:
    Show:
`);
  assert.deepEqual(widgetTypes(types), {
    Actor: { objectType: 'ModelSceneActor', inherits: ['RegionBase'], methods: ['Attach', 'Hide'], scripts: ['OnLoad'] },
    RegionBase: { virtual: true, inherits: [], methods: ['Show'], scripts: [] },
  });
});

test('lists the functions that only secure code can reach', () => {
  const apis = parseMaps('C_Hidden.Get:\nDeleteThing:\n  secureonly: true\nHiddenGlobal:\nstrlen:\n');
  const capsule = { globalapis: { HiddenGlobal: null }, apinamespaces: { C_Hidden: null } };
  assert.deepEqual(secureFunctions(apis, capsule), ['C_Hidden.Get', 'DeleteThing', 'HiddenGlobal']);
  const manifest = { enums: {}, constants: {}, functions: { DeleteThing: {} } };
  applyObserved(manifest, { enums: {}, constants: {}, functions: Object.keys(apis), secureFunctions: secureFunctions(apis, capsule) });
  assert.deepEqual(manifest.undocumentedSecureFunctions, ['C_Hidden.Get', 'HiddenGlobal']);
});

test('leaves out the functions that were renamed after the observed build', () => {
  const manifest = { enums: {}, constants: {}, functions: { hassecretcaps: {} } };
  applyObserved(manifest, { enums: {}, constants: {}, functions: ['hassecretcaps', 'hassecrettag', 'strlen'] });
  assert.deepEqual(manifest.undocumentedFunctions, ['strlen']);
});

test('a documented event that the client refuses is not an event, and an undocumented one of the game files is', () => {
  const refused = 'COMBAT_LOG_EVENT_INTERNAL_UNFILTERED';
  const events = () => ({ [refused]: { payload: [] }, PLAYER_LOGIN: { payload: [] } });
  const manifest = { enums: {}, constants: {}, functions: {}, events: events() };
  applyObserved(manifest, { enums: {}, constants: {}, events: { PLAYER_LOGIN: {} } });
  assert.deepEqual(Object.keys(manifest.events), ['PLAYER_LOGIN', 'FRAMES_LOADED']);
  assert.equal(manifest.events.FRAMES_LOADED.Undocumented, true);
  const unobserved = { enums: {}, constants: {}, functions: {}, events: events() };
  applyObserved(unobserved, { enums: {}, constants: {} });
  assert.ok(refused in unobserved.events);
});

test('rejects anything that is not data', () => {
  assert.throws(() => parseDocFile('local a = { b = f() }', 'x.lua'), /x\.lua:1/);
  assert.throws(() => parseDocFile('os.exit()'), /expected/);
});

const docsOf = (ui) => join(ui, 'Interface/AddOns/Blizzard_APIDocumentationGenerated');

function hasClientFiles() {
  try {
    return existsSync(docsOf(defaultUiDir()));
  } catch {
    return false;
  }
}

test('accounts for every documented entry of the real client', { skip: !hasClientFiles() && 'needs Blizzard\'s files, which `mecha setup` fetches' }, () => {
  const ui = defaultUiDir();
  const docs = docsOf(ui);
  const source = readdirSync(docs).filter((f) => f.endsWith('.lua')).map((f) => readFileSync(join(docs, f), 'utf8')).join('\n');
  const declared = (type) => source.match(new RegExp(`^\\t\\t\\tType = "${type}"`, 'gm')).length;
  const { manifest, duplicates, unresolved } = generate(ui);
  const found = counts(manifest);
  assert.deepEqual(duplicates, []);
  assert.deepEqual(unresolved, []);
  assert.equal(found.functions + found.methods, declared('Function'));
  assert.equal(found.events, declared('Event'));
  assert.equal(found.enums, declared('Enumeration'));
  assert.equal(found.constants, declared('Constants'));
  assert.equal(found.structures, declared('Structure'));
  assert.equal(found.callbacks, declared('CallbackType'));
  assert.equal(manifest.functions['C_UnitAuras.AuraIsPrivate'].returns[0].SecretCapsPolicy, 'Unconditional');
});

test('uses the cache directory of the platform', () => {
  assert.equal(userCacheDir({ LOCALAPPDATA: 'C:/x/Local' }, 'win32', 'C:/x'), 'C:/x/Local');
  assert.equal(userCacheDir({}, 'darwin', '/Users/x'), join('/Users/x', 'Library', 'Caches'));
  assert.equal(userCacheDir({}, 'linux', '/home/x'), join('/home/x', '.cache'));
  assert.equal(userCacheDir({ XDG_CACHE_HOME: '/c' }, 'linux', '/home/x'), '/c');
});
