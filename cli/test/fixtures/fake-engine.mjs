#!/usr/bin/env node
// Stands in for the engine's window: the same control channel and output, and no UI.
import { rmSync, writeFileSync } from 'node:fs';
import net from 'node:net';
import { tmpdir } from 'node:os';
import path from 'node:path';

const file = path.join(tmpdir(), `wow-lua-${process.pid}.json`);
const emit = (item) => console.log(`@@MECHA ${JSON.stringify(item)}`);
const login = () => {
  emit({ t: 'loading' });
  setTimeout(() => emit({ t: 'world' }), 5);
};
const quit = () => {
  console.log('[wow-sim] Session finalization succeeded');
  process.stdout.write('', () => process.exit(0));
};
process.on('exit', () => rmSync(file, { force: true }));

const world = { players: 5, enemies: 0, moving: false, mounted: false, flying: false, falling: false, swimming: false };
const sound = { muted: process.env.WOW_SIM_NO_SOUND === '1', volume: 1 };
let combat = false;
let menu = null;
const lines = (...items) => ({ Output: items.map((item) => `@@MECHA ${JSON.stringify(item)}`).join('\n') });

function answer(request) {
  if (request.SetSound) {
    if (process.env.FAKE_ENGINE_IS_OLD) return { Error: 'Invalid request: unknown variant `SetSound`' };
    return { Output: JSON.stringify(Object.assign(sound, request.SetSound)) };
  }
  if (request.SetMenu) {
    menu = request.SetMenu.menu;
    return { Output: 'ok' };
  }
  if (request.DumpTree) {
    return { Tree: [
      'MyFrame [Frame] (10x20) visible MEDIUM:1 @MyAddon x=1, y=2, alpha=1.00',
      'Other [Frame] (10x20) visible LOW:0 @Else x=1, y=2, alpha=1.00',
      '  .empty [Texture] (0x0) visible LOW:0 x=1, y=2, alpha=1.00',
    ].join('\n') };
  }
  const code = request.Exec?.code;
  if (request === 'ShowWindow') {
    setTimeout(() => emit({ t: 'options' }), 5); // as if the cogwheel on it was clicked
    return { Output: 'ok' };
  }
  if (code === undefined) return { Output: 'Pong' };
  if (code === 'Quit()') setTimeout(quit, 5);
  if (code.includes('ReloadUI()')) setTimeout(login, 5);
  if (code.includes('crash the engine')) process.abort();
  if (/Mecha\.(Enter|Leave)Combat\(\)/.test(code)) emit({ t: 'combat', on: (combat = code.includes('Mecha.EnterCombat()')) });
  const mounted = /A_Admin\.SetMounted\((\w+)\)/.exec(code);
  if (mounted) world.mounted = mounted[1] === 'true';
  if (code.includes('t = "info"')) {
    return lines({
      t: 'info', combat, uiScale: null, classes: [{ name: 'Paladin', specs: ['Holy'] }], races: ['Human', 'Dwarf'], class: 'Paladin', spec: 'Holy', race: 'Human',
      scenarios: [{ name: 'combat', description: 'Fighting.', unmodelled: ['casts'] }], world, width: 1024, height: 768,
    }, { t: 'ready' });
  }
  const choice = /choose:([\w%.!~*'()-]+):/.exec(code)?.[1];
  if (choice) emit({ t: 'menu', ...JSON.parse(decodeURIComponent(choice)) }); // as if it was clicked in the menu under the gear
  if (code.includes('return Menu()')) return lines({ t: 'result', values: [JSON.stringify(menu)] }, { t: 'ready' });
  if (code.includes('return Sound()')) return lines({ t: 'result', values: [JSON.stringify(sound)] }, { t: 'ready' });
  return lines({ t: 'ready' });
}

const server = net.createServer((connection) => {
  let data = '';
  connection.on('error', () => {});
  connection.setEncoding('utf8').on('data', (chunk) => {
    data += chunk;
    const parts = data.split('\n');
    if (parts.length > 2) connection.end(`${JSON.stringify(answer(JSON.parse(parts[1])))}\n`);
  });
});
server.listen(0, '127.0.0.1', () => {
  writeFileSync(file, JSON.stringify({ pid: process.pid, port: server.address().port, token: 'x' }));
  login();
});
