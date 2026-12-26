import assert from 'node:assert/strict';
import path from 'node:path';
import test from 'node:test';
import { describeError } from '../src/log.mjs';
import { parseScriptName, scriptLines } from '../src/xmlscripts.mjs';

const XML = `<Ui>
  <Script>
    local a = 1
    print(a.b)
  </Script>
  <Frame name="A>B">
    <Scripts>
      <OnLoad inherit="prepend">

        self.loaded = true
        Missing()
      </OnLoad>
      <OnShow><![CDATA[
        if 1 < 2 then Missing() end
      ]]></OnShow><OnHide>self:Gone()</OnHide>
      <OnClick method="Click"/>
    </Scripts>
  </Frame>
  <Script file="other.lua"/>
  <Script>
    local c = nil
    print(c.d)
  </Script>
</Ui>`;

test('reads the names that the client gives to scripts in XML', () => {
  const { text, ...handler } = parseScriptName('[string "*Frames.xml:19_OnClick"]:2: oops');
  assert.deepEqual(handler, { file: 'Frames.xml', element: 19, handler: 'OnClick', line: 2 });
  assert.equal(text, '[string "*Frames.xml:19_OnClick"]:2: ');
  assert.equal(parseScriptName('[*Frames.xml:19_OnClick]:2: in function <x>').line, 2);
  const cut = parseScriptName('[string "Interface\\AddOns\\Foo\\Frames.xml:<Scripts..."]:3: oops');
  assert.deepEqual([cut.file, cut.handler, cut.line], ['Interface/AddOns/Foo/Frames.xml', null, 3]);
  assert.equal(parseScriptName('Interface/AddOns/Foo/Frames.xml:<Scripts>:3: in main chunk').line, 3);
  assert.equal(parseScriptName('Interface/AddOns/Foo/a.lua:3: oops'), null);
});

test('finds the line of a script', () => {
  assert.deepEqual(scriptLines(XML, { handler: 'OnLoad', element: 8, line: 2 }), [11]);
  assert.deepEqual(scriptLines(XML, { handler: 'OnShow', element: 13, line: 1 }), [14]);
  assert.deepEqual(scriptLines(XML, { handler: 'OnHide', element: 15, line: 1 }), [15]);
  assert.deepEqual(scriptLines(XML, { handler: 'OnLoad', element: 9, line: 1 }), []);
  assert.deepEqual(scriptLines(XML, { handler: null, line: 2 }, "attempt to index local 'c' (a nil value)"), [22]);
  assert.deepEqual(scriptLines(XML, { handler: null, line: 2 }), [4, 22]);
});

test('an error in an XML script belongs to the addon with this script', () => {
  const stage = {
    addons: [{ name: 'Foo' }],
    locate: () => null,
    locateScript: ({ file, handler }) => (file === 'Frames.xml' && handler === 'OnLoad' ? { addon: 'Foo', path: 'Frames.xml', file: path.resolve('Foo/Frames.xml'), line: 11 } : null),
  };
  const own = describeError('Lua error: Lua Error: [string "*Frames.xml:9_OnLoad"]:2: attempt to call a nil value\n[*Frames.xml:9_OnLoad]:2: in function <[string "*Frames.xml:9_OnLoad"]:1>', stage);
  assert.deepEqual([own.origin, own.addon, own.line, own.message, own.stack.length], ['addon', 'Foo', 11, 'attempt to call a nil value', 1]);
  const other = describeError('Lua error: [string "*GameTooltip.xml:96_OnSizeChanged"]:1: oops', stage);
  assert.deepEqual([other.origin, other.path, other.line], ['blizzard', 'GameTooltip.xml', 96]);
  const called = describeError('Lua error: Interface/AddOns/Blizzard_X/b.lua:9: oops\nstack traceback:\n\t[*Frames.xml:9_OnLoad]:2: in function <x>', stage);
  assert.deepEqual([called.origin, called.addon, called.line], ['addon', 'Foo', 9]);
});
