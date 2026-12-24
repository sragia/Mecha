#!/usr/bin/env node
// Builds lua/mecha.lua. The client can only be handed one file, and Lua inside it cannot read others.
// `--check` exits 1 when the bundle is out of date.
import { readFileSync, readdirSync, writeFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const root = dirname(fileURLToPath(import.meta.url));

export function bundle() {
  const parts = [readFileSync(join(root, 'src/header.lua'), 'utf8')];
  for (const dir of ['src', 'scenarios']) {
    for (const file of readdirSync(join(root, dir)).filter((f) => f.endsWith('.lua') && f !== 'header.lua').sort()) {
      parts.push(`\ndo -- ${dir}/${file}\n${readFileSync(join(root, dir, file), 'utf8').trimEnd()}\nend\n`);
    }
  }
  return parts.join('');
}

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  const out = join(root, 'mecha.lua');
  const text = bundle();
  if (process.argv.includes('--check')) {
    let current = '';
    try { current = readFileSync(out, 'utf8'); } catch {}
    if (current !== text) {
      console.error('lua/mecha.lua is out of date: run node lua/bundle.mjs');
      process.exit(1);
    }
  } else {
    writeFileSync(out, text);
  }
}
