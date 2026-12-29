import { existsSync, readFileSync } from 'node:fs';
import { homedir } from 'node:os';
import path from 'node:path';
import { discoverAddons } from './addons.mjs';
import { listEvents } from './api.mjs';
import { CLIENTS } from './clients.mjs';
import { loadConfig, resolveAddons, withConfig } from './config.mjs';
import { DevSession } from './devsession.mjs';
import { findEditors, openInEditor } from './editor.mjs';
import { addonsMeantBy, findInstalled, knownAddons } from './discover.mjs';
import { Downloads, isDownload } from './downloads.mjs';
import { CliError } from './errors.mjs';
import { gameMenu, menuCommand } from './gamemenu.mjs';
import { checkLive } from './livestate.mjs';
import {
  CLIENT_NAME, DEFAULT_BACKGROUND, DOWNLOADS_DIR, FIRST_CLIENT, RECENTS_FILE, SETTINGS_FILE, TARGET, WORKSPACES_DIR, missingParts, useClient,
} from './paths.mjs';
import { Recents, sameSet, withClient } from './recents.mjs';
import { findWtfFolders, listWtf } from './savedvars.mjs';
import { readStore, writeStore } from './store.mjs';
import { chooseFolder, chooseImage, showOptionsWindow } from './webpanel.mjs';
import { Workspaces } from './workspaces.mjs';

// The control protocol, version 1: docs/CONTROL-PROTOCOL.md describes every message.
// One JSON object per line in both directions. This file does not know what kind of window is on
// the other side, nor who started whom.

export const PROTOCOL = 1;
const FLUSH_MS = 40;
const KEPT_CONSOLE = 500;
const PROGRESS_MS = 100;
/** Lines shown before and after the one with a problem. */
const AROUND = 2;

const need = (value, type, name) => {
  if (typeof value !== type) throw new CliError(`"${name}" must be a ${type}.`);
  return value;
};
const optional = (value, type, name) => (value === undefined || value === null ? value : need(value, type, name));
const needPaths = (paths) => {
  if (!Array.isArray(paths) || !paths.length || !paths.every((item) => typeof item === 'string')) throw new CliError('"paths" must be a list of folders.');
  return paths;
};
/** What is remembered of a session, besides its addons. */
const CHOICES = ['client', 'specs', 'scenario', 'class', 'spec', 'race', 'size'];

export class Backend {
  /**
   * `ui.say(lines)` gets text for a terminal. `program` replaces the engine binary; `createSession`
   * and `openFile` are replaced by tests.
   */
  constructor({
    say = () => {}, program, bare = Boolean(program), recents = new Recents(RECENTS_FILE), workspaces = new Workspaces(WORKSPACES_DIR), downloads = new Downloads(DOWNLOADS_DIR),
    settingsFile = SETTINGS_FILE,
    createSession = (...args) => new DevSession(...args), openFile = openInEditor, showOptions = showOptionsWindow,
    missing = missingParts,
  } = {}) {
    Object.assign(this, { say, program, bare, recents, workspaces, downloads, settingsFile, createSession, openFile, showOptions, missing });
    this.console = [];
    this.session = null;
    this.workspace = null; // the id of the one that is open
    this.client = null;
    this.ended = new Promise((resolve) => (this.end = resolve));
    this.gameClosed = new Promise((resolve) => (this.onGameClosed = resolve));
  }

  // The session ------------------------------------------------------------------------------------

  /** Opens addons with options as the command line gives them. Replaces the open session. */
  async open({ client = FIRST_CLIENT, ...given }) {
    if (!Object.hasOwn(CLIENTS, client)) throw new CliError(`Mecha does not simulate "${client}".`);
    const options = { ...given, client };
    const before = CLIENT_NAME;
    const missing = client === before ? [] : this.missing(client); // the engine that is in use has better messages of its own
    if (missing.length) throw new CliError(`${CLIENTS[client].label} is not set up: its ${missing.join(' and ')} ${missing.length > 1 ? 'are' : 'is'} missing. Run: mecha setup --client ${client}`);
    // The client decides which .toc counts, so it changes first. The session that ends does not need it any more.
    useClient(client);
    let resolved;
    try {
      resolved = resolveAddons(options, { find: findInstalled });
    } catch (error) {
      useClient(before);
      throw error;
    }
    const { addons, dependencies } = resolved;
    if (this.session) await this.close(); // without one, the session exists before the first await
    if (this.quitting) return;
    this.workspace = options.workspace ?? null;
    this.console = [];
    this.lastProblems = null;
    const sound = this.savedSound();
    this.session = this.createSession({ ...options, 'no-sound': options['no-sound'] || sound.muted, volume: sound.volume, background: this.backgroundFile(), program: this.program, bare: this.bare }, addons, dependencies, {
      say: this.say,
      changed: () => this.changed(),
      log: (entry) => this.log(entry),
      closed: (code) => this.onGameClosed(code),
      showOptions: () => COMMANDS.showOptions(this),
      menuChanged: (choice) => this.menuChanged(choice),
    });
    this.remember();
    this.changed();
    await this.session.start();
    this.remember();
  }

