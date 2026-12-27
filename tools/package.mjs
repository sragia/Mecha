#!/usr/bin/env node
// Packs Mecha and a built engine into one folder that runs without Rust and without this repository. It needs Node.js 22 or newer.
//
//   node tools/package.mjs <wow-sim binary> <new folder> [Mecha.exe]
import { chmodSync, cpSync, existsSync, mkdirSync, writeFileSync } from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { engineBinary } from '../cli/src/platform.mjs';

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const FOLDERS = ['api', 'assets', 'cli', 'docs', 'lua', 'panel'];
const FILES = ['AGENTS.md', 'README.md', 'package.json'];
/** Addons of the engine itself. It looks for them next to its binary. */
const ENGINE_ADDONS = ['Admin', 'SimCommands', 'TestFramework'];

/** Puts everything into `target`, which must not exist yet, and returns it. `app` is the Windows app, built from windows/. */
export function pack(engine, target, platform = process.platform, app = null) {
  if (!existsSync(engine)) throw new Error(`no engine at ${engine}`);
  if (existsSync(target)) throw new Error(`${target} exists already`);
  const copy = (from, to = from) => cpSync(path.join(ROOT, from), path.join(target, to), { recursive: true });
  mkdirSync(path.join(target, 'bin'), { recursive: true });
  for (const name of [...FOLDERS, ...FILES]) copy(name);
  for (const name of ENGINE_ADDONS) copy(`engine/Interface/AddOns/${name}`, `bin/Interface/AddOns/${name}`);
  copy('engine/LICENSE', 'licences/wow-ui-sim GPL-3.0.txt');
  copy('vendor/rilua/LICENSE-MIT', 'licences/rilua MIT.txt');
  copy('vendor/rilua/LICENSE-APACHE', 'licences/rilua Apache-2.0.txt');
  const binary = path.join(target, 'bin', engineBinary(platform));
  cpSync(engine, binary);
  if (platform === 'win32') {
    if (app) cpSync(app, path.join(target, 'bin', 'Mecha.exe'));
    writeFileSync(path.join(target, 'mecha.cmd'), '@node "%~dp0cli\\mecha.mjs" %*\r\n');
  } else {
    const script = path.join(target, 'mecha');
    writeFileSync(script, '#!/bin/sh\nexec node "$(dirname "$(readlink -f "$0")")/cli/mecha.mjs" "$@"\n');
    chmodSync(script, 0o755);
    chmodSync(binary, 0o755);
  }
  return target;
}

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  const [engine, target, app] = process.argv.slice(2);
  if (!target) {
    console.error('usage: node tools/package.mjs <wow-sim binary> <new folder> [Mecha.exe]');
    process.exit(2);
  }
  console.log(pack(path.resolve(engine), path.resolve(target), process.platform, app && path.resolve(app)));
}
