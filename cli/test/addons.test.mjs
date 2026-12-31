import { execFileSync } from 'node:child_process';
import assert from 'node:assert/strict';
import { writeFileSync } from 'node:fs';
import path from 'node:path';
import { test } from 'node:test';
import { checkXml, discoverAddons, inspectAddon, parseToc, resolveDependency, tocOutdated } from '../src/addons.mjs';
import { fixture, folder } from './helpers.mjs';

test('finds the addon in a folder, or all addons below it', (t) => {
  const root = folder(t, { 'B/B.toc': '', 'A/A_Mainline.toc': '', 'A/A.toc': '', 'docs/x.md': '', 'Repo/Real.toc': '' });
  assert.deepEqual(discoverAddons(root).map(({ name }) => name), ['A', 'B', 'Real']);
  assert.equal(discoverAddons(path.join(root, 'A'))[0].toc, path.join(root, 'A', 'A_Mainline.toc'));
  assert.throws(() => discoverAddons(path.join(root, 'docs')), /No addon in/);
  assert.throws(() => discoverAddons(path.join(root, 'none')), /Not a folder/);
  assert.equal(resolveDependency('B', discoverAddons(path.join(root, 'A')))[0].name, 'B');
  assert.throws(() => resolveDependency('Zed', discoverAddons(root)), /neither a folder nor a sibling/);
});

test('an addon has the name of its folder, also when that ends like a kind of client', (t) => {
  const root = folder(t, { 'Wigs/Wigs.toc': '', 'Wigs_Classic/Wigs_Classic.toc': '', 'Bars/Bars_Mainline.toc': '', 'Bars/Bars_Standard.toc': '' });
  assert.deepEqual(discoverAddons(root).map(({ name }) => name), ['Bars', 'Wigs', 'Wigs_Classic']);
  assert.equal(path.basename(discoverAddons(root)[0].toc), 'Bars_Standard.toc');
});

test('follows the variables and conditions of a .toc as the client does', (t) => {
  const root = folder(t, {
    'A/A.toc': [
      'Init_[Game].lua', 'bars\\[Family].lua', 'locale\\[TextLocale].lua',
      'locale\\[TextLocale]_boss.lua [AllowLoadTextLocale deDE, frFR]',
      'old.lua [ExcludeLoadGameType standard]', 'vanilla.lua [AllowLoadGameType vanilla]',
      'new.lua [AllowLoadGameType standard, camelot]',
    ].join('\n'),
    'A/Init_Standard.lua': '', 'A/bars/Mainline.lua': '', 'A/locale/enUS.lua': '',
  });
  const { problems } = inspectAddon(discoverAddons(root)[0]);
  assert.deepEqual(problems.map(({ message }) => message), ['file not found: new.lua']);
});

test('looks again at a file that changed, and remembers the others', (t) => {
  const root = folder(t, { 'A/A.toc': 'a.lua\nb.xml', 'A/a.lua': 'local x = = 1', 'A/b.xml': '<Ui><Script file="c.lua"/></Ui>', 'A/c.lua': 'Foo()' });
  const inspect = () => inspectAddon(discoverAddons(root)[0]);
  const before = inspect();
  assert.equal(before.problems.length, 1);
  assert.deepEqual(inspect(), before);
  writeFileSync(path.join(root, 'A/a.lua'), 'Bar()');
  const { problems, refs } = inspect();
  assert.deepEqual(problems, []);
  assert.deepEqual([...refs.keys()], ['Bar', 'Foo']);
});

test('reads a .toc with a BOM and CRLF line ends', () => {
  const toc = parseToc('\uFEFF## Interface: 120105, 120200\r\n## Dependencies: A, B\r\n# comment\r\n\r\nSub\\File.lua\r\n');
  assert.deepEqual(toc.interfaces, [120105, 120200]);
  assert.deepEqual(toc.dependencies, ['A', 'B']);
  assert.deepEqual(toc.files, [{ line: 5, path: 'Sub\\File.lua' }]);
  assert.equal(tocOutdated(toc), null);
  assert.match(tocOutdated(parseToc('## Interface: 110000')), /110000/);
  assert.match(tocOutdated(parseToc('')), /nothing/);
});

test('follows includes with backslashes and other letter case', (t) => {
  const root = folder(t, {
    'A/A.toc': 'libs\\Load.XML\r\nMain.lua\r\n',
    'A/Libs/load.xml': '<Ui>\r\n<!-- <Script file="commented.lua"/> -->\r\n<Script file="Inner\\one.lua"/>\r\n<Include file="gone.xml"/>\r\n</Ui>',
    'A/Libs/Inner/One.lua': 'x = 1',
    'A/main.lua': 'local a\r\nlocal b = = 2\r\n',
  });
  const { problems, files } = inspectAddon(discoverAddons(root)[0]);
  assert.equal(files.size, 4);
  assert.deepEqual(problems.map(({ line, message }) => [line, message.split(' near')[0]]), [[4, 'file not found: gone.xml'], [2, 'unexpected symbol']]);
});

test('checks that XML is well formed', () => {
  assert.equal(checkXml('<?xml version="1.0"?>\n<Ui a="1>2"><!-- < --><Script><![CDATA[ a < b ]]></Script></Ui>'), null);
  assert.deepEqual(checkXml('<Ui>\n<Frame>\n</Ui>'), { message: 'unexpected </Ui>, expected </Frame> (opened at line 2)', line: 3 });
  assert.equal(checkXml('<Ui>\n<Frame name="x>\n</Ui>').line, 2);
  assert.match(checkXml('<Ui>').message, /never closed/);
  assert.match(checkXml('<Ui></Ui><!-- ').message, /unterminated/);
});

test('the fixtures are clean apart from their deliberate faults', () => {
  assert.deepEqual(inspectAddon(discoverAddons(fixture('MechaFixture'))[0]).problems, []);
  assert.deepEqual(inspectAddon(discoverAddons(fixture('MechaFailing'))[0]).problems, []);
});

test('with --client forever a .toc is read as that client does', (t) => {
  const root = folder(t, {
    'A/A_Mainline.toc': '## Interface: 120200\nretail.lua', 'A/A_Camelot.toc': '## Interface: 16001\nInit_[Game].lua\nold.lua [AllowLoadGameType standard]\nnew.lua [AllowLoadGameType camelot]',
    'A/Init_Camelot.lua': '',
  });
  const code = `const { discoverAddons, inspectAddon, tocOutdated } = await import(${JSON.stringify(new URL('../src/addons.mjs', import.meta.url).href)});
    const { problems, toc } = inspectAddon(discoverAddons(${JSON.stringify(root)})[0]);
    console.log(JSON.stringify([problems.map(({ message }) => message), tocOutdated(toc)]));`;
  const out = execFileSync(process.execPath, ['--input-type=module', '-e', code], { encoding: 'utf8', env: { ...process.env, MECHA_CLIENT: 'forever' } });
  assert.deepEqual(JSON.parse(out), [['file not found: new.lua'], null]);
});