  async close() {
    const { session } = this;
    if (!session) return;
    // Until it is gone, the window on the other side still shows the old one, as closing.
    await session.stop();
    if (this.session === session) this.session = this.workspace = null;
    this.changed();
  }

  /** Ends everything. The other side is told when it is done. */
  async quit() {
    this.quitting ??= (async () => {
      await this.close();
      this.flush();
      this.send({ type: 'bye' });
      this.end();
    })();
    return this.quitting;
  }

  remember() {
    const { session } = this;
    if (!session) return;
    const { options, own, autoReload } = session;
    const kept = { choices: Object.fromEntries(CHOICES.filter((key) => options[key]).map((key) => [key, options[key]])), autoReload };
    if (this.workspace) this.workspaces.update(this.workspace, { ...kept, openedAt: Date.now() });
    else this.recents.remember({ paths: own.map(({ dir }) => dir), names: own.map(({ name }) => name), dependencies: options.dependencies ?? [], ...kept });
    this.changed();
  }

  /** The addons in folders that somebody picked. */
  addonsAt(paths) {
    return paths.flatMap((item) => {
      const addons = addonsMeantBy(item);
      if (addons.length) return addons;
      const names = discoverAddons(item).map(({ name }) => name); // throws when there is none at all
      throw new CliError(`${item} has several addons in it. Choose one of them: ${names.slice(0, 12).join(', ')}${names.length > 12 ? ', ...' : ''}`);
    });
  }

  /** Options for addons picked in a window: their own choices from last time, else their mecha.config.json. */
  optionsFor(paths) {
    const dirs = [...new Set(this.addonsAt(paths).map(({ dir }) => dir))];
    const known = this.recents.find(dirs);
    const config = known && !known.isNew ? {} : loadConfig(dirs[0]);
    const options = withConfig({ dep: known?.dependencies }, dirs, config);
    return known ? { ...options, ...known.choices, autoReload: known.autoReload } : options;
  }

  /**
   * Opens folders, as they are given on the command line, dropped on the window or picked in it. The folder of a workspace opens
   * that, and an archive or a link is fetched first.
   */
  async openPaths(paths) {
    const workspace = paths.length === 1 && this.workspaces.at(paths[0]);
    if (workspace) return this.openWorkspace(workspace.id);
    const folders = [];
    for (const item of paths) folders.push(...(isDownload(item) ? (await this.download(item)).paths : [item]));
    const options = this.optionsFor(folders);
    // `mecha` typed again in the folder of the open addon only brings it to the front.
    if (this.isOpen(options.paths) && !this.workspace && (options.client ?? CLIENT_NAME) === CLIENT_NAME) return this.reopen();
    return this.open(options);
  }

  /** Opens a workspace with those of its addons that are still there; the result names the `missing` ones. */
  async openWorkspace(id) {
    const workspace = this.workspaces.get(id);
    const isThere = workspace.paths.map((dir) => existsSync(dir));
    const missing = workspace.names.filter((_, index) => !isThere[index]);
    if (!isThere.includes(true)) throw new CliError(`The addons of ${workspace.name} are not where they were: ${workspace.paths.join(', ')}`);
    if (this.workspace === id && (workspace.choices.client ?? CLIENT_NAME) === CLIENT_NAME) await this.reopen();
    else {
      const options = withConfig({}, workspace.paths.filter((_, index) => isThere[index]), {});
      await this.open({ ...options, ...workspace.choices, autoReload: workspace.autoReload, workspace: id, settings: this.workspaces.settings(workspace, workspace.choices.client ?? FIRST_CLIENT) });
    }
    return { missing };
  }

