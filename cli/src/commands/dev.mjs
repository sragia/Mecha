import { Backend } from '../backend.mjs';
import { EXIT } from '../errors.mjs';
import { findPanel, frontByMessage, startPanel, wrapEngine } from '../panel.mjs';
import { dim, print, red, yellow } from '../report.mjs';
import { openWebPanel } from '../webpanel.mjs';

const PANEL_EXIT_MS = 2000;

/**
 * `mecha dev`: opens the game window and the control window next to it.
 * With a control window, closing the game window keeps the session, so it can be opened again from
 * there; closing the control window ends both. Without one, closing the game window ends the command.
 */
export async function dev(options) {
  const program = options['no-panel'] ? null : findPanel();
  const web = !options['no-panel'] && !program && usesWebPanel();
  const backend = new Backend({ say: print, program: program ? () => wrapEngine() : undefined, bare: Boolean(program || web), ...(program && frontByMessage()) });
  const stopped = new Promise((resolve) => {
    for (const signal of ['SIGINT', 'SIGTERM', 'SIGHUP']) process.once(signal, () => resolve(EXIT.ok));
  });
  let panel = null;
  const noPanel = { gone: new Promise(() => {}) };
  try {
    const opened = options.picked ? backend.openPaths(options.paths) : backend.open(options);
    opened.catch(() => {});
    if (program && backend.session) panel = openPanel(program, backend);
    if (web && backend.session) panel = await openWebPanel(backend);
    const failed = opened.then(() => new Promise(() => {}), (error) => {
      if (!panel?.alive) throw error;
      print(`${red('error')} ${error.message}`); // the control window shows it and can try again
      return new Promise(() => {});
    });
    opened.then(() => print(dim(`Watching for changes. Ctrl+C closes ${panel?.alive ? 'both windows' : 'the window'}.`)), () => {});
    const closed = backend.gameClosed.then((code) => (panel?.alive ? new Promise(() => {}) : code));
    const quit = (panel ?? noPanel).gone.then((asked) => {
      if (asked) return EXIT.ok;
      print(yellow('The control window ended unexpectedly. The game window stays open; Ctrl+C closes it.'));
      const open = backend.session && !['closed', 'crashed', 'failed'].includes(backend.session.phase);
      return open ? new Promise((resolve) => backend.gameClosed.then(resolve)) : EXIT.ok;
    });
    return await Promise.race([stopped, closed, failed, quit, backend.ended.then(() => EXIT.ok)]);
  } finally {
    await backend.quit();
    await panel?.end();
  }
}

/** Windows without the app from windows/ shows the window in Edge. `MECHA_PANEL=web` chooses the same everywhere. */
export const usesWebPanel = (platform = process.platform, env = process.env) => env.MECHA_PANEL === 'web' || platform === 'win32';

/** The control window first, with the addons to open, if any, and a list to choose from otherwise. */
export async function webWindow(folders) {
  const backend = new Backend({ say: print, bare: true });
  for (const signal of ['SIGINT', 'SIGTERM', 'SIGHUP']) process.once(signal, () => backend.quit());
  const panel = await openWebPanel(backend);
  print(dim('Mecha is open. Closing its window, or Ctrl+C here, ends it.'));
  if (folders.length) backend.openPaths(folders).catch((error) => print(`${red('error')} ${error.message}`));
  await Promise.race([panel.gone, backend.ended]);
  await backend.quit();
  await panel.end();
  return EXIT.ok;
}

function openPanel(program, backend) {
  const child = startPanel(program);
  const panel = { alive: true };
  child.on('error', () => {});
  child.stdin.on('error', () => {});
  const exited = new Promise((resolve) => child.on('close', resolve));
  panel.gone = backend.attach(child.stdout, child.stdin).then((asked) => {
    panel.alive = false;
    return asked;
  });
  /** The window closes itself after "bye". */
  panel.end = async () => {
    child.stdin.end();
    const timer = setTimeout(() => child.kill('SIGKILL'), PANEL_EXIT_MS);
    await exited;
    clearTimeout(timer);
  };
  return panel;
}
