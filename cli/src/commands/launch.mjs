import { spawn } from 'node:child_process';
import path from 'node:path';
import { loadConfig } from '../config.mjs';
import { addonsMeantBy } from '../discover.mjs';
import { CliError, EXIT } from '../errors.mjs';
import { findPanel } from '../panel.mjs';
import { PANEL_APP, ROOT, WORKSPACES_DIR } from '../paths.mjs';
import { pickAddon } from '../picker.mjs';
import { dim, print } from '../report.mjs';
import { Workspaces } from '../workspaces.mjs';
import { dev, usesWebPanel, webWindow } from './dev.mjs';

/** The folders to open: those given, else what the current folder is or contains, else none. */
export function foldersToOpen(paths, cwd = process.cwd(), workspaces = new Workspaces(WORKSPACES_DIR)) {
  if (paths.length) {
    return paths.flatMap((item) => {
      if (workspaces.at(item)) return [item];
      const addons = addonsMeantBy(path.resolve(cwd, item));
      if (!addons.length) throw new CliError(`${path.resolve(cwd, item)} is not an addon folder, and it is not clear which addon in it is meant.`);
      return addons.map(({ dir }) => dir);
    });
  }
  return loadConfig(cwd).addons ?? addonsMeantBy(cwd).map(({ dir }) => dir);
}

/** The arguments of macOS `open`: it starts the app, or brings the one that runs to the front. */
export function openArguments(app, folders, env = process.env) {
  // The app does not inherit this terminal's variables.
  const own = Object.entries(env).filter(([name]) => /^(MECHA|WOW)_/.test(name)).flatMap(([name, value]) => ['--env', `${name}=${value}`]);
  return ['-a', app, ...own, ...folders];
}

/** Starts the Windows app, which gives the folders to the one that already runs. */
async function startApp(program, folders) {
  const child = spawn(program, folders, { stdio: 'ignore', detached: true, env: { ...process.env, MECHA_NODE: process.execPath } });
  await new Promise((resolve, reject) => {
    child.once('spawn', resolve);
    child.once('error', (error) => reject(new CliError(`Cannot open ${program}: ${error.message}`, EXIT.failed)));
  });
  child.unref();
  return EXIT.ok;
}

/**
 * Plain `mecha`, with or without a folder: the app on macOS and Windows, which leaves the terminal
 * free. Where it is not built, the same window from this terminal on Windows. Elsewhere a question in the terminal, then the game.
 */
export async function launch(paths) {
  let folders = foldersToOpen(paths);
  const program = findPanel();
  if (program && process.platform === 'win32') return startApp(program, folders);
  if (program) {
    const child = spawn('/usr/bin/open', openArguments(PANEL_APP, folders), { stdio: ['ignore', 'ignore', 'pipe'] });
    let problem = '';
    child.stderr.on('data', (chunk) => (problem += chunk));
    const code = await new Promise((resolve) => child.on('close', resolve));
    if (code) throw new CliError(`Cannot open ${PANEL_APP}: ${problem.trim()}`, EXIT.failed);
    return EXIT.ok;
  }
  if (usesWebPanel()) return webWindow(folders);
  if (process.platform === 'darwin') print(dim(`The Mecha app is not built, so this terminal is used. To build it: ${path.join(ROOT, 'mac/build.sh')}`));
  if (!folders.length) folders = await pickAddon();
  return folders ? dev({ paths: folders, picked: true }) : EXIT.ok;
}