  /** Opens the same addons, with the same choices, in the game of another client. */
  async setClient(client) {
    const { session, workspace } = this;
    if (client === CLIENT_NAME) return this.reopen();
    const { fresh, 'no-sound': _, ...options } = session.options; // `fresh` was meant for the start
    await this.open({
      ...options, ...withClient(options, client), autoReload: session.autoReload, workspace, 'no-sound': session.sound.muted,
      settings: workspace ? this.workspaces.settings(this.workspaces.get(workspace), client) : null,
    });
  }

  /** Fetches the addons that a link means, or their newest version, and tells the window how far it is. */
  download(link) {
    let told = 0;
    return this.downloads.get(link, ({ text, share = null }) => {
      if (share !== null && Date.now() - told < PROGRESS_MS) return;
      told = share === null ? 0 : Date.now();
      this.send({ type: 'download', link, text, share });
    });
  }

  isOpen(dirs) {
    return Boolean(this.session) && sameSet(this.session.own.map(({ dir }) => dir), dirs);
  }

  async reopen() {
    if (['closed', 'crashed', 'failed'].includes(this.session.phase)) await this.session.restart();
  }

  // Messages ---------------------------------------------------------------------------------------

  /** Talks to one window over a pair of streams. Resolves when it is gone: true when it asked to quit. */
  attach(input, output) {
    this.client = output;
    this.sent = {};
    output.on('error', () => {});
    this.send({
      type: 'hello', protocol: PROTOCOL, client: `${TARGET.version}.${TARGET.build}`, platform: process.platform, home: homedir(),
      editors: findEditors(),
    });
    this.flush();
    for (const entry of this.console) this.send({ type: 'console', entry });
    return new Promise((resolve) => {
      let rest = '';
      input.setEncoding('utf8');
      input.on('data', (chunk) => {
        const lines = (rest + chunk).split('\n');
        rest = lines.pop();
        for (const line of lines) if (line.trim()) this.receive(line);
      });
      const gone = () => {
        if (this.client === output) this.client = null;
        resolve(Boolean(this.quitting));
      };
      input.on('end', gone);
      input.on('close', gone);
      input.on('error', gone);
    });
  }

  send(message) {
    if (this.client?.writable) this.client.write(`${JSON.stringify(message)}\n`);
  }

  changed() {
    this.flushTimer ??= setTimeout(() => this.flush(), FLUSH_MS);
  }

  state() {
    return {
      type: 'state', session: this.session && { ...this.session.state(), workspace: this.workspace, client: CLIENT_NAME },
      clients: Object.entries(CLIENTS).map(([name, { label }]) => ({ name, label, missing: this.missing(name) })),
      workspaces: this.workspaces.list().map(({ id, name, names, paths, ownSettings }) => ({ id, name, names, paths, ownSettings })),
      recents: this.recents.list().map(({ paths, names, openedAt }) => ({ paths, names, openedAt })),
      editor: readStore(this.settingsFile, {}).editor ?? findEditors()[0].id, sound: this.sound(), background: this.savedBackground(),
    };
  }

  /** Sends the state and the problems, each only when it differs from what was sent last, and the menu to the game. */
  flush() {
    clearTimeout(this.flushTimer);
    this.flushTimer = null;
    const state = this.state();
    const problems = this.session?.problems.list() ?? [];
    const menu = gameMenu(state, problems, this.menuProblem);
    if (menu) this.session.showMenu(menu);
    if (!this.client) return;
    this.sendNew('state', state);
    this.sendNew('problems', { type: 'problems', problems, dropped: this.session?.problems.dropped ?? 0 });
  }

  /** Something was chosen in the menu of the game window, which shows the choice already. */
  async menuChanged(choice) {
    this.menuProblem = null;
    const { session } = this;
    try {
      const [command, args] = menuCommand(this.state(), choice);
      await COMMANDS[command](this, args);
    } catch (error) {
      if (!(error instanceof CliError)) this.say(`error in the menu: ${error.stack}`);
      this.menuProblem = error.message;
    }
    session?.menuAnswered();
    this.changed();
  }

  sendNew(key, message) {
    const text = JSON.stringify(message);
    if (this.sent[key] === text) return;
    this.sent[key] = text;
    if (this.client?.writable) this.client.write(`${text}\n`);
  }

