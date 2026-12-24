import { execFile } from 'node:child_process';
import { cpSync, mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

export const MECHA = fileURLToPath(new URL('../mecha.mjs', import.meta.url));
export const fixture = (name) => fileURLToPath(new URL(`fixtures/${name}`, import.meta.url));

/** A temporary folder with the given files, removed when the test ends. */
export function folder(t, files = {}) {
  const dir = mkdtempSync(path.join(tmpdir(), 'mecha-test-'));
  t.after(() => rmSync(dir, { recursive: true, force: true, maxRetries: 10 }));
  for (const [name, content] of Object.entries(files)) {
    mkdirSync(path.dirname(path.join(dir, name)), { recursive: true });
    writeFileSync(path.join(dir, name), content);
  }
  return dir;
}

export function copyFixture(t, name) {
  const dir = path.join(folder(t), name);
  cpSync(fixture(name), dir, { recursive: true });
  return dir;
}

export function mecha(args, { cwd, env } = {}) {
  return new Promise((resolve) => {
    const options = { cwd, env: { ...process.env, NO_COLOR: '1', ...env }, maxBuffer: 64 << 20 };
    execFile(process.execPath, [MECHA, ...args], options, (error, stdout, stderr) =>
      resolve({ code: error ? error.code : 0, stdout, stderr }),
    );
  });
}
