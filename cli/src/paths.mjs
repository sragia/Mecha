import { existsSync } from 'node:fs';
import { homedir } from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { CLIENTS, DEFAULT_CLIENT, chosenClient } from './clients.mjs';
import { cacheRoot, dataRoot, enginePath, panelPath, wowInstallCandidates } from './platform.mjs';

export const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '../..');
const asked = chosenClient(process.argv.slice(2), process.env);
/** The client of this program. cli/mecha.mjs refuses a name that does not exist, with a better message than an import could give. */
export const FIRST_CLIENT = Object.hasOwn(CLIENTS, asked) ? asked : DEFAULT_CLIENT;
export const UI_REPO = 'https://github.com/Gethe/wow-ui-source.git';

export const CACHE = cacheRoot(process.platform, process.env, homedir());
const DATA = dataRoot(process.platform, process.env, homedir());

export const SESSIONS_DIR = path.join(CACHE, 'sessions');
export const RECENTS_FILE = path.join(CACHE, 'recents.json');
export const SETTINGS_FILE = path.join(CACHE, 'settings.json');
export const WORKSPACES_DIR = path.join(DATA, 'workspaces');
export const DOWNLOADS_DIR = path.join(DATA, 'downloads');
export const GAME_APP = path.join(CACHE, 'Mecha Game.app');
export const MANIFEST_GENERATOR = path.join(ROOT, 'tools/gen-api-manifest.mjs');
export const MECHA_LUA = path.join(ROOT, 'lua/mecha.lua');
export const SCENARIOS_DIR = path.join(ROOT, 'lua/scenarios');
/** What the game window shows where the game has its world, unless another picture is chosen. */
export const DEFAULT_BACKGROUND = path.join(ROOT, 'assets/backgrounds/default.jpg');
export const CLI_LUA = path.join(ROOT, 'cli/lua');

/** Where the parts of a client are. Paths in the environment are meant for the client that this program was started for. */
export function clientPaths(name) {
  const { version, build } = CLIENTS[name];
  const own = name === DEFAULT_CLIENT ? null : name;
  const { MECHA_ENGINE, WOW_SIM_BLIZZARD_UI_PATH, WOW_SIM_API_MANIFEST, ...others } = process.env;
  const env = name === FIRST_CLIENT ? process.env : others;
  return {
    engine: enginePath(process.platform, env, ROOT, existsSync, own),
    ui: env.WOW_SIM_BLIZZARD_UI_PATH || path.join(CACHE, 'ui', `${version}.${build}`),
    manifest: env.WOW_SIM_API_MANIFEST || path.join(ROOT, 'api', `${version}.${build}.json`),
    wtf: path.join(CACHE, own ? `wtf-${own}` : 'wtf'),
  };
}

// What is simulated now. Whoever imports these sees the change that useClient() makes.
export let CLIENT_NAME, TARGET, ENGINE, UI_DIR, API_MANIFEST, WTF_DIR;

/** Simulates another client from now on. Only the control window does this, while no game is open. */
export function useClient(name) {
  CLIENT_NAME = name;
  TARGET = CLIENTS[name];
  ({ engine: ENGINE, ui: UI_DIR, manifest: API_MANIFEST, wtf: WTF_DIR } = clientPaths(name));
  // Programs that Mecha starts simulate the same client.
  if (name === DEFAULT_CLIENT) delete process.env.MECHA_CLIENT;
  else process.env.MECHA_CLIENT = name;
}
useClient(FIRST_CLIENT);

/** What is not there of a client that the game cannot start without. */
export function missingParts(name) {
  const { engine, ui } = clientPaths(name);
  const { spellData } = CLIENTS[name];
  return [
    !existsSync(engine) && 'engine',
    !existsSync(path.join(ui, 'Interface/AddOns')) && 'interface code',
    spellData && !existsSync(path.join(path.dirname(engine), spellData.file)) && 'spell data',
  ].filter(Boolean);
}

/** The app of the control window, built by mac/build.sh or from windows/. */
export const PANEL_APP = panelPath(process.platform, process.env, ROOT, existsSync);

/** The WoW install that supplies the art, or null. */
export const findWowInstall = () =>
  wowInstallCandidates(process.platform, process.env, homedir()).find((dir) => existsSync(path.join(dir, 'Data'))) ?? null;
