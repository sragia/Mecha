#!/usr/bin/env node
// Prints the commands that check the changed files, and nothing else, so that nobody runs every suite after a small change.
//
//   node tools/affected-tests.mjs                 the changes that are not committed
//   node tools/affected-tests.mjs --base main     everything since the branch left main
//   node tools/affected-tests.mjs file...         these files
//   node tools/affected-tests.mjs --json
//
// It goes by the paths and names of files, so it can miss a test. Add one that you know of; run whole suites before a release
// and after a merge with wow-ui-sim.
import { execFileSync } from 'node:child_process';
import { readdirSync } from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const MAX_MODULES = 12;
const CARGO = 'cargo test --features tools,retail-12-2-0';

/** Paths in engine/ and vendor/rilua/, and the files of tests/conformance that ask about them. */
const CONFORMANCE = [
  [/secret|taint|security|vendor\/rilua/, ['01-', '03-', '04-', '05-', '06-', '07-']],
  [/lockdown|protected|secure/, ['02-', '03-']],
  [/scenario|encounter|challenge/, ['08-']],
  [/strata|layer/, ['09-']],
  [/font|glyph|tooltip_measure/, ['10-', '30-']],
  [/texture|atlas|tiling/, ['11-', '23-']],
  [/damage_meter/, ['12-']],
  [/cooldown/, ['13-', '15-']],
  [/cast|combat_verbs/, ['14-']],
  [/spell|charge|recovery/, ['15-']],
  [/globals\/(register|stubs|real)|env_init|frame_metatable/, ['16-', '17-', '24-']],
  [/anchor|layout|geometry|bounds/, ['18-']],
  [/text|markup|hyperlink|link/, ['19-', '30-']],
  [/drag/, ['20-']],
  [/container|inventory|cursor|item_drop/, ['21-']],
  [/mouse|keybind|key_dispatch|propagation/, ['22-']],
  [/xml|loader/, ['23-', '24-']],
  [/edit_?box/, ['25-', '26-']],
  [/scroll/, ['27-']],
  [/button/, ['28-']],
  [/simple_html/, ['29-']],
];
const DRAWS = /engine\/(src\/(render|texture|layout)|crates\/sim-(render|gui)\/)/;
/** Names of folders and files that say nothing about what is in them. */
const PLAIN = new Set(['mod', 'lib', 'main', 'runtime', 'state', 'helpers', 'shared', 'data', 'types', 'globals', 'methods', 'tests']);

/** The commands for `files`, paths from the root of the repository. `modules` are the names in engine/tests/. */
export function commandsFor(files, modules) {
  const cli = files.filter((file) => /^(cli|panel|lua|docs\/CONTROL-PROTOCOL|package\.json)/.test(file));
  const engine = files.filter((file) => /^(engine\/(src|crates|build|Cargo)|vendor\/rilua\/)/.test(file));
  const commands = [];

  const own = cli.filter((file) => /^cli\/test\/[^/]+\.test\.mjs$/.test(file));
  if (cli.length) commands.push(own.length === cli.length ? `node --test ${own.join(' ')}` : 'npm run test:cli');
  if (files.some((file) => file.startsWith('lua/'))) commands.push('node lua/bundle.mjs --check');
  const tools = files.map((file) => /^tools\/([^/]+?)(\.test)?\.mjs$/.exec(file)?.[1]).filter(Boolean);
  const tested = [...new Set(tools)].filter((name) => modules.tools.includes(name));
  if (tested.length) commands.push(`node --test ${tested.map((name) => `tools/${name}.test.mjs`).join(' ')}`);

  const integration = new Set(files.map((file) => /^engine\/tests\/([^/]+?)(\.rs|\/)/.exec(file)?.[1]).filter((name) => modules.rust.includes(name)));
  const unit = new Set();
  for (const file of engine.filter((name) => name.endsWith('.rs') && !/\/data\//.test(name))) {
    const names = file.replace(/\.rs$/, '').split('/').slice(1).filter((name) => !PLAIN.has(name));
    const name = names.at(-1);
    if (!name) continue;
    if (/^engine\/src\//.test(file)) unit.add(name);
    const word = name.replace(/^c_/, '');
    for (const module of modules.rust) if (word.length > 3 && (module === name || module.startsWith(word))) integration.add(module);
  }
  const filters = [...integration].sort();
  if (filters.length) {
    commands.push(`${CARGO} -p sim-gui --test integration -- --test-threads 3 ${filters.slice(0, MAX_MODULES).map((name) => `${name}::`).join(' ')}`);
    if (filters.length > MAX_MODULES) commands.push(`# also match, choose from them: ${filters.slice(MAX_MODULES).join(' ')}`);
  }
  if (unit.size) commands.push(`${CARGO} -p wow-ui-sim-core --lib -- --test-threads 3 ${[...unit].sort().slice(0, MAX_MODULES).join(' ')}`);
  if (files.some((file) => file.startsWith('vendor/rilua/'))) commands.push('cargo test --manifest-path vendor/rilua/Cargo.toml');

  const checks = new Set(files.map((file) => /^tests\/conformance\/MechaConformance\/tests\/(\d+-)/.exec(file)?.[1]).filter(Boolean));
  for (const file of engine) for (const [pattern, names] of CONFORMANCE) if (pattern.test(file)) names.forEach((name) => checks.add(name));
  if (checks.size) commands.push(`node tests/run-conformance.mjs --failures ${[...checks].sort().join(' ')}`);
  if (files.some((file) => DRAWS.test(file) || file.startsWith('tests/render/'))) commands.push('node tests/run-render.mjs --failures');
  return commands;
}

function changedFiles(base) {
  const git = (...args) => execFileSync('git', args, { cwd: ROOT, encoding: 'utf8', maxBuffer: 1 << 28 }).split('\n').filter(Boolean);
  const from = base ? git('merge-base', base, 'HEAD')[0] : 'HEAD';
  return [...new Set([...git('diff', '--name-only', from), ...git('ls-files', '--others', '--exclude-standard')])];
}

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  const args = process.argv.slice(2);
  const json = args.includes('--json');
  const at = args.indexOf('--base');
  const base = at < 0 ? null : args[at + 1];
  if (at >= 0 && !base) {
    console.error('--base needs a branch or commit');
    process.exit(2);
  }
  const named = args.filter((arg, index) => !arg.startsWith('--') && (at < 0 || index !== at + 1));
  const files = named.length ? named.map((file) => path.relative(ROOT, path.resolve(file)).replaceAll('\\', '/')) : changedFiles(base);
  const modules = {
    // Each file of the folder is a module of the one test program (engine/tests/integration.rs).
    rust: readdirSync(path.join(ROOT, 'engine/tests')).filter((name) => name.endsWith('.rs') && name !== 'integration.rs').map((name) => name.slice(0, -3)),
    tools: readdirSync(path.join(ROOT, 'tools')).filter((name) => name.endsWith('.test.mjs')).map((name) => name.replace('.test.mjs', '')),
  };
  const commands = commandsFor(files, modules);
  if (json) console.log(JSON.stringify({ files, commands }, null, 2));
  else console.log(commands.join('\n') || '# no test belongs to these files');
}
