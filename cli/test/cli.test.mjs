import assert from 'node:assert/strict';
import path from 'node:path';
import { test } from 'node:test';
import { fixture, folder, mecha } from './helpers.mjs';

const cases = [
  ['no command', [], 2, 'stdout', /Usage: mecha/],
  ['help', ['--help'], 0, 'stdout', /Exit codes/],
  ['unknown command', ['fly'], 2, 'stderr', /Unknown command "fly"/],
  ['unknown option', ['test', '--nope'], 2, 'stderr', /--nope/],
  ['no addon', ['test'], 2, 'stderr', /Give the path of an addon folder/],
  ['bad number', ['test', '.', '--jobs', 'x'], 2, 'stderr', /--jobs must be a positive number/],
  ['not a folder', ['check', 'missing-folder'], 2, 'stderr', /Not a folder/],
  ['no code', ['lua'], 2, 'stderr', /mecha lua/],
];
for (const [name, args, code, stream, pattern] of cases) {
  test(`${name}: exit ${code}`, async (t) => {
    const run = await mecha(args, { cwd: folder(t) });
    assert.equal(run.code, code, run.stderr);
    assert.match(run[stream], pattern);
  });
}

test('no tests: exit 4', async (t) => {
  const dir = folder(t, { 'A/A.toc': '' });
  const run = await mecha(['test', path.join(dir, 'A')], { cwd: dir });
  assert.equal(run.code, 4);
  assert.match(run.stderr, /No tests found/);
});

test('missing engine: exit 3 and what to do', async (t) => {
  const run = await mecha(['test', fixture('MechaFixture')], { cwd: folder(t), env: { MECHA_ENGINE: path.join(folder(t), 'none') } });
  assert.equal(run.code, 3);
  assert.match(run.stderr, /Engine not found: .*\n.*mecha setup/);
});
