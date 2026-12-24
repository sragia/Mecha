import assert from 'node:assert/strict';
import { once } from 'node:events';
import { writeFileSync } from 'node:fs';
import net from 'node:net';
import path from 'node:path';
import { test } from 'node:test';
import { findEndpoint, sendRequest } from '../src/control.mjs';
import { folder } from './helpers.mjs';

const PID = 999999999; // no process has it, so no real socket either

/** Speaks the engine's protocol: the token line when there is one, then a JSON line per request. */
async function serve(t, listenOn, token, answer) {
  const seen = [];
  const server = net.createServer((connection) => {
    let data = '';
    connection.on('error', () => {});
    connection.on('data', (chunk) => {
      data += chunk;
      const lines = data.split('\n');
      if (lines.length < (token ? 3 : 2)) return;
      if (token && lines[0] !== token) return void connection.end('{"Error":"Invalid token"}\n');
      seen.push(JSON.parse(lines[token ? 1 : 0]));
      answer(connection);
    });
  });
  server.listen(...listenOn);
  await once(server, 'listening');
  t.after(() => server.close());
  return { seen, address: server.address() };
}

const reply = (text) => (connection) => connection.write(text);

test('TCP: reads the endpoint file and sends the token first', async (t) => {
  const dir = folder(t);
  assert.equal(findEndpoint(PID, dir), null);
  writeFileSync(path.join(dir, `wow-lua-${PID}.json`), '{"pid":1,"po');
  assert.equal(findEndpoint(PID, dir), null, 'half-written file');
  // The answer arrives in two parts.
  const { seen, address } = await serve(t, [0, '127.0.0.1'], 'secret', (connection) => {
    connection.write('{"Output":"a\\n');
    setTimeout(() => connection.write('ž"}\n'), 20);
  });
  writeFileSync(path.join(dir, `wow-lua-${PID}.json`), JSON.stringify({ pid: PID, port: address.port, token: 'secret' }));
  const endpoint = findEndpoint(PID, dir);
  assert.deepEqual(endpoint, { port: address.port, token: 'secret' });
  assert.equal(await sendRequest(endpoint, { Exec: { code: 'x\ny' } }), 'a\nž');
  assert.deepEqual(seen, [{ Exec: { code: 'x\ny' } }]);
  await assert.rejects(sendRequest({ ...endpoint, token: 'wrong' }, 'Ping'), /Invalid token/);
});

test('unix socket: no token', { skip: process.platform === 'win32' }, async (t) => {
  const socket = path.join(folder(t), 's');
  const { seen } = await serve(t, [socket], null, reply('{"Output":"pong"}\n'));
  assert.equal(await sendRequest({ socket }, 'Ping'), 'pong');
  assert.deepEqual(seen, ['Ping']);
});

test('reports a silent, a closing, a talking-nonsense and a missing window', async (t) => {
  const at = async (answer) => ({ port: (await serve(t, [0, '127.0.0.1'], 'x', answer)).address.port, token: 'x' });
  await assert.rejects(sendRequest(await at(() => {}), 'Ping', 50), /did not answer: nothing within/);
  await assert.rejects(sendRequest(await at((connection) => connection.end()), 'Ping'), /closed the connection/);
  await assert.rejects(sendRequest(await at(reply('nonsense\n')), 'Ping'), /it sent nonsense/);
  await assert.rejects(sendRequest(await at(reply('{"Error":"bad code"}\n')), 'Ping'), /^CliError: bad code|bad code/);
  await assert.rejects(sendRequest({ port: 1, token: 'x' }, 'Ping'), /ECONNREFUSED/);
});
