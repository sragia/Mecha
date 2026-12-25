import { existsSync } from 'node:fs';
import path from 'node:path';
import { ENGINE } from '../../src/paths.mjs';
import { folder } from '../helpers.mjs';

/**
 * Test options: skipped without an engine. `mecha setup` says what is missing. The limit only ends a hang: on slow or
 * busy processor cores one start of the client takes half a minute.
 */
export const needsEngine = { skip: existsSync(ENGINE) ? false : `no engine at ${ENGINE}`, timeout: 600_000 };

/** Own session folder, so these tests never find somebody's open `mecha dev` window. */
export async function isolated(t) {
  const { UI_DIR, API_MANIFEST } = await import('../../src/paths.mjs');
  // Silent, hidden and without the control window: nobody should hear or see the tests.
  return { WOW_SIM_NO_SOUND: '1', WOW_SIM_HIDDEN_WINDOW: '1', MECHA_PANEL: '/no/panel', MECHA_CACHE_DIR: path.join(folder(t), 'cache'), WOW_SIM_BLIZZARD_UI_PATH: UI_DIR, WOW_SIM_API_MANIFEST: API_MANIFEST };
}
