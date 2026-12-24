import { mkdirSync, readFileSync, readdirSync, rmSync, writeFileSync } from 'node:fs';
import path from 'node:path';
import { SESSIONS_DIR } from './paths.mjs';

// One file per open `mecha dev`, named by the pid of its window, so `mecha lua` and `mecha tree` find it.
const fileOf = (pid) => path.join(SESSIONS_DIR, `${pid}.json`);

const isAlive = (pid) => {
  try {
    process.kill(pid, 0);
    return true;
  } catch (error) {
    return error.code === 'EPERM';
  }
};

export function saveSession(session) {
  mkdirSync(SESSIONS_DIR, { recursive: true });
  writeFileSync(fileOf(session.pid), JSON.stringify({ ...session, started: Date.now() }));
}

export const removeSession = (pid) => rmSync(fileOf(pid), { force: true });

/** The session of window `pid`, or without one the newest open window. */
export function findSession(pid) {
  let names = [];
  try {
    names = readdirSync(SESSIONS_DIR).filter((name) => name.endsWith('.json'));
  } catch (error) {
    if (error.code !== 'ENOENT') throw error;
  }
  const open = [];
  for (const name of names) {
    const id = Number(path.basename(name, '.json'));
    if (isAlive(id)) open.push(JSON.parse(readFileSync(path.join(SESSIONS_DIR, name), 'utf8')));
    else removeSession(id);
  }
  open.sort((a, b) => b.started - a.started);
  return (pid ? open.find((session) => session.pid === Number(pid)) : open[0]) ?? null;
}