  log(entry) {
    const full = { at: Date.now(), ...entry };
    this.console.push(full);
    if (this.console.length > KEPT_CONSOLE) this.console.shift();
    this.send({ type: 'console', entry: full });
  }

  async receive(line) {
    let message;
    try {
      message = JSON.parse(line);
    } catch {
      this.send({ type: 'reply', id: null, ok: false, error: 'Not a JSON line.' });
      return;
    }
    const id = message?.id ?? null;
    try {
      const run = Object.hasOwn(COMMANDS, message?.command ?? '') && COMMANDS[message.command];
      if (!run) throw new CliError(`Unknown command "${message?.command}".`);
      const result = await run(this, message.args ?? {});
      this.flush(); // so that the state is never older than the answer
      this.send({ type: 'reply', id, ok: true, result: result ?? null });
    } catch (error) {
      if (!(error instanceof CliError)) this.say(`error in the control backend: ${error.stack}`);
      this.flush();
      this.send({ type: 'reply', id, ok: false, error: error.message });
    }
  }

  savedSound() {
    const { muted = false, volume = 1 } = readStore(this.settingsFile, {}).sound ?? {};
    return { muted, volume };
  }

  /** What is behind the UI: `kind` is `default`, `black` or `image`; `file` is the last picture that was chosen. */
  savedBackground() {
    const { kind = 'default', file = null } = readStore(this.settingsFile, {}).background ?? {};
    return { kind, file };
  }

  backgroundFile() {
    const { kind, file } = this.savedBackground();
    if (kind === 'black') return 'black';
    return kind === 'image' && file && existsSync(file) ? file : DEFAULT_BACKGROUND;
  }

  /** `live` says whether a change is heard at once; otherwise it counts from the next start of the game. */
  sound() {
    const { session } = this;
    return session ? { ...session.sound, live: session.soundLive && !session.window?.gone } : { ...this.savedSound(), live: false };
  }

  /** What the options window is about. On Windows it is found by this, see title() in panel.js. */
  title() {
    if (this.workspace) return this.workspaces.get(this.workspace).name;
    return (this.session?.own ?? []).map(({ name }) => name).join(', ');
  }

  /** Where the addons are that were opened before. */
  folders() {
    return [...this.workspaces.list(), ...this.recents.list()].flatMap(({ paths }) => paths);
  }

  current() {
    if (!this.session) throw new CliError('No addon is open.');
    return this.session;
  }
}

/** Runs something and puts what was run and what came of it into the console. */
async function runInConsole(backend, text, as, work) {
  const session = backend.current();
  backend.log({ source: 'input', text, as });
  let result;
  try {
    result = await work(session);
  } catch (error) {
    backend.log({ source: 'error', text: error.message });
    throw error;
  }
  for (const line of result.prints) backend.log({ source: 'output', text: line });
  if (result.values.length) backend.log({ source: 'result', text: result.values.join('\n') });
  for (const line of result.blocked) backend.log({ source: 'error', text: line });
  if (result.error) backend.log({ source: 'error', text: result.error });
  return result;
}

