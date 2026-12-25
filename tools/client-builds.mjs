#!/usr/bin/env node
// Says which builds of the game are newer than the one that Mecha simulates.
//
//   node tools/client-builds.mjs            prints them, one a line: 12.2.0.71700 ptr2
//   node tools/client-builds.mjs --issues   also opens an issue for each, once; needs the GitHub command line
import { execFileSync } from 'node:child_process';
import { fileURLToPath } from 'node:url';
import { TARGET, UI_REPO } from '../cli/src/paths.mjs';

/** The branches that hold the interface code of the current game, by the client that Blizzard ships it with. */
const BRANCHES = { live: 'the live game', ptr: 'the public test realm', ptr2: 'the second test realm', beta: 'the beta' };

const numbers = (version) => version.split('.').map(Number);

/** Whether build `a` is later than `b`: a later patch, or a later build of the same patch. */
export function isLater(a, b) {
  const [left, right] = [numbers(a), numbers(b)];
  const at = left.findIndex((part, index) => part !== right[index]);
  return at >= 0 && left[at] > right[at];
}

async function versionOf(branch) {
  const url = `${UI_REPO.replace('github.com', 'raw.githubusercontent.com').replace(/\.git$/, '')}/${branch}/version.txt`;
  const answer = await fetch(url, { headers: { 'User-Agent': 'Mecha' } });
  return answer.ok ? (await answer.text()).trim() : null;
}

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  const target = `${TARGET.version}.${TARGET.build}`;
  for (const [branch, client] of Object.entries(BRANCHES)) {
    const version = await versionOf(branch);
    if (!version || !/^\d+(\.\d+){3}$/.test(version) || !isLater(version, target)) continue;
    console.log(`${version} ${branch}`);
    if (!process.argv.includes('--issues')) continue;
    const gh = (...args) => execFileSync('gh', args, { encoding: 'utf8' }).trim();
    const title = `The game is at ${version}`;
    if (gh('issue', 'list', '--state', 'all', '--search', `"${version}" in:title`, '--json', 'title', '--jq', '.[].title').split('\n').includes(title)) continue;
    const body = `Blizzard's interface code of ${client} is at ${version} now, and Mecha simulates ${target}.\n\n${UI_REPO.replace(/\.git$/, '')}/tree/${branch}`;
    console.log(gh('issue', 'create', '--title', title, '--body', body));
  }
}
