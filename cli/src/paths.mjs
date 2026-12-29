import { existsSync } from 'node:fs';
import { homedir } from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { CLIENTS, DEFAULT_CLIENT, chosenClient } from './clients.mjs';
import { cacheRoot, dataRoot, enginePath, panelPath, wowInstallCandidates } from './platform.mjs';

export const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '../..');
const asked = chosenClient(process.argv.slice(2), process.env);
/** cli/mecha.mjs refuses a name that does not exist, with a better message than an import could give. */
export const CLIENT_NAME = Object.hasOwn(CLIENTS, asked) ? asked : DEFAULT_CLIENT;
export const TARGET = CLIENTS[CLIENT_NAME];
// Programs that Mecha starts, such as the backend of the control window, simulate the same client.
if (CLIENT_NAME !== DEFAULT_CLIENT) process.env.MECHA_CLIENT = CLIENT_NAME;
export const UI_REPO = 'https://github.com/Gethe/wow-ui-source.git';

const CLIENT = `${TARGET.version}.${TARGET.build}`;
export const CACHE = cacheRoot(process.platform, process.env, homedir());
const DATA = dataRoot(process.platform, process.env, homedir());

export const SESSIONS_DIR = path.join(CACHE, 'sessions');
export const WTF_DIR = path.join(CACHE, CLIENT_NAME === DEFAULT_CLIENT ? 'wtf' : `wtf-${CLIENT_NAME}`);
export const RECENTS_FILE = path.join(CACHE, 'recents.json');
export const SETTINGS_FILE = path.join(CACHE, 'settings.json');
export const WORKSPACES_DIR = path.join(DATA, 'workspaces');
export const DOWNLOADS_DIR = path.join(DATA, 'downloads');
export const GAME_APP = path.join(CACHE, 'Mecha Game.app');
export const UI_DIR = process.env.WOW_SIM_BLIZZARD_UI_PATH || path.join(CACHE, 'ui', CLIENT);
export const API_MANIFEST = process.env.WOW_SIM_API_MANIFEST || path.join(ROOT, 'api', `${CLIENT}.json`);
export const MANIFEST_GENERATOR = path.join(ROOT, 'tools/gen-api-manifest.mjs');
export const MECHA_LUA = path.join(ROOT, 'lua/mecha.lua');
export const SCENARIOS_DIR = path.join(ROOT, 'lua/scenarios');
/** What the game window shows where the game has its world, unless another picture is chosen. */
export const DEFAULT_BACKGROUND = path.join(ROOT, 'assets/backgrounds/default.jpg');
export const CLI_LUA = path.join(ROOT, 'cli/lua');
export const ENGINE = enginePath(process.platform, process.env, ROOT, existsSync, CLIENT_NAME === DEFAULT_CLIENT ? null : CLIENT_NAME);

/** The app of the control window, built by mac/build.sh or from windows/. */
export const PANEL_APP = panelPath(process.platform, process.env, ROOT, existsSync);

/** The WoW install that supplies the art, or null. */
export const findWowInstall = () =>
  wowInstallCandidates(process.platform, process.env, homedir()).find((dir) => existsSync(path.join(dir, 'Data'))) ?? null;
