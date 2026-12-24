import assert from 'node:assert/strict';
import { test } from 'node:test';
import { checkLua } from '../src/luasyntax.mjs';

const valid = [
  'local a = 1',
  'for i = 1, 10 do if i > 3 then break end end',
  'for k, v in pairs(t) do t[k] = v end return t',
  'local s = [==[ ]] ]==] .. "a\\"b" .. \'\\065\'',
  'f{1, 2; x = 3}.y:z"str"[[long]]',
  'local function f(...) return select("#", ...) end',
  'repeat local x = f() until x',
  'a.b.c, d[1] = 1, 0x1F, 1e-5, .5',
  '--[[ block\ncomment ]] return',
  'return -x ^ -y .. #t and not z',
  '\uFEFFlocal a = 1',
  'local a = 1\r\nlocal b = 2\r\n',
];
const invalid = [
  ['local a =', 1, 'unexpected symbol'],
  ['if x then\nfoo()\n', 3, "'end' expected"],
  ['f(\n1', 2, "')' expected"],
  ['local s = "abc\nx = 1', 1, 'unfinished string'],
  ['x = [[abc', 1, 'unfinished long string'],
  ['break\r\nx = = 1', 1, 'no loop to break'],
  ['local a = 1\r\nlocal b = = 2', 2, 'unexpected symbol'],
  ['goto done', 1, "'=' expected"],
  ['a + 1', 1, "'=' expected"],
  ['function f() return ... end', 1, "cannot use '...' outside a vararg function"],
];

for (const source of valid) test(`accepts ${JSON.stringify(source)}`, () => assert.equal(checkLua(source).error, null));
for (const [source, line, message] of invalid) {
  test(`rejects ${JSON.stringify(source)}`, () => {
    const { error } = checkLua(source);
    assert.ok(error, 'no error');
    assert.equal(error.line, line);
    assert.ok(error.message.includes(message), error.message);
  });
}
