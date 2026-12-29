import { execFile } from 'node:child_process';
import { existsSync, mkdirSync, readFileSync, renameSync, rmSync } from 'node:fs';
import path from 'node:path';
import { promisify } from 'node:util';
import { EXIT } from '../errors.mjs';
import { findPanel } from '../panel.mjs';
import { API_MANIFEST, ENGINE, MANIFEST_GENERATOR, MECHA_LUA, PANEL_APP, ROOT, TARGET, UI_DIR, UI_REPO, findWowInstall } from '../paths.mjs';
import { green, json, print, red, yellow } from '../report.mjs';

const run = promisify(execFile);
const CLIENT = `${TARGET.version}.${TARGET.build}`;
const lastLine = (error) => (error.stderr || error.message).trim().split('\n').pop();

/** Fetches exactly the pinned commit, into a temporary folder first so a broken download is never used. */
async function fetchUi() {
  const partial = `${UI_DIR}.partial-${process.pid}`;
  // Windows: Blizzard's paths are long, and its line endings must stay as they are.
  const git = (...args) => run('git', ['-C', partial, '-c', 'core.longpaths=true', '-c', 'core.autocrlf=false', ...args], { maxBuffer: 1 << 26 });
  mkdirSync(partial, { recursive: true });
  try {
    await git('init', '--quiet');
    await git('fetch', '--quiet', '--depth', '1', UI_REPO, TARGET.uiCommit);
    await git('checkout', '--quiet', 'FETCH_HEAD');
    renameSync(partial, UI_DIR);
  } finally {
    rmSync(partial, { recursive: true, force: true });
  }
}

function checkEngine() {
  if (existsSync(ENGINE)) return { ok: true, detail: ENGINE };
  if (process.env.MECHA_ENGINE) return { ok: false, detail: `MECHA_ENGINE points to ${ENGINE}, which does not exist` };
  return { ok: false, detail: `not built. In ${path.join(ROOT, 'engine')} run: cargo build --release --bin wow-sim ${TARGET.buildFlags} (needs Rust, https://rustup.rs)` };
}

async function checkUi() {
  if (existsSync(path.join(UI_DIR, 'Interface/AddOns'))) {
    const version = path.join(UI_DIR, 'version.txt');
    const found = existsSync(version) ? readFileSync(version, 'utf8').trim() : null;
    if (found?.includes(TARGET.build)) return { ok: true, detail: UI_DIR };
    return { ok: false, detail: `${UI_DIR} is ${found ? `version ${found}` : 'without version.txt'}, not ${CLIENT}. Delete that folder and run mecha setup again` };
  }
  if (process.env.WOW_SIM_BLIZZARD_UI_PATH) return { ok: false, detail: `WOW_SIM_BLIZZARD_UI_PATH points to ${UI_DIR}, which has no Interface/AddOns` };
  if (existsSync(UI_DIR)) return { ok: false, detail: `${UI_DIR} has no Interface/AddOns. Delete that folder and run mecha setup again` };
  process.stderr.write(`Fetching the Blizzard UI source ${CLIENT} from ${UI_REPO} ...\n`);
  try {
    await fetchUi();
    return { ok: true, detail: `${UI_DIR} (fetched)` };
  } catch (error) {
    return { ok: false, detail: `could not fetch ${UI_REPO}: ${lastLine(error)}` };
  }
}

async function checkManifest() {
  if (existsSync(API_MANIFEST)) return { ok: true, detail: API_MANIFEST };
  if (!existsSync(MANIFEST_GENERATOR)) return { ok: false, detail: `${API_MANIFEST} and its generator ${MANIFEST_GENERATOR} are missing` };
  try {
    await run(process.execPath, [MANIFEST_GENERATOR, '--ui', UI_DIR, '--out', API_MANIFEST], { cwd: ROOT, maxBuffer: 1 << 26 });
  } catch (error) {
    return { ok: false, detail: `${MANIFEST_GENERATOR} failed: ${lastLine(error)}` };
  }
  return existsSync(API_MANIFEST) ? { ok: true, detail: `${API_MANIFEST} (generated)` } : { ok: false, detail: `${MANIFEST_GENERATOR} did not write ${API_MANIFEST}` };
}

/** The spells of a client whose engine reads them from a file. */
async function checkSpells() {
  const file = path.join(path.dirname(ENGINE), TARGET.spellData.file);
  if (existsSync(file)) return { ok: true, detail: file };
  const tool = path.join(path.dirname(ENGINE), process.platform === 'win32' ? 'wow-cli.exe' : 'wow-cli');
  if (!existsSync(tool)) return { ok: false, detail: `${file} is missing, and so is ${tool}, which downloads it. Build it like the engine, with --bin wow-cli` };
  process.stderr.write(`Fetching the spells of ${CLIENT} from Blizzard ...\n`);
  // Under another name first, so that a broken download is never used.
  const partial = `${file}.partial-${process.pid}`;
  mkdirSync(path.dirname(file), { recursive: true });
  try {
    await run(tool, [...TARGET.spellData.command, partial], { maxBuffer: 1 << 26 });
    renameSync(partial, file);
    return { ok: true, detail: `${file} (fetched)` };
  } catch (error) {
    rmSync(partial, { force: true });
    return { ok: false, detail: `could not fetch the spells: ${lastLine(error)}` };
  }
}

export async function setup(options) {
  const install = findWowInstall();
  const library = existsSync(MECHA_LUA);
  const items = [
    { name: 'engine', required: true, ...checkEngine() },
    ...(TARGET.spellData ? [{ name: 'spell data', required: true, ...(await checkSpells()) }] : []),
    { name: 'ui source', required: true, ...(await checkUi()) },
    { name: 'api manifest', required: false, ...(await checkManifest()) },
    { name: 'lua library', required: false, ok: library, detail: library ? MECHA_LUA : `${MECHA_LUA} is missing. Run: node ${path.join(ROOT, 'lua/bundle.mjs')}` },
    { name: 'wow install', required: false, ok: Boolean(install), detail: install ?? 'not found, so Blizzard art will be missing from windows and screenshots. Install WoW, or set WOW_INSTALL_PATH to its folder' },
  ];
  if (process.platform === 'darwin') {
    const panel = findPanel();
    items.push({ name: 'mac app', required: false, ok: Boolean(panel), detail: panel ? PANEL_APP : `not built, so \`mecha\` works in the terminal. Run: ${path.join(ROOT, 'mac/build.sh')} (needs Xcode 26)` });
  }
  if (process.platform === 'win32') {
    const panel = findPanel();
    items.push({ name: 'windows app', required: false, ok: Boolean(panel), detail: panel ?? `not built, so \`mecha\` shows its window with Edge. In ${path.join(ROOT, 'windows')} run: cargo build --release` });
  }
  if (options.json) json(items);
  else print(items.map(({ name, ok, required, detail }) => `${ok ? green('ok     ') : required ? red('missing') : yellow('missing')} ${name.padEnd(13)}${detail}`));
  return items.every(({ ok, required }) => ok || !required) ? EXIT.ok : EXIT.failed;
}
