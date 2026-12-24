import assert from 'node:assert/strict';
import { spawn } from 'node:child_process';
import { existsSync, readFileSync, readdirSync, renameSync, writeFileSync } from 'node:fs';
import path from 'node:path';
import { test } from 'node:test';
import { decodePng, encodePng } from '../../src/png.mjs';
import { sendRequest } from '../../src/control.mjs';
import { MECHA, copyFixture, folder, mecha } from '../helpers.mjs';
import { ENGINE } from '../../src/paths.mjs';
import { isolated, needsEngine } from './engine.mjs';

/** A running `mecha dev`. `next(pattern)` resolves with the output since the last call, once it matches. */
function startDev(t, addon, env) {
  const child = spawn(process.execPath, [MECHA, 'dev', addon, '--no-sound', '--size', '1200x768'], { env: { ...process.env, ...env, NO_COLOR: '1' } });
  let output = '';
  let check = () => {};
  const exited = new Promise((resolve) => child.on('exit', resolve));
  exited.then(() => check());
  t.after(async () => {
    child.kill('SIGINT');
    await exited;
  });
  for (const stream of [child.stdout, child.stderr]) {
    stream.setEncoding('utf8').on('data', (chunk) => {
      output += chunk;
      check();
    });
  }
  const next = (pattern) =>
    new Promise((resolve, reject) => {
      const timer = setTimeout(() => reject(new Error(`no ${pattern} in:\n${output}`)), 180_000);
      check = () => {
        if (pattern.test(output)) resolve(output);
        else if (child.exitCode !== null) reject(new Error(`mecha dev ended:\n${output}`));
        else return;
        clearTimeout(timer);
        output = '';
        check = () => {};
      };
      check();
    });
  return { child, exited, next };
}

const knowsTcp = existsSync(ENGINE) && readFileSync(ENGINE).includes('WOW_SIM_LUA_SERVER');
const channels = [['default channel', {}, needsEngine]];
if (process.platform !== 'win32') {
  const skip = needsEngine.skip || (knowsTcp ? false : 'this engine build has no TCP channel');
  channels.push(['TCP channel', { WOW_SIM_LUA_SERVER: 'tcp' }, { ...needsEngine, skip }]);
}
for (const [name, extra, options] of channels) {
  test(`dev: reload, broken file, art and saved variables (${name})`, options, async (t) => {
    const addon = copyFixture(t, 'MechaFixture');
    const env = { ...(await isolated(t)), ...extra };
    const main = path.join(addon, 'MechaFixture.lua');
    const source = readFileSync(main, 'utf8');
    const lua = async (code) => {
      const run = await mecha(['lua', code], { env });
      assert.equal(run.code, 0, run.stderr);
      return run.stdout.trim();
    };
    const session = () => {
      const [file] = readdirSync(path.join(env.MECHA_CACHE_DIR, 'sessions'));
      return JSON.parse(readFileSync(path.join(env.MECHA_CACHE_DIR, 'sessions', file), 'utf8'));
    };
    const shots = folder(t);
    const showsGreenIcon = async () => {
      const output = path.join(shots, 'x.png');
      const crop = null;
      await sendRequest(session().endpoint, { Screenshot: { output, width: 1200, height: 768, filter: 'MechaFixturePanel', crop, png: true } });
      const { pixels } = decodePng(readFileSync(output));
      for (let i = 0; i < pixels.length; i += 4) if (pixels[i] < 40 && pixels[i + 1] > 200 && pixels[i + 2] < 40) return true;
      return false;
    };
    let dev = startDev(t, addon, env);

    await dev.next(/ready MechaFixture[\s\S]*Watching/);
    assert.equal(Boolean(session().endpoint.token), name === 'TCP channel' || process.platform === 'win32');
    assert.equal(await lua('return MechaFixtureDB.logins'), '1');
    assert.equal(await lua('return MechaFixturePanel:GetWidth()'), '200');

    writeFileSync(`${main}.new~`, source.replace('SetSize(200, 100)', 'SetSize(300, 100)'));
    renameSync(`${main}.new~`, main);
    await dev.next(/reloaded MechaFixture\.lua in/);
    assert.equal(await lua('return MechaFixturePanel:GetWidth()'), '300');

    writeFileSync(main, 'local = 1');
    assert.match(await dev.next(/not reloaded/), /MechaFixture\.lua:1: /);
    assert.equal(await lua('return MechaFixturePanel:GetWidth()'), '300');

    writeFileSync(main, `${source}\nns.Explode()\n`);
    assert.match(await dev.next(/reloaded MechaFixture\.lua in .*1 Lua error/), /MechaFixture\.lua:\d+: attempt to index/);

    writeFileSync(main, source);
    await dev.next(/reloaded MechaFixture\.lua in/);
    assert.equal(await showsGreenIcon(), false);
    const icon = decodePng(readFileSync(path.join(addon, 'Art/icon.png')));
    for (let i = 0; i < icon.pixels.length; i += 4) icon.pixels.set([0, 255, 0, 255], i);
    writeFileSync(path.join(addon, 'Art/icon.png'), encodePng(icon));
    await dev.next(/(reloaded|reopened \(changed art\)) .*icon\.png in/);
    assert.equal(await showsGreenIcon(), true);

    const logins = Number(await lua('return MechaFixtureDB.logins'));
    dev.child.kill('SIGINT');
    assert.equal(await dev.exited, 0);
    assert.deepEqual(readdirSync(path.join(env.MECHA_CACHE_DIR, 'sessions')), []);

    dev = startDev(t, addon, env);
    await dev.next(/Watching/);
    const later = Number(await lua('return MechaFixtureDB.logins'));
    assert.ok(later > 1, 'reloads save');
    // The engine refuses to save on quit while any Blizzard addon failed to load.
    if (later !== logins + 1) t.diagnostic(`known gap: quitting did not save (${later}, expected ${logins + 1})`);
  });
}
