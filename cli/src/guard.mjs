import { spawn } from 'node:child_process';
import { rmSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { sendRequest } from './control.mjs';
import { removeSession } from './session.mjs';

// A process that is killed cannot clean up. This second, tiny process notices when the first one is
// gone, because the pipe between them closes, and then ends the game window it left behind: it asks
// the window to quit, so SavedVariables are saved, and kills it only when it does not.

const QUIT_MS = 8000;

export class Guard {
  constructor() {
    this.child = spawn(process.execPath, [fileURLToPath(import.meta.url), '--guard'], {
      stdio: ['pipe', 'ignore', 'ignore'], detached: true, windowsHide: true,
    });
    this.child.on('error', () => {});
    this.child.stdin.on('error', () => {});
    this.child.unref();
    this.child.stdin.unref?.();
  }

  /** `{ pid, endpoint, folder }` of the window to end, or null when there is none. */
  watch(target) {
    this.child.stdin.write(`${JSON.stringify(target)}\n`);
  }

  close() {
    this.child.stdin.end();
  }
}

const isAlive = (pid) => {
  try {
    process.kill(pid, 0);
    return true;
  } catch {
    return false;
  }
};

async function endWindow({ pid, endpoint, folder }) {
  if (isAlive(pid) && endpoint) sendRequest(endpoint, { Exec: { code: 'Quit()' } }, QUIT_MS).catch(() => {});
  const deadline = Date.now() + (endpoint ? QUIT_MS : 0);
  while (isAlive(pid) && Date.now() < deadline) await new Promise((resolve) => setTimeout(resolve, 50));
  if (isAlive(pid)) process.kill(pid, 'SIGKILL');
  removeSession(pid);
  if (folder) rmSync(folder, { recursive: true, force: true, maxRetries: 10, retryDelay: 50 });
}

if (process.argv[2] === '--guard') {
  for (const signal of ['SIGINT', 'SIGHUP', 'SIGTERM']) process.on(signal, () => {});
  let target = null;
  let rest = '';
  process.stdin.setEncoding('utf8').on('data', (chunk) => {
    const lines = (rest + chunk).split('\n');
    rest = lines.pop();
    for (const line of lines) target = JSON.parse(line);
  });
  process.stdin.on('close', async () => {
    if (target) await endWindow(target).catch(() => {});
    process.exit(0);
  });
}
