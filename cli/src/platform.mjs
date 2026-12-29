import path from 'node:path';

// Everything that depends on the operating system, as functions of (platform, env, home), so the
// rules for all three platforms are tested on any of them.

const pathFor = (platform) => (platform === 'win32' ? path.win32 : path.posix);

export function cacheRoot(platform, env, home) {
  const { join, resolve } = pathFor(platform);
  if (env.MECHA_CACHE_DIR) return resolve(env.MECHA_CACHE_DIR);
  if (platform === 'win32') return join(env.LOCALAPPDATA || join(home, 'AppData', 'Local'), 'mecha');
  if (platform === 'darwin') return join(home, 'Library', 'Caches', 'mecha');
  return join(env.XDG_CACHE_HOME || join(home, '.cache'), 'mecha');
}

/** For what people made themselves, which must survive when caches are cleaned up. */
export function dataRoot(platform, env, home) {
  const { join, resolve } = pathFor(platform);
  if (env.MECHA_DATA_DIR) return resolve(env.MECHA_DATA_DIR);
  if (env.MECHA_CACHE_DIR || platform === 'win32') return cacheRoot(platform, env, home);
  if (platform === 'darwin') return join(home, 'Library', 'Application Support', 'mecha');
  return join(env.XDG_DATA_HOME || join(home, '.local', 'share'), 'mecha');
}

export const engineBinary = (platform, client = null) => `wow-sim${client ? `-${client}` : ''}${platform === 'win32' ? '.exe' : ''}`;

/**
 * The engine: the one asked for, the one that came with a packed Mecha (tools/package.mjs), or the one built here.
 * `client` is null for the usual one; another client is built into a folder of its own, engine/target/<client>.
 */
export function enginePath(platform, env, root, exists, client = null) {
  if (env.MECHA_ENGINE) return env.MECHA_ENGINE;
  const { join } = pathFor(platform);
  const packed = join(root, 'bin', engineBinary(platform, client));
  return exists(packed) ? packed : join(root, 'engine', 'target', ...(client ? [client] : []), 'release', engineBinary(platform));
}

/** The app of the control window: the one asked for, the one that came with a packed Mecha, or the one built here. Linux has none. */
export function panelPath(platform, env, root, exists) {
  if (env.MECHA_PANEL) return env.MECHA_PANEL;
  const { join } = pathFor(platform);
  if (platform !== 'win32') return join(root, 'mac/build/Mecha.app');
  const packed = join(root, 'bin', 'Mecha.exe');
  return exists(packed) ? packed : join(root, 'windows', 'target', 'release', 'Mecha.exe');
}

/** Folder for private AddOns copies. On unix a short path keeps file names in Lua errors whole. */
export const stageParent = (platform, tmpdir) => (platform === 'win32' ? tmpdir : '/tmp');

/** Places to look for the game, best first. */
export function wowInstallCandidates(platform, env, home) {
  const { join } = pathFor(platform);
  const name = 'World of Warcraft';
  const found = env.WOW_INSTALL_PATH ? [env.WOW_INSTALL_PATH] : [];
  if (platform === 'darwin') found.push(`/Applications/${name}`, join(home, 'Applications', name));
  else if (platform === 'win32') {
    for (const key of ['ProgramFiles(x86)', 'ProgramFiles']) if (env[key]) found.push(join(env[key], name));
    for (const drive of 'CDEFGH') {
      for (const folder of ['Program Files (x86)', 'Program Files', '', 'Games', 'Battle.net', 'Blizzard']) {
        found.push(join(`${drive}:\\`, folder, name));
      }
    }
  } else {
    for (const prefix of ['Games/battlenet', '.wine', 'Games/world-of-warcraft']) {
      found.push(join(home, prefix, 'drive_c/Program Files (x86)', name));
    }
  }
  return [...new Set(found)];
}
