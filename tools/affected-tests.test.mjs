import assert from 'node:assert/strict';
import { test } from 'node:test';
import { commandsFor } from './affected-tests.mjs';

const modules = { rust: ['cooldown_widget', 'cooldown_probes', 'keyboard', 'mail_verbs'], tools: ['upstream'] };

test('a change of the engine runs the tests with its name, and the rules of the client about it', () => {
  const commands = commandsFor(['engine/src/lua_api/frame/methods/widgets/cooldown.rs'], modules);
  assert.equal(commands.length, 3);
  assert.match(commands[0], /--test integration .* cooldown_probes:: cooldown_widget::$/);
  assert.doesNotMatch(commands[0], /mail_verbs|keyboard/);
  assert.match(commands[1], /-p wow-ui-sim-core --lib .* cooldown$/);
  assert.equal(commands[2], 'node tests/run-conformance.mjs --failures 13- 15-');
});

test('a changed test runs alone', () => {
  assert.deepEqual(commandsFor(['cli/test/png.test.mjs'], modules), ['node --test cli/test/png.test.mjs']);
  assert.deepEqual(commandsFor(['engine/tests/keyboard.rs'], modules).length, 1);
});

test('a change of the command line does not build the engine', () => {
  assert.deepEqual(commandsFor(['cli/src/paths.mjs', 'tools/upstream.mjs'], modules), ['npm run test:cli', 'node --test tools/upstream.test.mjs']);
});

test('texts and generated data need no test', () => {
  assert.deepEqual(commandsFor(['README.md', 'docs/FIDELITY.md'], modules), []);
});
