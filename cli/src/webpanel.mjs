import { spawn } from 'node:child_process';
import { randomBytes, timingSafeEqual } from 'node:crypto';
import { existsSync, readFileSync } from 'node:fs';
import http from 'node:http';
import path from 'node:path';
import { PassThrough, Writable } from 'node:stream';
import { CACHE, PANEL_APP, ROOT } from './paths.mjs';

// The control window where there is no app for it: the page in panel/, served to this computer only,
// in a window of Edge without browser controls. Commands can run Lua and open files, so every
// request needs the token from the address, and pages of other sites are turned away.

const PAGE = path.join(ROOT, 'panel');
const FILES = { 'index.html': 'text/html', 'panel.css': 'text/css', ...Object.fromEntries(['panel', 'dom', 'github', 'link', 'open', 'settings'].map((name) => [`${name}.js`, 'text/javascript'])) };
/** A page that is loaded again is gone for a moment; one that was closed does not come back. */
const GONE_MS = 2500;
const LIMIT = 1_000_000;

const same = (given, token) => typeof given === 'string' && given.length === token.length && timingSafeEqual(Buffer.from(given), Buffer.from(token));

/** Serves the window for one backend. `gone` resolves when the window was closed: true when it asked to quit. */
export async function servePanel(backend, { goneMs = GONE_MS } = {}) {
  const token = randomBytes(24).toString('hex');
  let client = null;
  let timer = null;
  let origin;
  const panel = { alive: true };
  panel.gone = new Promise((resolve) => {
    panel.leave = (asked) => {
      panel.alive = false;
      resolve(asked);
    };
  });

  const events = (request, response) => {
    clearTimeout(timer);
    client?.response.end();
    response.writeHead(200, { 'content-type': 'text/event-stream', 'cache-control': 'no-store' });
    const input = new PassThrough();
    const own = { response, input };
    client = own;
    // The backend writes whole lines, each a JSON message, which is what an event can carry.
    const output = new Writable({ decodeStrings: false, write: (line, _, done) => { response.write(`data: ${String(line).trim()}\n\n`); done(); } });
    backend.attach(input, output);
    response.on('close', () => {
      input.end();
      if (client !== own) return;
      client = null;
      timer = setTimeout(() => panel.leave(Boolean(backend.quitting)), goneMs);
    });
  };

  const command = (request, response) => {
    let body = '';
    request.setEncoding('utf8');
    request.on('data', (chunk) => {
      body += chunk;
      if (body.length > LIMIT) request.destroy();
    });
    request.on('end', () => {
      let line;
      try {
        line = JSON.stringify(JSON.parse(body));
      } catch {
        response.writeHead(400).end();
        return;
      }
      client?.input.write(`${line}\n`);
      response.writeHead(client ? 204 : 409).end();
    });
  };

  const server = http.createServer((request, response) => {
    const url = new URL(request.url, origin);
    const refuse = (code) => response.writeHead(code).end();
    if (`http://${request.headers.host}` !== origin) return refuse(403);
    if (request.headers.origin && request.headers.origin !== origin) return refuse(403);
    const name = url.pathname.slice(1) || 'index.html';
    if (request.method === 'GET' && Object.hasOwn(FILES, name)) {
      response.writeHead(200, {
        'content-type': `${FILES[name]}; charset=utf-8`, 'cache-control': 'no-store', 'referrer-policy': 'no-referrer', 'x-content-type-options': 'nosniff',
        'content-security-policy': "default-src 'none'; script-src 'self'; style-src 'self' 'unsafe-inline'; connect-src 'self'; frame-ancestors 'none'",
      });
      return response.end(readFileSync(path.join(PAGE, name)));
    }
    if (!same(url.searchParams.get('token'), token)) return refuse(403);
    if (request.method === 'GET' && name === 'events') return events(request, response);
    if (request.method === 'POST' && name === 'command') return command(request, response);
    return refuse(404);
  });
  await new Promise((resolve, reject) => server.once('error', reject).listen(0, '127.0.0.1', resolve));
  origin = `http://127.0.0.1:${server.address().port}`;
  panel.url = `${origin}/?token=${token}`;
  panel.end = async () => {
    clearTimeout(timer);
    client?.response.end();
    server.close();
    server.closeAllConnections();
  };
  return panel;
}

