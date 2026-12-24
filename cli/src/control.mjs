import { existsSync, readFileSync } from 'node:fs';
import net from 'node:net';
import { tmpdir } from 'node:os';
import path from 'node:path';
import { CliError, EXIT } from './errors.mjs';

// The engine's control channel: one JSON request per line, one JSON answer per line. Unix uses a
// socket named by the process id. Windows (and WOW_SIM_LUA_SERVER=tcp) uses a local TCP port, found
// through a file that also holds the token to send first.

/** How to reach window `pid`, or null while it is not listening. */
export function findEndpoint(pid, folder = tmpdir()) {
  try {
    const { port, token } = JSON.parse(readFileSync(path.join(folder, `wow-lua-${pid}.json`), 'utf8'));
    if (Number.isInteger(port) && token) return { port, token };
  } catch (error) {
    // Missing, or half written: ask again later.
    if (error.code !== 'ENOENT' && !(error instanceof SyntaxError)) throw error;
  }
  const socket = `/tmp/wow-lua-${pid}.sock`;
  return process.platform !== 'win32' && existsSync(socket) ? { socket } : null;
}

/** Resolves to the endpoint, or null when the process ends or the time is up first. */
export async function waitForEndpoint(pid, exited, timeoutMs) {
  let running = true;
  exited.then(() => (running = false));
  const deadline = Date.now() + timeoutMs;
  while (running && Date.now() < deadline) {
    const endpoint = findEndpoint(pid);
    if (endpoint) return endpoint;
    await new Promise((resolve) => setTimeout(resolve, 25));
  }
  return null;
}

/** Sends one request and resolves to the payload of the answer. */
export function sendRequest(endpoint, request, timeoutMs = 60_000) {
  return new Promise((resolve, fail) => {
    const reject = (reason) => fail(new CliError(`The window did not answer: ${reason}`, EXIT.load));
    const connection = endpoint.socket
      ? net.connect(endpoint.socket)
      : net.connect({ host: '127.0.0.1', port: endpoint.port });
    let data = '';
    connection.setEncoding('utf8');
    connection.setTimeout(timeoutMs, () => connection.destroy(new Error(`nothing within ${timeoutMs / 1000} s`)));
    connection.on('connect', () => {
      connection.write(`${endpoint.token ? `${endpoint.token}\n` : ''}${JSON.stringify(request)}\n`);
    });
    connection.on('data', (chunk) => {
      data += chunk;
      const end = data.indexOf('\n');
      if (end < 0) return;
      connection.end();
      let answer;
      try {
        answer = JSON.parse(data.slice(0, end));
      } catch {
        reject(`it sent ${data.slice(0, 80)}`);
        return;
      }
      if (answer.Error === undefined) resolve(answer.Output ?? answer.Tree ?? answer);
      else fail(new CliError(answer.Error, EXIT.failed));
    });
    connection.on('close', () => reject('it closed the connection'));
    connection.on('error', (error) => reject(error.message));
  });
}
