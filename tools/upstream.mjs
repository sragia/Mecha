#!/usr/bin/env node
// Brings what is new in wow-ui-sim and its Lua machine into engine/ and vendor/rilua/, as one commit on a branch of its own.
//
//   node tools/upstream.mjs                                     says what is new
//   node tools/upstream.mjs --branch upstream [--summary f.md]  makes the branch from HEAD, and a text for its pull request
//
// The file UPSTREAM in each of the two folders names the commit that was merged last. Git does the merge. Where both sides changed
// the same lines it leaves conflict marks, for somebody to decide. Nothing in the working tree is touched.
import { execFileSync, spawnSync } from 'node:child_process';
import { appendFileSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

export const SOURCES = [
  { name: 'wow-ui-sim', folder: 'engine', url: 'https://github.com/Osso/wow-ui-sim', branch: 'master' },
  // wow-ui-sim says in its Cargo.toml which revision it uses. That is often on a branch of its own.
  { name: 'rilua', folder: 'vendor/rilua', url: 'https://github.com/Osso/rilua', pinnedBy: 'wow-ui-sim' },
];
const MAX_LISTED = 200;

/** Merges each source into its folder of the repository `root`. Returns `[{ name, base, tip, commits, conflicts, tree }]`. */
export function mergeSources(root, sources) {
  const git = gitIn(root);
  const tips = {};
  const fetch = (url, what) => {
    git('fetch', '--quiet', '--no-tags', url, what);
    return git('rev-parse', 'FETCH_HEAD').trim();
  };
  return sources.map((source) => {
    const base = git('show', `HEAD:${source.folder}/UPSTREAM`).trim();
    const tip = fetch(source.url, source.pinnedBy ? pinnedRevision(git('show', `${tips[source.pinnedBy]}:Cargo.toml`), source.name) : source.branch);
    tips[source.name] = tip;
    if (tip !== base) fetch(source.url, base);
    const commits = git('log', '--no-merges', '--format=%h %s', `${base}..${tip}`).split('\n').filter(Boolean);
    const date = git('show', '--no-patch', '--format=%cs', tip).trim();
    const merged = { ...source, base, tip, date, commits, conflicts: [], tree: null };
    if (tip === base) return merged;
    // Our folder as a commit that comes after the last merge, so that Git finds the common ancestor.
    const ours = git('commit-tree', `HEAD:${source.folder}`, '-p', base, '-m', `Mecha's ${source.folder}`).trim();
    const run = spawnSync('git', ['merge-tree', '--write-tree', '--name-only', '--no-messages', ours, tip], { cwd: root, encoding: 'utf8', maxBuffer: 1 << 28 });
    if (run.status !== 0 && run.status !== 1) throw new Error(run.stderr || `git merge-tree ended with ${run.status}`);
    const [tree, ...conflicts] = run.stdout.split('\n').filter(Boolean);
    return { ...merged, tree, conflicts: conflicts.map((file) => `${source.folder}/${file}`) };
  });
}

/** The revision of a library that a Cargo.toml asks for. */
export function pinnedRevision(manifest, name) {
  const line = manifest.split('\n').find((text) => new RegExp(`^${name}\\s*=`).test(text));
  const revision = /\brev\s*=\s*"([0-9a-f]{40})"/.exec(line ?? '')?.[1];
  if (!revision) throw new Error(`Cargo.toml names no revision of ${name}: ${line ?? 'it is not in there'}`);
  return revision;
}

/** Commits the merged folders on `branch`, on top of HEAD. */
export function commitTo(root, branch, merges) {
  const folder = mkdtempSync(path.join(tmpdir(), 'mecha-upstream-'));
  const git = gitIn(root, { GIT_INDEX_FILE: path.join(folder, 'index') });
  try {
    git('read-tree', 'HEAD');
    for (const { folder: into, tree, tip } of merges) {
      if (!tree) continue;
      git('rm', '-r', '-q', '-f', '--cached', into);
      git('read-tree', `--prefix=${into}/`, tree);
      const file = execFileSync('git', ['hash-object', '-w', '--stdin'], { cwd: root, input: `${tip}\n`, encoding: 'utf8' }).trim();
      git('update-index', '--add', '--cacheinfo', `100644,${file},${into}/UPSTREAM`);
    }
    const title = `Merge ${merges.filter(({ tree }) => tree).map(({ name, tip }) => `${name} ${tip.slice(0, 9)}`).join(' and ')}`;
    const commit = git('commit-tree', git('write-tree').trim(), '-p', 'HEAD', '-m', title).trim();
    git('update-ref', `refs/heads/${branch}`, commit);
    return commit;
  } finally {
    rmSync(folder, { recursive: true, force: true });
  }
}

/** The text of the pull request. */
export function describe(merges) {
  const parts = [];
  for (const { name, url, base, tip, date, commits, conflicts } of merges) {
    if (tip === base) continue;
    parts.push(`### ${name}: ${commits.length} commits up to ${date}`, `[${base.slice(0, 9)} to ${tip.slice(0, 9)}](${url}/compare/${base}...${tip})`);
    parts.push(conflicts.length
      ? `**${conflicts.length} files have conflict marks**, because Mecha and ${name} changed the same places:\n\n${conflicts.map((file) => `- \`${file}\``).join('\n')}`
      : 'It merged without conflicts.');
    const rest = commits.length - MAX_LISTED;
    parts.push(`<details><summary>Commits</summary>\n\n${commits.slice(0, MAX_LISTED).map((line) => `- ${line.replace(/([<>@#])/g, '\\$1')}`).join('\n')}${rest > 0 ? `\n- and ${rest} more` : ''}\n\n</details>`);
  }
  return `${parts.join('\n\n')}\n`;
}

function gitIn(root, extra = {}) {
  const who = { GIT_AUTHOR_NAME: 'github-actions[bot]', GIT_AUTHOR_EMAIL: '41898282+github-actions[bot]@users.noreply.github.com' };
  const env = { ...process.env, ...who, GIT_COMMITTER_NAME: who.GIT_AUTHOR_NAME, GIT_COMMITTER_EMAIL: who.GIT_AUTHOR_EMAIL, ...extra };
  return (...args) => execFileSync('git', args, { cwd: root, env, encoding: 'utf8', maxBuffer: 1 << 28, stdio: ['ignore', 'pipe', 'inherit'] });
}

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  const option = (name) => (process.argv.includes(name) ? process.argv[process.argv.indexOf(name) + 1] : null);
  const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
  const merges = mergeSources(root, SOURCES);
  const commits = merges.reduce((sum, merge) => sum + merge.commits.length, 0);
  const conflicts = merges.reduce((sum, merge) => sum + merge.conflicts.length, 0);
  const branch = option('--branch');
  if (branch && commits) commitTo(root, branch, merges);
  if (option('--summary')) writeFileSync(option('--summary'), describe(merges));
  if (process.env.GITHUB_OUTPUT) appendFileSync(process.env.GITHUB_OUTPUT, `commits=${commits}\nconflicts=${conflicts}\n`);
  for (const merge of merges) console.log(`${merge.name}: ${merge.commits.length} new commits, ${merge.conflicts.length} files with conflicts`);
}