/** The program and arguments that show `url` as a window of its own, or in the default browser. */
export function windowCommand(url, platform = process.platform, env = process.env, exists = existsSync) {
  if (platform === 'win32') {
    const { join } = path.win32;
    const edge = [env['ProgramFiles(x86)'], env.ProgramFiles, env.LOCALAPPDATA].filter(Boolean)
      .map((dir) => join(dir, 'Microsoft', 'Edge', 'Application', 'msedge.exe')).find((file) => exists(file));
    // A profile of its own keeps the window apart from the browser, with its own size and place.
    return edge ? [edge, [`--app=${url}`, `--user-data-dir=${join(CACHE, 'window')}`, '--window-size=960,720', '--no-first-run', '--no-default-browser-check']]
      : ['rundll32', ['url.dll,FileProtocolHandler', url]];
  }
  return platform === 'darwin' ? ['/usr/bin/open', [url]] : ['xdg-open', [url]];
}

export async function openWebPanel(backend) {
  const panel = await servePanel(backend);
  const [program, args] = windowCommand(panel.url);
  const child = spawn(program, args, { stdio: 'ignore', detached: true });
  child.on('error', () => {});
  child.unref();
  return panel;
}

/** Runs the system's own dialog. Resolves to null when nothing was chosen. */
function dialog({ windows, mac, linux }, platform) {
  const script = `Add-Type -AssemblyName System.Windows.Forms
[Console]::OutputEncoding = [Text.Encoding]::UTF8
$owner = New-Object System.Windows.Forms.Form -Property @{ TopMost = $true }
${windows}`;
  const [program, args] = {
    win32: ['powershell.exe', ['-NoProfile', '-STA', '-Command', script]],
    darwin: ['/usr/bin/osascript', ['-e', mac]],
  }[platform] ?? ['zenity', ['--file-selection', ...linux]];
  return new Promise((resolve, reject) => {
    const child = spawn(program, args, { stdio: ['ignore', 'pipe', 'ignore'] });
    let text = '';
    child.stdout.setEncoding('utf8').on('data', (chunk) => (text += chunk));
    child.on('error', reject);
    child.on('close', () => resolve(text.trim() || null));
  });
}

export const chooseFolder = (platform = process.platform) => dialog({
  windows: `$dialog = New-Object System.Windows.Forms.FolderBrowserDialog -Property @{ Description = 'Choose an addon folder' }
if ($dialog.ShowDialog($owner) -eq 'OK') { [Console]::Write($dialog.SelectedPath) }`,
  mac: 'POSIX path of (choose folder with prompt "Choose an addon folder")',
  linux: ['--directory', '--title=Choose an addon folder'],
}, platform);

export const chooseImage = (platform = process.platform) => dialog({
  windows: `$dialog = New-Object System.Windows.Forms.OpenFileDialog -Property @{ Title = 'Choose a background'; Filter = 'Pictures|*.png;*.jpg;*.jpeg' }
if ($dialog.ShowDialog($owner) -eq 'OK') { [Console]::Write($dialog.FileName) }`,
  mac: 'POSIX path of (choose file with prompt "Choose a background" of type {"public.png", "public.jpeg"})',
  linux: ['--title=Choose a background', '--file-filter=Pictures | *.png *.jpg *.jpeg'],
}, platform);

/**
 * The program and arguments that bring the options window to the front. The Mac app answers with both
 * of its windows, itself in front. Edge names its window after the page's title, see syncBar() in panel.js.
 */
export function optionsCommand(addons, platform = process.platform, web = process.env.MECHA_PANEL === 'web') {
  if (platform === 'darwin') return web ? null : ['/usr/bin/open', [PANEL_APP]];
  if (platform !== 'win32') return null;
  const title = `${addons} \u2013 Mecha`.replaceAll("'", "''");
  return ['powershell.exe', ['-NoProfile', '-Command', `[void](New-Object -ComObject WScript.Shell).AppActivate('${title}')`]];
}

export function showOptionsWindow(addons) {
  const command = optionsCommand(addons);
  if (command) spawn(...command, { stdio: 'ignore' }).on('error', () => {});
}
