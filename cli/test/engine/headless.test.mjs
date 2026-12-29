import assert from 'node:assert/strict';
import { spawn, spawnSync } from 'node:child_process';
import { appendFileSync, readFileSync, writeFileSync } from 'node:fs';
import path from 'node:path';
import { describe, test } from 'node:test';
import { decodePng, pixelAt } from '../../src/png.mjs';
import { MECHA, copyFixture, fixture, folder, mecha } from '../helpers.mjs';
import { isolated, needsEngine } from './engine.mjs';

const GOOD = fixture('MechaFixture');
const BAD = fixture('MechaFailing');

// Two clients at a time here, plus the dev window of the other file.
describe('headless', { ...needsEngine, concurrency: 2 }, () => {
  test('test: all pass, files sharing a client', async () => {
    const run = await mecha(['test', GOOD, '--shared', '--json']);
    const report = JSON.parse(run.stdout);
    assert.equal(run.code, 0, run.stdout);
    assert.deepEqual(report.summary, { total: 3, passed: 3, failed: 0, files: 1 });
    assert.deepEqual(report.tests[1].output, ['logged in']);
  });

  test('test: failures, handler errors, forbidden actions and a broken file', async () => {
    const run = await mecha(['test', BAD, '--json']);
    const report = JSON.parse(run.stdout);
    assert.equal(run.code, 3);
    const byName = Object.fromEntries(report.tests.map((item) => [item.name, item]));
    assert.deepEqual([report.summary.total, report.summary.failed], [6, 5]);
    assert.match(byName['error in addon code'].message, /index/);
    assert.ok(byName['error in addon code'].stack.some((line) => /MechaFailing\.lua:\d+/.test(line)));
    assert.match(byName['error in a handler'].message, /^Lua error during the test/);
    assert.equal(byName['forbidden action'].status, 'passed');
    const [blocked] = byName['forbidden action'].blocked;
    assert.deepEqual([blocked.kind, blocked.file, blocked.line], ['forbidden', path.join(BAD, 'MechaFailing.lua'), 14]);
    assert.deepEqual(report.fileErrors.map(({ file, line }) => [path.basename(file), line]), [['syntax.lua', 1]]);
  });

  test('test: each file gets a fresh client, as a copy and as a client of its own', async (t) => {
    const addon = copyFixture(t, 'MechaFixture');
    const source = `test('fresh NAME', function()
      assertNil(MechaLeftOver)
      assertEquals('0', GetCVar('nameplateShowAll'))
      MechaLeftOver = true
      SetCVar('nameplateShowAll', 1)
      Mecha.AdvanceTime(1)
      print(GetTime())
    end)`;
    for (const name of ['a', 'b', 'c']) writeFileSync(path.join(addon, 'tests', `${name}.lua`), source.replace('NAME', name));
    writeFileSync(path.join(addon, 'tests', 'broken.lua'), 'error("broken file")');
    writeFileSync(path.join(addon, 'tests', 'repeated.lua'), `test('repeated', function()
      for _ = 1, 5 do C_Timer.After(0, function() error('again and again') end) end
      Mecha.AdvanceTime(1)
    end)`);
    const reports = await Promise.all(['1', '0'].map(async (MECHA_COPIES) => {
      const run = await mecha(['test', addon, '--json'], { env: { ...process.env, MECHA_COPIES } });
      assert.equal(run.code, 3, run.stdout);
      // The name of the stage is random.
      return JSON.parse(run.stdout.replace(/([\\/]mecha-|\.\.\.)\w+/g, '$1'), (key, value) => (key === 'durationMs' ? undefined : value));
    }));
    assert.equal(reports[0].summary.passed, 6);
    assert.deepEqual(reports[0], reports[1]);
  });

  test('test: a file that takes too long ends without its client staying behind', async (t) => {
    const addon = copyFixture(t, 'MechaFixture');
    writeFileSync(path.join(addon, 'tests', 'slow.lua'), `test('slow', function() while true do Mecha.AdvanceTime(1) end end)`);
    const run = await mecha(['test', addon, '--timeout', '12', '--json']);
    assert.equal(run.code, 3, run.stdout + run.stderr);
    assert.match(run.stdout + run.stderr, /did not finish within 12 s/);
  });

  test('test: --filter that matches nothing is exit 4', async () => {
    assert.equal((await mecha(['test', GOOD, '--filter', 'no such test'])).code, 4);
  });

  test('test: AdvanceTime runs the timers that its timers start', async (t) => {
    const addon = copyFixture(t, 'MechaFixture');
    writeFileSync(path.join(addon, 'tests', 'nested.lua'), `test('nested timers', function()
      local start, fired, frames = GetTime(), {}, 0
      local function again()
        fired[#fired + 1] = GetTime() - start
        if #fired < 3 then C_Timer.After(1, again) end
      end
      C_Timer.After(1, again)
      CreateFrame('Frame'):SetScript('OnUpdate', function() frames = frames + 1 end)
      Mecha.AdvanceTime(3.5)
      assertEquals(3, #fired)
      for second, at in ipairs(fired) do assertTrue(math.abs(at - second) < 0.06, tostring(at)) end
      assertTrue(math.abs(GetTime() - start - 3.5) < 0.001)
      assertTrue(frames >= 210)
    end)\n`);
    const run = await mecha(['test', addon, '--filter', 'nested timers', '--json']);
    assert.equal(run.code, 0, run.stdout);
  });

  test('check: outdated .toc of a clean addon, with a dependency from the config', async (t) => {
    const root = folder(t, { 'mecha.config.json': JSON.stringify({ addons: [BAD], dependencies: [GOOD] }) });
    const run = await mecha(['check', '--json'], { cwd: root });
    const report = JSON.parse(run.stdout);
    assert.match(JSON.stringify(report), /120105/);
    assert.equal(run.code, 0, run.stdout);
  });

  test('check: an error while loading is exit 1 with file and line', async (t) => {
    const addon = copyFixture(t, 'MechaFixture');
    const main = path.join(addon, 'MechaFixture.lua');
    const lines = readFileSync(main, 'utf8').trimEnd().split('\n').length;
    writeFileSync(main, `${readFileSync(main, 'utf8').trimEnd()}\nns.Explode()\n`);
    const run = await mecha(['check', addon, '--json']);
    assert.equal(run.code, 1, run.stdout);
    assert.ok(JSON.parse(run.stdout).errors.some((error) => error.file === main && error.line >= lines - 3), run.stdout);
  });

  // Every addon with Ace3 catches its errors this way and hands them on.
  test('check: an error that the addon catches and reports itself keeps the whole stack', async (t) => {
    const addon = copyFixture(t, 'MechaFixture');
    const main = path.join(addon, 'MechaFixture.lua');
    writeFileSync(main, `${readFileSync(main, 'utf8').trimEnd()}
local function inner() local nothing; return nothing.x end
local function middle() local value = inner(); return value end
xpcall(function() middle() end, function(message) return geterrorhandler()(message) end)\n`);
    const last = readFileSync(main, 'utf8').trimEnd().split('\n').length;
    const run = await mecha(['check', addon, '--json']);
    assert.equal(run.code, 1, run.stdout);
    const [error] = JSON.parse(run.stdout).errors;
    assert.deepEqual([error.file, error.line], [main, last - 2]);
    const lines = error.stack.map((line) => Number(/MechaFixture\.lua:(\d+): in/.exec(line)?.[1])).filter(Boolean);
    assert.deepEqual(lines.slice(0, 3), [last - 2, last - 1, last], error.stack.join('\n'));
  });

  test('check, test and lua: name the calls that got a default answer', async (t) => {
    const addon = copyFixture(t, 'MechaFixture');
    const main = path.join(addon, 'MechaFixture.lua');
    writeFileSync(main, `${readFileSync(main, 'utf8').trimEnd()}\nlocal points = C_LegacySystem.GetCurrentLegacyPoints()\nfunction ns.CanClip() return SupportsClipCursor() end\n`);
    const line = readFileSync(main, 'utf8').trimEnd().split('\n').length;
    writeFileSync(path.join(addon, 'tests', 'defaults.lua'), "local _, ns = ...\ntest('first', function() ns.CanClip() end)\ntest('second', function() ns.CanClip() end)\ntest('third', function() end)\n");
    const [checked, tested, asked] = (await Promise.all([
      mecha(['check', addon, '--json']), mecha(['test', addon, '--json', '--filter', 'd']), mecha(['lua', '--json', '--headless', 'return C_LegacySystem.GetCurrentLegacyPoints(), UnitName("player")', addon]),
    ])).map(({ stdout }) => JSON.parse(stdout));
    assert.ok(checked.ok);
    assert.deepEqual(checked.unmodelledCalls.map(({ message, file, line }) => [message, file, line]), [['C_LegacySystem.GetCurrentLegacyPoints gave a default answer', main, line - 1]]);
    assert.deepEqual(checked.unmodelledApi.map(({ name }) => name), ['C_LegacySystem.GetCurrentLegacyPoints', 'SupportsClipCursor']);
    const calls = Object.fromEntries(tested.tests.map(({ name, unmodelled }) => [name, unmodelled.map(({ api, line }) => [api, line])]));
    assert.deepEqual([calls.second, calls.third], [[['SupportsClipCursor', line]], []]);
    assert.deepEqual(asked.unmodelledCalls.map(({ api }) => api), ['C_LegacySystem.GetCurrentLegacyPoints']);
  });

  test('shot: one frame, by name and by rectangle', async (t) => {
    const dir = folder(t);
    const byName = path.join(dir, 'frame.png');
    const byArea = path.join(dir, 'area.png');
    const [frame, area] = await Promise.all([
      mecha(['shot', GOOD, '-o', byName, '--frame', 'MechaFixturePanel', '--crop', 'frame', '--size', '1200x768', '--exec', 'print("own")']),
      mecha(['shot', GOOD, '-o', byArea, '--crop', '40x30+0+0', '--size', '1200x768', '--exec', 'print("printed")']),
    ]);
    assert.equal(frame.code, 0, frame.stderr);
    assert.equal(area.code, 0, area.stderr);
    const image = decodePng(readFileSync(byName));
    assert.ok(Math.abs(image.width / image.height - 2) < 0.05, `${image.width}x${image.height}`);
    const [red, green, blue] = pixelAt(image, Math.round(image.width * 0.8), Math.round(image.height * 0.9));
    assert.ok(red > 200 && green < 40 && blue < 40, `${red},${green},${blue}`);
    const { width, height } = decodePng(readFileSync(byArea));
    assert.deepEqual([width, height], [40, 30]);
    assert.deepEqual([frame.stdout, area.stdout], [`own\n${byName}\n`, `printed\n${byArea}\n`]);
  });

  test('shot: waits for a fade, but not when the code sets the time', async (t) => {
    const dir = folder(t);
    const fade = `local box = CreateFrame("Frame", nil, UIParent)
      box:SetAllPoints() box:SetFrameStrata("TOOLTIP")
      box:CreateTexture():SetAllPoints() box:GetRegions():SetColorTexture(1, 1, 1)
      local group = box:CreateAnimationGroup()
      local alpha = group:CreateAnimation("Alpha")
      alpha:SetFromAlpha(0) alpha:SetToAlpha(1) alpha:SetDuration(0.4)
      group:Play()`;
    const take = async (name, code) => {
      const file = path.join(dir, name);
      const run = await mecha(['shot', '-o', file, '--crop', '20x20+100+100', '--background', 'black', '--exec', code]);
      assert.equal(run.code, 0, run.stderr);
      return pixelAt(decodePng(readFileSync(file)), 10, 10)[0];
    };
    const [ended, half] = await Promise.all([take('ended.png', fade), take('half.png', `${fade} Mecha.AdvanceTime(0.15)`)]);
    assert.ok(ended > 250 && half < 200, `${ended}, ${half}`);
  });

  test('check: an error in an XML script has its file and line', async (t) => {
    const addon = copyFixture(t, 'MechaFixture');
    writeFileSync(path.join(addon, 'Broken.xml'), '<Ui>\n<Frame name="MechaBroken">\n<Scripts>\n<OnLoad>\nself.x = 1\nMissing()\n</OnLoad>\n</Scripts>\n</Frame>\n</Ui>\n');
    appendFileSync(path.join(addon, 'MechaFixture.toc'), '\nBroken.xml\n');
    const run = await mecha(['check', addon, '--json']);
    const { errors } = JSON.parse(run.stdout);
    assert.equal(run.code, 1, run.stdout);
    assert.deepEqual(errors.map(({ file, line, handler }) => [path.basename(file), line, handler]), [['Broken.xml', 6, 'OnLoad of MechaBroken']]);
  });

  test('lua: values, scenario, taint and errors', async () => {
    const code = 'print("hi") return InCombatLockdown(), issecure()';
    const run = await mecha(['lua', code, GOOD, '--scenario', 'combat', '--as', 'MechaFixture', '--json']);
    const result = JSON.parse(run.stdout);
    assert.deepEqual([run.code, result.values, result.prints], [0, ['true', 'false'], ['hi']]);
    const failed = await mecha(['lua', 'error("boom")', '--headless']);
    assert.equal(failed.code, 1);
    assert.match(failed.stderr, /boom/);
    const tainted = await mecha(['lua', 'CreateFrame("Frame", nil, nil, "NoSuchTemplate")', GOOD, '--headless', '--as', 'MechaFixture']);
    assert.match(tainted.stderr, /Lua Taint: MechaFixture/);
    const later = await mecha(['lua', 'C_Timer.After(1, function() error("later") end) Mecha.AdvanceTime(2) return 1', '--headless']);
    assert.deepEqual([later.code, later.stdout.trim()], [1, '1']);
    assert.match(later.stderr, /error lua:1: later/);
  });

  test('a killed command leaves no client behind', { skip: process.platform === 'win32' && 'needs pgrep' }, async () => {
    const command = spawn(process.execPath, [MECHA, 'lua', 'Mecha.AdvanceTime(100000)', '--headless'], { stdio: 'ignore' });
    const until = async (done, what) => {
      for (const start = Date.now(); !done();) {
        assert.ok(Date.now() - start < 30_000, `${what} within 30 s`);
        await new Promise((resolve) => setTimeout(resolve, 100));
      }
    };
    let client = 0;
    await until(() => {
      client = Number(spawnSync('pgrep', ['-P', String(command.pid)], { encoding: 'utf8' }).stdout);
      return client;
    }, 'a client');
    command.kill('SIGKILL');
    await until(() => spawnSync('ps', ['-p', String(client)]).status !== 0, 'no client');
  });

  test('tree: a frame, and exit 1 when there is none', async () => {
    const found = await mecha(['tree', GOOD, '--frame', 'MechaFixturePanel']);
    assert.equal(found.code, 0, found.stderr);
    assert.match(found.stdout, /MechaFixturePanel/);
    assert.equal((await mecha(['tree', GOOD, '--frame', 'NoSuchFrameHere'])).code, 1);
  });

  test('scenarios: lists them', async (t) => {
    const run = await mecha(['scenarios', '--json'], { env: await isolated(t) });
    assert.equal(run.code, 0, run.stderr);
    assert.ok(JSON.parse(run.stdout).some(({ name }) => name === 'raid-boss'));
  });
});
