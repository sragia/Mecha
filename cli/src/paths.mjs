import { existsSync } from 'node:fs';
import { homedir } from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { cacheRoot, dataRoot, engineBinary, wowInstallCandidates } from './platform.mjs';

export const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '../..');
export const TARGET = { version: '12.2.0', build: '71601', interface: 120200 };
export const UI_COMMIT = 'a8c7d2407d7189ef471eba5a8b6057f14c15d174';
export const UI_REPO = 'https://github.com/Gethe/wow-ui-source.git';

const CLIENT = `${TARGET.version}.${TARGET.build}`;
export const CACHE = cacheRoot(process.platform, process.env, homedir());
const DATA = dataRoot(process.platform, process.env, homedir());

export const SESSIONS_DIR = path.join(CACHE, 'sessions');
export const WTF_DIR = path.join(CACHE, 'wtf');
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
export const ENGINE = process.env.MECHA_ENGINE || path.join(ROOT, 'engine/target/release', engineBinary(process.platform));

/** The macOS control window, built by mac/build.sh. */
export const PANEL_APP = process.env.MECHA_PANEL || path.join(ROOT, 'mac/build/Mecha.app');

/** The WoW install that supplies the art, or null. */
export const findWowInstall = () =>
  wowInstallCandidates(process.platform, process.env, homedir()).find((dir) => existsSync(path.join(dir, 'Data'))) ?? null;
