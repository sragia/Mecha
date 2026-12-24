import assert from 'node:assert/strict';
import { once } from 'node:events';
import { mkdirSync, realpathSync, writeFileSync } from 'node:fs';
import http from 'node:http';
import path from 'node:path';
import { test } from 'node:test';
import { folder } from './helpers.mjs';

process.env.MECHA_CACHE_DIR = folder({ after: (work) => process.on('exit', work) });
const { Backend } = await import('../src/backend.mjs');
const { Recents } = await import('../src/recents.mjs');
const { servePanel, windowCommand } = await import('../src/webpanel.mjs');

async function serve(t, options) {
  const dir = folder(t);
  const backend = new Backend({ recents: new Recents(path.join(dir, 'recents.json')), settingsFile: path.join(dir, 'settings.json') });
  const panel = await servePanel(backend, options);
  t.after(() => panel.end());
  const { origin, searchParams } = new URL(panel.url);
  return { backend, panel, origin, token: searchParams.get('token') };
}

/** Reads the messages of an event stream. */
async function* messages(response) {
  let rest = '';
  for await (const chunk of response.body.pipeThrough(new TextDecoderStream())) {
    const parts = (rest + chunk).split('\n\n');
    rest = parts.pop();
    for (const part of parts) yield JSON.parse(part.replace(/^data: /, ''));
  }
}

test('web window: carries messages and commands', async (t) => {
  const { origin, token } = await serve(t);
  const page = await fetch(origin);
  assert.match(await page.text(), /panel\.js/);
  assert.match(page.headers.get('content-security-policy'), /default-src 'none'/);
  const stream = messages(await fetch(`${origin}/events?token=${token}`));
  assert.equal((await stream.next()).value.type, 'hello');
  assert.equal((await stream.next()).value.type, 'state');
  assert.equal((await stream.next()).value.type, 'problems');
  const sent = await fetch(`${origin}/command?token=${token}`, { method: 'POST', body: JSON.stringify({ id: 1, command: 'reload' }) });
  assert.equal(sent.status, 204);
  assert.deepEqual((await stream.next()).value, { type: 'reply', id: 1, ok: false, error: 'No addon is open.' });
});

test('web window: refuses everyone without the token, other sites and other names for this computer', async (t) => {
  const { origin, token } = await serve(t);
  const status = async (url, options) => (await fetch(`${origin}/${url}`, options)).status;
  assert.equal(await status('events'), 403);
  assert.equal(await status(`events?token=${'0'.repeat(token.length)}`), 403);
  assert.equal(await status('command', { method: 'POST', body: '{}' }), 403);
  assert.equal(await status(`command?token=${token}`, { method: 'POST', body: '{}', headers: { origin: 'http://evil.example' } }), 403);
  assert.equal(await status('../cli/mecha.mjs'), 403);
  assert.equal(await status(`demo.js?token=${token}`), 404);
  // A name that an attacker's DNS points at this computer.
  const request = http.get(`${origin}/index.html`, { headers: { host: 'evil.example' } });
  const [response] = await once(request, 'response');
  response.resume();
  assert.equal(response.statusCode, 403);
});

test('web window: a reload of the page is not the end, closing it is', async (t) => {
  const { panel, origin, token } = await serve(t, { goneMs: 300 });
  const open = async () => {
    const control = new AbortController();
    await fetch(`${origin}/events?token=${token}`, { signal: control.signal });
    return control;
  };
  (await open()).abort();
  const second = await open();
  await new Promise((resolve) => setTimeout(resolve, 500));
  assert.equal(panel.alive, true);
  second.abort();
  assert.equal(await panel.gone, false);
  assert.equal(panel.alive, false);
});

test('web window: shows lines of the open addons only', async (t) => {
  const { backend, origin, token } = await serve(t);
  const root = realpathSync(folder(t));
  const dir = path.join(root, 'My');
  mkdirSync(dir);
  writeFileSync(path.join(dir, 'A.lua'), 'one\r\ntwo\r\nthree\r\nfour');
  writeFileSync(path.join(root, 'secret.txt'), 'secret');
  backend.current = () => ({ addons: [{ dir }] });
  const stream = messages(await fetch(`${origin}/events?token=${token}`));
  const ask = async (args) => {
    await fetch(`${origin}/command?token=${token}`, { method: 'POST', body: JSON.stringify({ id: 1, command: 'readLines', args }) });
    for (;;) {
      const { value } = await stream.next();
      if (value.type === 'reply') return value;
    }
  };
  assert.deepEqual((await ask({ file: path.join(dir, 'A.lua'), line: 1 })).result, { from: 1, lines: ['one', 'two', 'three'] });
  assert.deepEqual((await ask({ file: path.join(dir, 'A.lua'), line: 4 })).result, { from: 2, lines: ['two', 'three', 'four'] });
  assert.deepEqual((await ask({ file: path.join(dir, 'A.lua'), line: 9 })).result.lines, []);
  assert.match((await ask({ file: path.join(dir, '..', 'secret.txt'), line: 1 })).error, /not part of an open addon/);
});

test('web window: Edge as a window on Windows, else the default browser', () => {
  const env = { 'ProgramFiles(x86)': 'C:\\Program Files (x86)' };
  const [program, args] = windowCommand('http://x/', 'win32', env, () => true);
  assert.equal(program, 'C:\\Program Files (x86)\\Microsoft\\Edge\\Application\\msedge.exe');
  assert.ok(args.includes('--app=http://x/'));
  assert.equal(windowCommand('http://x/', 'win32', env, () => false)[0], 'rundll32');
});
