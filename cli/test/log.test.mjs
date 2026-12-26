import assert from 'node:assert/strict';
import path from 'node:path';
import { test } from 'node:test';
import { LogParser, describeBlocked, describeError, describeUnmodelled, mergeErrors } from '../src/log.mjs';

const stage = {
  addons: [{ name: 'Foo' }],
  locate: (reference) => (/Foo[\\/]a\.lua$/i.test(reference) ? { addon: 'Foo', path: 'a.lua', file: path.resolve('Foo/a.lua') } : null),
};

function parse(...chunks) {
  const items = [];
  const parser = new LogParser((item) => items.push(item));
  chunks.forEach((chunk) => parser.write(chunk));
  parser.end();
  return items;
}

test('separates events, errors and other lines, also across chunks and with CRLF', () => {
  const items = parse('hello\r\n@@MECHA {"t":"pr', 'int","text":"x"}\r\nLua error: Interface/AddOns/Foo/a.lua:3: bad\r\nstack traceback:\r\n\t[C]: in ?\r\n\r\n[  1.00s] later\r\n');
  assert.deepEqual(items.map(({ t }) => t), ['log', 'print', 'lua-error', 'log']);
  assert.ok(!items[2].text.includes('\r'));
});

test('names the author\'s file and the owner of an error', () => {
  const error = describeError('Lua error: Interface/AddOns/Foo/a.lua:3: attempt to index a nil value', stage);
  assert.deepEqual([error.origin, error.addon, error.line, error.message], ['addon', 'Foo', 3, 'attempt to index a nil value']);
  assert.equal(error.file, path.resolve('Foo/a.lua'));
  const blizzard = describeError('Lua error: Interface/AddOns/Blizzard_X/b.lua:9: oops', stage);
  assert.deepEqual([blizzard.origin, blizzard.addon], ['blizzard', 'Blizzard_X']);
  const deep = describeError('Lua error: Interface/AddOns/Blizzard_X/b.lua:9: oops\nstack traceback:\n\tInterface/AddOns/Foo/a.lua:1: in f', stage);
  assert.deepEqual([deep.origin, deep.addon], ['addon', 'Foo']);
});

test('knows the code of the command line, but not what only runs because of it', () => {
  const own = describeError('Lua error: Lua Error: lua:4: oops\n[=lua]:4: in function <lua:4>\n[C]: in function \'EnterCombat\'\n[=lua]:6: in main chunk', stage);
  assert.deepEqual([own.origin, own.path, own.line, own.message], ['code', 'lua', 4, 'oops']);
  const called = describeError('Lua error: Interface/AddOns/Blizzard_X/b.lua:9: oops\nstack traceback:\n\t[=lua]:2: in function <lua:2>\n\t[=lua]:6: in main chunk', stage);
  assert.deepEqual([called.origin, called.line], ['code', 9]);
  const other = describeError('Lua error: Interface/AddOns/Blizzard_X/b.lua:9: oops\nstack traceback:\n\t[C]: in function \'AdvanceTime\'\n\t[=lua]:6: in main chunk', stage);
  assert.equal(other.origin, 'blizzard');
});

test('shows the calls of scripts in a stack and leaves out what says nothing', () => {
  const error = describeError([
    'Lua error: Interface/AddOns/Foo/a.lua:3: bad', 'stack traceback:', "\t[C]: in function 'error'",
    "\t[Interface/AddOns/Foo/a.lua]:3: in function 'add'", '\t[tail call]: ?', '\t[C]: ?', '...',
    '\t[Interface/AddOns/Blizzard_X/b.lua]:7: in function <Interface/AddOns/Blizzard_X/b.lua:5>',
  ].join('\n'), stage);
  assert.deepEqual(error.stack, [
    "Interface/AddOns/Foo/a.lua:3: in function 'add'", '...',
    'Interface/AddOns/Blizzard_X/b.lua:7: in function <Interface/AddOns/Blizzard_X/b.lua:5>',
  ]);
});

test('a stack may start with functions of the client', () => {
  const error = describeError([
    "Lua error: bad argument #2 to '?' (Usage: x)", 'Lua Taint: Foo', '[C]: ?', "[C]: in function '?'", "Interface/AddOns/Foo/a.lua:3: in function 'add'",
  ].join('\n'), stage);
  assert.deepEqual([error.message, error.addon, error.line], ["bad argument #2 to '?' (Usage: x)\nLua Taint: Foo", 'Foo', 3]);
});

test('a stack may start with a tail call or with code from a string', () => {
  for (const first of ['[tail call]: ?', '[string "*:OnLoad"]:1: in function <x>']) {
    const error = describeError(['Lua error: Interface/AddOns/Foo/a.lua:3: bad', first, "Interface/AddOns/Foo/a.lua:9: in function 'add'"].join('\n'), stage);
    assert.equal(error.message, 'bad');
    assert.ok(error.stack.some((line) => line.includes('a.lua:9')), JSON.stringify(error.stack));
  }
});

test('a call without a model is an item of its own, also right after an error', () => {
  const at = 'called from Interface/AddOns/Foo/a.lua';
  const items = parse(`Lua error: Interface/AddOns/Foo/a.lua:3: bad\n[unmodelled] C_X.Y ${at}:7\n[unmodelled] C_Q.Info: isHidden, level ${at}:8\n`);
  assert.deepEqual(items.map(({ t }) => t), ['lua-error', 'unmodelled', 'unmodelled']);
  const [whole, fields] = items.slice(1).map((item) => describeUnmodelled(item, stage));
  assert.deepEqual([whole.api, whole.message, whole.path, whole.line], ['C_X.Y', 'C_X.Y gave a default answer', 'Foo/a.lua', 7]);
  assert.deepEqual([fields.api, fields.message], ['C_Q.Info', 'C_Q.Info gave default values for isHidden, level']);
});

test('says that the time limit is the simulator\'s', () => {
  assert.match(describeError('Lua error: Interface/AddOns/Foo/a.lua:3: script ran too long', stage).message, /simulator's time limit/);
});

test('counts an error reported twice once', () => {
  const error = describeError('Lua error: Interface/AddOns/Foo/a.lua:3: bad', stage);
  assert.deepEqual(mergeErrors([error, { ...error }]).map(({ count }) => count), [1]);
  assert.deepEqual(mergeErrors([error, error, error, error]).map(({ count }) => count), [2]);
  const [summary] = parse('Lua error suppressed 8 additional times: Interface/AddOns/Foo/a.lua:3: bad\n');
  assert.deepEqual(mergeErrors([error, error, describeError(summary.text, stage)]).map(({ count }) => count), [5]);
});

test('a blocked action points at the first addon frame', () => {
  const blocked = describeBlocked({
    event: 'ADDON_ACTION_BLOCKED', addon: 'Foo', action: 'X:Show()',
    stack: "[Interface/AddOns/!Mecha/bridge.lua]:70: in f\n[=(tail call)]: ?\n[C]:: in function 'Show'\n[Interface/AddOns/Foo/a.lua]:239: in function <Interface/AddOns/Foo/a.lua:212>",
  }, stage);
  assert.deepEqual([blocked.kind, blocked.origin, blocked.path, blocked.line], ['blocked', 'addon', 'Foo/a.lua', 239]);
});