/** Every command of the protocol: `(backend, args) => result`. */
const COMMANDS = {
  open: (backend, { paths }) => backend.openPaths(needPaths(paths)),
  close: (backend) => backend.close(),
  forgetRecent(backend, { paths }) {
    backend.recents.forget(paths);
  },
  chooseFolder: async () => ({ path: await chooseFolder() }),
  findAddons(backend, { folders = [] }) {
    const downloads = backend.downloads.list();
    const given = folders.length ? backend.addonsAt(needPaths(folders)).map(({ dir }) => dir) : [];
    const addons = knownAddons([...given, ...backend.folders(), ...downloads.flatMap(({ paths }) => paths)]);
    const downloadOf = ({ paths }) => {
      const found = downloads.find((download) => download.paths.includes(paths[0]));
      return found ? { id: found.id, link: found.link, from: found.from, version: found.version, isFixed: found.isFixed, fetchedAt: found.fetchedAt } : null;
    };
    return { addons: addons.map((addon) => ({ ...addon, download: downloadOf(addon) })) };
  },
  /** Fetches addons from a link, or their newest version. Nothing is opened. */
  async download(backend, { link }) {
    const { id, version, was, paths, missing, edited } = await backend.download(need(link, 'string', 'link'));
    return { id, version, was, paths, missing, edited };
  },
  removeDownload(backend, { id }) {
    const paths = backend.downloads.find(need(id, 'string', 'id'))?.paths ?? [];
    const used = backend.session?.addons.find(({ dir }) => paths.includes(dir));
    if (used) throw new CliError(`${used.name} is loaded now. Open something else first.`);
    backend.downloads.remove(id);
    backend.changed();
  },

  openWorkspace: (backend, { id }) => backend.openWorkspace(need(id, 'string', 'id')),
  /** Saves addons under a name and opens them. The choices are those of the open session. */
  async saveWorkspace(backend, { name, paths, ownSettings }) {
    const addons = backend.addonsAt(needPaths(paths));
    const { session } = backend;
    const known = backend.workspaces.named(need(name, 'string', 'name'));
    if (session) backend.remember();
    const choices = session ? { choices: Object.fromEntries(CHOICES.map((key) => [key, session.options[key]])), autoReload: session.autoReload } : {};
    const own = Boolean(optional(ownSettings, 'boolean', 'ownSettings'));
    const saved = backend.workspaces.save({ name, paths: addons.map(({ dir }) => dir), names: addons.map((addon) => addon.name), ownSettings: own, ...choices });
    // When it is what runs already, with the same settings, the open session simply becomes the workspace.
    if (backend.isOpen(saved.paths) && !own && !session.options.settings) {
      backend.workspace = saved.id;
      backend.remember();
      return { id: saved.id, missing: [] };
    }
    if (known && backend.workspace === known.id) await backend.close();
    return { id: saved.id, ...(await backend.openWorkspace(saved.id)) };
  },
  renameWorkspace(backend, { id, name }) {
    backend.workspaces.rename(need(id, 'string', 'id'), need(name, 'string', 'name'));
    backend.changed();
  },
  async deleteWorkspace(backend, { id }) {
    const workspace = backend.workspaces.get(need(id, 'string', 'id'));
    if (backend.workspace === id) {
      if (workspace.ownSettings) await backend.close(); // it saves into the folder that goes away
      backend.workspace = null;
    }
    backend.workspaces.remove(id);
    backend.changed();
  },
  quit: (backend) => backend.quit(),

  reload: (backend) => backend.current().reloadNow(),
  restart: async (backend) => {
    await backend.current().restart();
  },
  showGame: (backend) => backend.current().showWindow(),
  showOptions: (backend) => backend.showOptions(backend.title(), backend),
  closeGame: (backend) => backend.current().closeWindow(),
  setAutoReload(backend, { on }) {
    backend.current().setAutoReload(need(on, 'boolean', 'on'));
    backend.remember();
  },

  async setClient(backend, { client }) {
    if (!Object.hasOwn(CLIENTS, need(client, 'string', 'client'))) throw new CliError(`Mecha does not simulate "${client}".`);
    backend.current();
    await backend.setClient(client);
  },

  async setScenario(backend, { name }) {
    await backend.current().setScenario(optional(name, 'string', 'name') || null);
    backend.remember();
  },
  setLive: (backend, args) => backend.current().setLive(checkLive(args)),
  listEvents: () => ({ events: listEvents() }),
  fireEvent: (backend, { name, args }) => runInConsole(backend, `${need(name, 'string', 'name')} ${optional(args, 'string', 'args') ?? ''}`.trim(), null, (session) => session.fireEvent(name, args ?? '')),
  listFrames: (backend, { filter, visible, addon }) =>
    backend.current().listFrames({ filter: optional(filter, 'string', 'filter') ?? '', visible: visible !== false, addon: optional(addon, 'string', 'addon') ?? null }),
  setCombat: (backend, { on }) => backend.current().setCombat(need(on, 'boolean', 'on')),

  async setCharacter(backend, args) {
    for (const key of ['class', 'spec', 'race']) optional(args[key], 'string', key);
    await backend.current().setCharacter(args);
    backend.remember();
  },
  async setDisplay(backend, { size, uiScale }) {
    if (size) for (const key of ['width', 'height']) need(size[key], 'number', `size.${key}`);
    optional(uiScale, 'number', 'uiScale');
    await backend.current().setDisplay({ size, uiScale });
    backend.remember();
  },

  clearProblems: (backend) => backend.current().problems.clear(),
  async openFile(backend, { file, line, editor }) {
    const id = editor ?? readStore(backend.settingsFile, {}).editor ?? findEditors()[0].id;
    await backend.openFile(id, need(file, 'string', 'file'), optional(line, 'number', 'line'));
  },
  /** The lines around a problem. Only files of the open addons are shown. */
  readLines(backend, { file, line }) {
    const wanted = path.resolve(need(file, 'string', 'file'));
    need(line, 'number', 'line');
    if (!backend.current().addons.some(({ dir }) => wanted.startsWith(path.resolve(dir) + path.sep))) throw new CliError('That file is not part of an open addon.');
    let lines;
    try {
      lines = readFileSync(wanted, 'utf8').split(/\r?\n/);
    } catch {
      throw new CliError(`${wanted} cannot be read.`);
    }
    if (line < 1 || line > lines.length) return { from: line, lines: [] };
    const from = Math.max(1, line - AROUND);
    return { from, lines: lines.slice(from - 1, line + AROUND).map((text) => text.slice(0, 400)) };
  },
  setEditor(backend, { editor }) {
    if (!findEditors().some(({ id }) => id === editor)) throw new CliError(`Unknown editor "${editor}".`);
    writeStore(backend.settingsFile, { ...readStore(backend.settingsFile, {}), editor });
  },

  async setSound(backend, { muted, volume }) {
    if (typeof optional(volume, 'number', 'volume') === 'number' && !(volume >= 0 && volume <= 1)) throw new CliError('"volume" must be from 0 to 1.');
    const changes = {};
    if (typeof optional(muted, 'boolean', 'muted') === 'boolean') changes.muted = muted;
    if (typeof volume === 'number') changes.volume = volume;
    writeStore(backend.settingsFile, { ...readStore(backend.settingsFile, {}), sound: { ...backend.savedSound(), ...changes } });
    await backend.session?.setSound(changes);
    backend.changed();
  },

  async setBackground(backend, { kind, file }) {
    if (!['default', 'black', 'image'].includes(kind)) throw new CliError('"kind" must be default, black or image.');
    const picture = optional(file, 'string', 'file') ?? backend.savedBackground().file;
    if (kind === 'image') {
      if (!picture) throw new CliError('Choose a picture first.');
      if (!/\.(png|jpe?g)$/i.test(picture)) throw new CliError('The picture must be a PNG or JPEG file.');
      if (!existsSync(picture)) throw new CliError(`${picture} does not exist.`);
    }
    const before = readStore(backend.settingsFile, {});
    writeStore(backend.settingsFile, { ...before, background: { kind, file: picture && path.resolve(picture) } });
    try {
      await backend.session?.setBackground(backend.backgroundFile());
    } catch (error) {
      writeStore(backend.settingsFile, before); // a picture the game cannot read is not kept
      throw error;
    } finally {
      backend.changed();
    }
  },
  /** Asks for a picture with a dialog of the system. */
  async chooseBackground(backend) {
    const file = await chooseImage();
    if (file) await COMMANDS.setBackground(backend, { kind: 'image', file });
  },

  resetSavedVariables: async (backend) => {
    await backend.current().resetSavedVariables();
  },
  findWtf: () => ({ folders: findWtfFolders() }),
  listWtf: (backend, { dir }) => ({ entries: listWtf(need(dir, 'string', 'dir'), backend.current().addons.map(({ name }) => name)) }),
  importSavedVariables: async (backend, { dir, account, realm, character }) => {
    await backend.current().importSavedVariables(need(dir, 'string', 'dir'), { account: need(account, 'string', 'account'), realm, character });
  },

  runLua: (backend, { code, as }) => runInConsole(backend, need(code, 'string', 'code'), optional(as, 'string', 'as') ?? null, (session) => session.runLua(code, as)),
  runSlash: (backend, { text }) => runInConsole(backend, need(text, 'string', 'text'), null, (session) => session.runSlash(text)),
  clearConsole(backend) {
    backend.console = [];
  },
  screenshot: (backend, { output }) => {
    const file = path.resolve(need(output, 'string', 'output'));
    if (path.extname(file).toLowerCase() !== '.png') throw new CliError('"output" must end in .png.');
    return backend.current().screenshot(file);
  },
};
export const COMMAND_NAMES = Object.keys(COMMANDS);
