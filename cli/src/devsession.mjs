import { createHash } from 'node:crypto';
import { spawn } from 'node:child_process';
import { existsSync, mkdirSync, readFileSync, rmSync, watch } from 'node:fs';
import path from 'node:path';
import { checkFile, inspectAddon, tocOutdated } from './addons.mjs';
import { apiReferences } from './api.mjs';
import { sendRequest, waitForEndpoint } from './control.mjs';
import { engineEnv, engineFlags, interpret, requireEngine, trackChild, windowExec } from './engine.mjs';
import { CliError, EXIT } from './errors.mjs';
import { execSource, luaString } from './execlua.mjs';
import { Guard } from './guard.mjs';
import { liveCode, liveDefaults, slashCode } from './livestate.mjs';
import { LogParser } from './log.mjs';
import { parseFrames } from './frames.mjs';
import { CLI_LUA, WTF_DIR } from './paths.mjs';
import { Problems } from './problems.mjs';
import { blockedLines, dim, errorLines, green, problemLine, red, seconds, unmodelledLines, yellow } from './report.mjs';
import { readWtf, replaceSaved, savedFiles } from './savedvars.mjs';
import { removeSession, saveSession } from './session.mjs';
import { Stage } from './stage.mjs';

const DEBOUNCE_MS = 60;
const LATE_ERRORS_MS = 400;
/** Saving a large addon's settings on a busy computer takes a while, and killing the engine loses them. */
const QUIT_MS = 8000;
const START_TIMEOUT_MS = 120_000;
const LOGIN_TIMEOUT_MS = 20_000;
/** How much later than an answer the same print can arrive on the engine's output. */
const OUTPUT_LAG_MS = 30;
const RESTART_DELAY_MS = 1500;
const MAX_FRAMES = 4000;
const KEPT_ITEMS = 5000;
const RELOADS = /\.(lua|xml|toc|blp|tga|png|jpe?g|ttf|otf|ogg|mp3|wav)$/i;
const ART = /\.(blp|tga|png|jpe?g|ttf|otf)$/i;
/** Printed by an engine that drops changed addon textures on ReloadUI. */
const ART_RELOADED = '[TexMgr] reloaded changed addon art';
const FINALIZED = /\[wow-sim\] Session finalization (succeeded|failed: (.*))/;

const same = (a, b) => (a ?? '').toLowerCase() === (b ?? '').toLowerCase();

/** One engine window. It is replaced when it crashed, or cannot show a change by reloading. */
class Window {
  constructor(session) {
    this.items = [];
    this.artReloaded = false;
    /** Set once the engine reports whether it saved: `{ ok, reason }`. */
    this.saved = null;
    this.expectLogin();
    const { stage, options } = session;
    const args = ['--session-wtf-path', session.wtf, ...engineFlags(options)];
    if (options.size) args.push('--window-size', `${options.size.width}x${options.size.height}`);
    const env = engineEnv(stage, { ...options, sound: !session.sound.muted, background: session.background, bare: Boolean(options.program) });
    // Its own process group: Ctrl+C in a terminal goes to the whole group and would end the engine unsaved.
    const detached = process.platform !== 'win32';
    this.child = trackChild(spawn(session.program(), args, { env, stdio: ['ignore', 'pipe', 'pipe'], detached }));
    this.exited = new Promise((resolve) => {
      let ended;
      // "close" comes after the last output, which says whether the settings were saved.
      this.child.on('exit', (code, signal) => (ended = { code, signal }));
      this.child.on('close', (code, signal) => resolve(ended ?? { code, signal }));
      this.child.on('error', (error) => resolve({ error }));
    });
    for (const stream of [this.child.stdout, this.child.stderr]) {
      const parser = new LogParser((item) => this.receive(item, session));
      stream.setEncoding('utf8');
      stream.on('data', (chunk) => {
        if (options.verbose) process.stderr.write(chunk);
        parser.write(chunk);
      });
      stream.on('end', () => parser.end());
    }
  }

  receive(item, session) {
    if (item.t === 'log') {
      if (item.text.includes(ART_RELOADED)) this.artReloaded = true;
      const [, outcome, reason] = FINALIZED.exec(item.text) ?? [];
      if (outcome) this.saved = { ok: outcome === 'succeeded', reason: reason ?? null };
    }
    if (item.t === 'world') this.loggedIn();
    this.items.push(item);
    if (this.items.length > KEPT_ITEMS * 2) this.items.splice(0, KEPT_ITEMS);
    session.onLive(item, this);
  }

  /** Call before anything that logs in; then `login()` waits for the end of it. */
  expectLogin() {
    this.world = new Promise((resolve) => (this.loggedIn = resolve));
  }

  /** The engine answers before the login events have run, so a scenario would come too early. */
  async login() {
    let timer;
    const late = new Promise((resolve) => (timer = setTimeout(() => resolve('late'), LOGIN_TIMEOUT_MS)));
    const ended = this.exited.then(() => 'ended');
    const outcome = await Promise.race([this.world, ended, late]);
    clearTimeout(timer);
    if (outcome === 'ended') throw new CliError('The game window ended while the UI was loading.', EXIT.load);
    return outcome !== 'late';
  }

  /** Resolves when the UI answers; throws when the engine ends first. */
  async ready() {
    this.endpoint = await waitForEndpoint(this.child.pid, this.exited, START_TIMEOUT_MS);
    if (!this.endpoint) {
      const stopped = this.replaced;
      this.kill();
      throw new CliError(stopped ? 'Stopped while the window was opening.' : `The window did not open.\n${this.tail(15)}`, EXIT.load);
    }
  }

  /** The end of the log, or the panic in it. */
  tail(count) {
    const lines = this.items.filter((item) => item.t === 'log').map((item) => item.text).filter((line) => !/\[Startup\]/.test(line));
    const panic = lines.findIndex((line) => /panicked at/.test(line));
    return (panic < 0 ? lines.slice(-count) : lines.slice(panic, panic + 3)).join('\n');
  }

  kill() {
    this.replaced = true;
    this.child.kill(); // on Windows this ends the process, whatever the signal
  }

  /** Asks the engine to quit, which needs no signals, and kills it when it does not. */
  async stop() {
    this.replaced = true;
    if (this.endpoint) sendRequest(this.endpoint, { Exec: { code: 'Quit()' } }, QUIT_MS).catch(() => {});
    const timer = setTimeout(() => this.child.kill('SIGKILL'), this.endpoint ? QUIT_MS : 0);
    await this.exited;
    clearTimeout(timer);
  }
}

/**
 * The addons being worked on, the engine window that shows them and the watching of their files.
 * It knows nothing about who shows it: `ui.say(lines)` gets text for a terminal, `ui.changed()` is
 * called whenever `state()` or `problems.list()` may differ, `ui.log(entry)` gets console lines and
 * `ui.closed(code)` is called when the user closed the game window.
 */
export class DevSession {
  constructor(options, addons, dependencies, ui = {}) {
    this.ui = { say() {}, changed() {}, log() {}, closed() {}, showOptions() {}, menuChanged() {}, ...ui };
    this.options = options;
    this.own = addons;
    this.addons = [...addons, ...dependencies];
    this.names = addons.map(({ name }) => name).join(', ');
    this.stage = new Stage(this.addons);
    // SavedVariables survive between sessions of the same addon, away from the real WTF folder.
    const key = createHash('sha256').update(addons.map(({ dir }) => dir).join('\n')).digest('hex').slice(0, 12);
    this.wtf = path.join(WTF_DIR, `${addons[0].name}-${key}`);
    if (options.fresh) this.forgetSettings();
    mkdirSync(this.wtf, { recursive: true });
    this.problems = new Problems(this.stage, () => this.ui.changed());
    this.autoReload = options.autoReload ?? true;
    this.phase = 'closed';
    this.message = null;
    this.lastLoad = null;
    this.savedAt = null;
    this.saveProblem = null;
    this.info = {};
    // Wanted by the user, on top of the scenario; set again after every load, forgotten at the end.
    this.combat = null;
    this.world = {};
    // Mecha's own mute, not the game's Sound_* settings, so that addons see no difference.
    this.sound = { muted: Boolean(options['no-sound'] || process.env.WOW_SIM_NO_SOUND), volume: options.volume ?? 1 };
    this.soundLive = false; // whether the running engine can change it
    this.menuOpen = false; // the menu under the gear
    this.background = options.background ?? null; // the file of a picture, or "black"
    this.live = false;
    this.pending = false;
    this.reported = new Set();
    this.queue = Promise.resolve();
    this.watchers = [];
  }

  /** The engine to start. A front end may replace it with a wrapper. */
  program() {
    return this.options.program?.() ?? requireEngine();
  }

  forgetSettings() {
    rmSync(this.wtf, { recursive: true, force: true });
    mkdirSync(this.wtf, { recursive: true });
  }

  /** What a front end shows. Problems are separate, because they change much more often. */
  state() {
    const { options, info } = this;
    const running = this.phase === 'running';
    return {
      addons: this.addons.map((addon) => ({ name: addon.name, dir: addon.dir, role: this.own.includes(addon) ? 'addon' : 'dependency' })),
      phase: this.phase,
      message: this.message,
      pid: this.window && !['closed', 'crashed', 'failed'].includes(this.phase) ? this.window.child.pid : null,
      lastLoad: this.lastLoad,
      held: this.problems.held.length > 0,
      autoReload: this.autoReload,
      pendingChanges: this.pending,
      scenario: options.scenario ?? null,
      combat: running ? info.combat ?? null : null,
      scenarios: info.scenarios ?? [],
      classes: info.classes ?? [],
      races: info.races ?? [],
      character: { class: options.class ?? info.class ?? null, spec: options.spec ?? info.spec ?? null, race: options.race ?? info.race ?? null },
      display: { width: options.size?.width ?? null, height: options.size?.height ?? null, uiScale: info.uiScale ?? null },
      needsRestart: running ? this.restartReasons() : [],
      screen: running && info.width ? { width: Math.round(info.width), height: Math.round(info.height) } : null,
      live: { ...liveDefaults, ...info.world, ...this.world },
      savedVariables: {
        dir: this.wtf, savedAt: this.savedAt, problem: this.saveProblem,
        files: savedFiles(this.wtf, this.addons.map(({ name }) => name)),
      },
    };
  }

  /** Which choices the open window was not started with. */
  restartReasons() {
    const { applied, options } = this;
    const size = (value) => (value ? `${value.width}x${value.height}` : '');
    return [
      !same(applied.class, options.class) && 'class',
      same(applied.class, options.class) && !same(applied.spec, options.spec) && 'spec',
      !same(applied.race, options.race) && 'race',
      size(applied.size) !== size(options.size) && 'size',
    ].filter(Boolean);
  }

  set(phase, message = null) {
    this.phase = phase;
    this.message = message;
    this.ui.changed();
  }

  /** Runs one thing at a time: a reload in the middle of a restart would talk to the wrong window. */
  exclusive(work) {
    const run = this.queue.then(work);
    this.queue = run.catch(() => {});
    return run;
  }

  /** Opens the window and starts watching. Rejects when the UI did not load. */
  async start() {
    this.watch();
    await this.exclusive(() => this.openAndReport('ready', 'opened'));
  }

  watch() {
    if (this.watchers.length) return;
    this.watchers = this.addons.map(({ dir }) =>
      watch(dir, { recursive: true }, () => this.onChange()).on('error', (error) => this.ui.say(`${red('error')} cannot watch ${dir}: ${error.message}`)),
    );
  }

  /** Ends the window and everything else, saving the settings. */
  async stop() {
    this.stopped = true;
    this.watchers.forEach((watcher) => watcher.close());
    this.watchers = [];
    clearTimeout(this.timer);
    clearTimeout(this.restartTimer);
    await this.closeWindow();
    await this.queue;
    await this.closeWindow(); // in case the queue had just opened another one
    this.guard?.close();
    this.stage.remove();
  }

  /** Closes the game window and keeps the session, so that it can be opened again. */
  async closeWindow() {
    const { window } = this;
    if (!window || window.gone) return;
    if (!this.stopped) this.set('closing');
    await window.stop();
    if (!this.stopped) this.set('closed');
  }

  async openAndReport(word, kind, files = []) {
    if (this.stopped) throw new CliError('The session has ended.');
    const started = performance.now();
    const inspections = this.addons.map((addon) => ({ addon, ...inspectAddon(addon) }));
    for (const { addon, toc, problems } of inspections) {
      problems.forEach((problem) => this.ui.say(problemLine(problem)));
      const outdated = tocOutdated(toc);
      if (outdated) this.ui.say(`${yellow('toc')} ${addon.name}: ${outdated}`);
    }
    try {
      await this.open(inspections);
    } catch (error) {
      if (this.window && !this.window.gone) await this.window.stop();
      if (!this.stopped && this.phase !== 'crashed' && this.phase !== 'closed') this.set('failed', error.message);
      throw error;
    }
    const ms = performance.now() - started;
    this.loaded(kind, ms, files);
    this.report(`${green(word)} ${files.length ? files.join(', ') : this.names} in ${seconds(ms)}`, this.window.items);
  }

  loaded(kind, ms, files) {
    this.lastLoad = { kind, at: Date.now(), ms: Math.round(ms), files };
    this.pending = false;
    this.set('running');
  }

  async open(inspections = this.addons.map((addon) => ({ addon, ...inspectAddon(addon) }))) {
    this.live = false;
    this.soundLive = false;
    this.info = { ...this.info, combat: null };
    this.set('starting');
    this.newLoad(inspections);
    const { class: className, spec, race, size } = this.options;
    this.applied = { class: className, spec, race, size };
    const window = new Window(this);
    this.window = window;
    this.guard ??= new Guard();
    const watchWindow = () => this.guard.watch({ pid: window.child.pid, endpoint: window.endpoint ?? null, folder: this.stage.root });
    watchWindow();
    window.exited.then((end) => this.onExit(window, end));
    await window.ready();
    watchWindow();
    await this.applySound();
    await this.finishLogin();
    const addons = this.addons.map(({ name, dir }) => ({ name, dir }));
    saveSession({ pid: window.child.pid, endpoint: window.endpoint, addons, cwd: process.cwd() });
  }

  onExit(window, { code, signal, error }) {
    window.gone = true;
    if (window !== this.window) return;
    if (window.child.pid) removeSession(window.child.pid);
    this.guard?.watch(null);
    this.noteSaved(window);
    if (window.replaced) return;
    this.live = false;
    this.menuOpen = false;
    // The engine exits with 0 also when macOS ended it (Cmd+Q) before it could save.
    if (window.saved || code === 0) {
      this.ui.say(dim('The game window was closed.'));
      this.set('closed');
      this.ui.closed(EXIT.ok);
      return;
    }
    const why = error?.message ?? signal ?? `exit code ${code}`;
    this.ui.say(`${red('error')} the window crashed (${why}); it reopens at the next save`);
    this.set('crashed', `The game window crashed (${why}).\n${window.tail(6)}`.trim());
  }

  noteSaved(window) {
    if (window.saved?.ok) {
      this.savedAt = Date.now();
      this.saveProblem = null;
    } else if (window.endpoint) {
      this.saveProblem = window.saved?.reason ?? 'The game window ended without saving. Changes made after the last reload are lost.';
    }
    if (this.saveProblem) this.ui.say(`${yellow('not saved')} ${this.saveProblem}`);
  }

  /** Problems belong to one load of the UI. What can be read from the files comes first. */
  newLoad(inspections) {
    this.problems.clear();
    this.problems.hold([]);
    this.reported = new Set();
    const present = new Set(this.addons.map(({ name }) => name.toLowerCase()));
    for (const { addon, toc, problems } of inspections) {
      const about = { side: 'addon', owner: addon.name };
      for (const { file, path: relative, line, message } of problems) this.problems.add({ ...about, kind: 'syntax', message, file, path: `${addon.name}/${relative}`, line });
      const outdated = tocOutdated(toc);
      if (outdated) this.problems.add({ ...about, kind: 'toc', message: outdated, file: addon.toc, path: `${addon.name}/${path.basename(addon.toc)}`, line: 1 });
      for (const name of toc.dependencies) {
        if (present.has(name.toLowerCase()) || /^Blizzard_/i.test(name)) continue;
        this.problems.add({ ...about, kind: 'missingDependency', message: `needs ${name}, which is not loaded, so the game does not load ${addon.name} either`, file: addon.toc, path: `${addon.name}/${path.basename(addon.toc)}`, line: 1 });
      }
    }
    this.api = apiReferences(inspections.filter(({ addon }) => this.own.includes(addon)));
  }

  /** The library, scenario and --exec code live in the UI, so every load needs them again. */
  async finishLogin() {
    if (!(await this.window.login())) this.ui.say(yellow('the login did not finish; the scenario may not apply fully'));
    await sendRequest(this.window.endpoint, 'Ping');
    const { scenario, exec } = this.options;
    const code = exec?.startsWith('@') ? readFileSync(path.resolve(exec.slice(1)), 'utf8') : exec;
    const run = await this.exec({ scenario, code, probe: this.api.names });
    if (run.failedStep) this.stepFailed(run.failedStep);
    const { unmodelled, unknown } = this.api.classify(run);
    const called = new Set(this.problems.list().filter(({ kind }) => kind === 'unmodelledCall').map(({ message }) => message.split(' ')[0]));
    const add = (kind, side, text) => ({ name, addon, file, line }) =>
      this.problems.add({ kind, side, owner: addon, message: `${name} ${text}`, file, path: `${addon}/${path.basename(file)}`, line });
    unmodelled.filter(({ name }) => !called.has(name)).forEach(add('unmodelledApi', 'simulator', 'gives a default answer'));
    unknown.forEach(add('unknownApi', 'addon', 'is not in 12.2, so it is nil'));
    if (Object.keys(this.world).length) {
      const { failedStep } = await this.exec({ code: liveCode(this.world), library: false });
      if (failedStep) this.stepFailed(failedStep);
    }
    if (this.combat !== null) await this.exec({ code: this.combat ? 'Mecha.EnterCombat()' : 'Mecha.LeaveCombat()', library: false });
    await this.refreshInfo();
    this.live = true;
  }

  stepFailed({ name, message }) {
    this.ui.say(`${red('error')} ${name}: ${message}`);
    this.problems.add({ kind: 'luaError', side: 'simulator', owner: 'Mecha', message: `${name}: ${message}` });
  }

  /** Runs a chunk in the window, in the way `mecha lua` does. */
  exec(parts) {
    if (!this.window?.endpoint || this.window.gone) throw new CliError('The game window is not open.');
    return windowExec(this.window.endpoint, execSource({ repl: true, ...parts }), this.stage);
  }

  async refreshInfo() {
    const run = await this.exec({ library: false, extra: readFileSync(path.join(CLI_LUA, 'info.lua'), 'utf8') });
    const info = run.items.find((item) => item.t === 'info');
    if (info) this.info = info;
    else if (run.failedStep) this.stepFailed(run.failedStep);
    this.ui.changed();
  }

  // Changes on disk --------------------------------------------------------------------------------

  onChange() {
    this.firstEvent ??= Date.now();
    clearTimeout(this.timer);
    this.timer = setTimeout(() => this.onSettled(), DEBOUNCE_MS);
  }

  onSettled(retries = 1) {
    if (this.waiting) return; // the reload that has not begun yet will see this change too
    this.waiting = true;
    this.exclusive(async () => {
      this.waiting = false;
      const since = this.firstEvent ?? Date.now();
      this.firstEvent = undefined;
      if (this.stopped || this.phase === 'closed' || this.phase === 'failed') {
        this.pending = this.relevantChanges().length > 0;
        this.ui.changed();
        return;
      }
      if (!this.autoReload) {
        this.pending = this.relevantChanges().length > 0;
        this.ui.changed();
        return;
      }
      await this.reload({ since });
    }).catch((error) => {
      if (['ENOENT', 'EBUSY', 'EPERM', 'EACCES'].includes(error.code) && retries > 0) {
        setTimeout(() => this.onSettled(retries - 1), DEBOUNCE_MS); // the editor is still writing
      } else if (!this.stopped) this.ui.say(`${red('error')} reload failed: ${error.message}`);
    });
  }

  relevantChanges(changes = this.stage.diff()) {
    return changes.filter(({ file }) => RELOADS.test(file) && !/^tests\//i.test(file));
  }

  /** Copies changed files into the stage, unless one does not compile. Returns the changes, or null when held back. */
  takeChanges() {
    const changes = this.stage.diff();
    const broken = changes
      .filter(({ removed }) => !removed)
      .map(({ addon, file, source }) => ({ addon: addon.name, file: source, path: file, ...checkFile(source) }))
      .filter(({ message }) => message);
    // Also catches editors that replace a file on save: for a moment it does not exist.
    if (changes.some(({ removed, file }) => removed || /\.toc$/i.test(file))) {
      for (const addon of this.addons) broken.push(...inspectAddon(addon).problems);
    }
    const unique = [...new Map(broken.map((problem) => [`${problem.file}:${problem.line}:${problem.message}`, problem])).values()];
    this.problems.hold(unique);
    if (unique.length) {
      unique.forEach((problem) => this.ui.say(problemLine(problem)));
      return null;
    }
    this.stage.apply(changes);
    return this.relevantChanges(changes).map(({ file }) => file);
  }

  /** Rebuilds the UI from the changed files. `force` reloads also when nothing changed. */
  async reload({ since = Date.now(), force = false } = {}) {
    const crashed = this.phase === 'crashed';
    if (!crashed && this.phase !== 'running') throw new CliError('The game window is not open.');
    if (!force && !crashed && !this.relevantChanges().length) {
      this.stage.apply(this.stage.diff());
      this.pending = false;
      this.problems.hold([]); // a broken file may have been put back as it was
      return;
    }
    const files = this.takeChanges();
    if (!files) {
      this.ui.say(yellow('not reloaded: the window keeps the last working version'));
      if (force) throw new CliError('Not reloaded: a changed file does not compile. The window keeps the last working version.', EXIT.failed);
      return;
    }
    const art = files.filter((file) => ART.test(file));
    const fonts = art.some((file) => /\.(ttf|otf)$/i.test(file));
    let mark = this.window.items.length;
    let how = 'reloaded';
    let reopen = crashed || fonts;
    if (!reopen) {
      const { window } = this;
      window.artReloaded = false;
      this.live = false;
      this.set('reloading');
      this.newLoad(this.addons.map((addon) => ({ addon, ...inspectAddon(addon) })));
      window.expectLogin();
      try {
        // Leave the scenario first: an addon that loads in combat has its secure setup blocked.
        await sendRequest(window.endpoint, { Exec: { code: 'if Mecha and Mecha.Reset then pcall(Mecha.Reset) end ReloadUI()' } });
        await this.finishLogin();
      } catch (error) {
        if (!window.gone && !window.replaced) this.set('running');
        throw error;
      }
      this.savedAt = Date.now(); // ReloadUI saves, as in the game
      reopen = art.length > 0 && !window.artReloaded;
    }
    if (reopen) {
      // The engine keeps textures and fonts it has decoded, so changed art needs a new process.
      if (!this.window.gone) await this.window.stop();
      await this.open();
      mark = 0;
      how = art.length ? 'reopened (changed art)' : 'reopened';
    }
    const took = Date.now() - since;
    this.loaded(how.split(' ')[0], took, files);
    await new Promise((resolve) => setTimeout(resolve, LATE_ERRORS_MS));
    const what = files.length > 3 ? `${files.length} files` : files.join(', ') || this.names;
    this.report(`${green(how)} ${what} in ${seconds(took)}`, this.window.items.slice(mark));
  }

  /** The addon, or the user in the game, called ReloadUI: the library and the scenario are gone. */
  onOwnReload() {
    const { window } = this;
    const started = Date.now();
    window.expectLogin();
    this.live = false;
    this.set('reloading');
    this.newLoad(this.addons.map((addon) => ({ addon, ...inspectAddon(addon) })));
    const mark = window.items.length;
    this.exclusive(async () => {
      if (window.gone || window !== this.window) return;
      await this.finishLogin();
      this.savedAt = Date.now();
      const changed = this.pending;
      this.loaded('reloaded', Date.now() - started, []);
      this.pending = changed; // the game reloads what it has; it does not take new files
      this.report(`${green('reloaded')} by the game in ${seconds(Date.now() - started)}`, window.items.slice(mark));
    }).catch((error) => {
      if (!window.gone) this.ui.say(`${red('error')} reload failed: ${error.message}`);
    });
  }

  // What a front end can ask for -------------------------------------------------------------------

  reloadNow() {
    return this.exclusive(() => this.reload({ force: true }));
  }

  /** Opens a new window, after ending the current one at once: it may be stuck. `between` runs without a window. */
  async restart(between = () => {}) {
    this.watch();
    await this.closeWindow();
    return this.exclusive(async () => {
      if (this.window && !this.window.gone) await this.closeWindow();
      await between();
      if (!this.takeChanges()) this.ui.say(yellow('opening the last working version'));
      const { held } = this.problems;
      await this.openAndReport('ready', 'opened');
      if (held.length) this.problems.hold(held);
    });
  }

  setAutoReload(on) {
    this.autoReload = on;
    this.ui.changed();
    if (on && this.pending) this.onChange();
  }

  setScenario(name) {
    return this.exclusive(async () => {
      this.requireRunning();
      this.combat = null;
      delete this.world.players; // a scenario brings its own group and enemies
      delete this.world.enemies;
      const code = name ? `Mecha.ApplyScenario(${luaString(name)})` : 'Mecha.Reset()';
      const run = await this.exec({ library: false, code });
      this.options.scenario = run.failedStep ? undefined : name || undefined;
      await this.refreshInfo();
      if (run.failedStep) throw new CliError(run.failedStep.message, EXIT.failed);
    });
  }

  setCombat(on) {
    return this.exclusive(async () => {
      this.requireRunning();
      const run = await this.exec({ library: false, code: on ? 'Mecha.EnterCombat()' : 'Mecha.LeaveCombat()' });
      if (run.failedStep) throw new CliError(run.failedStep.message, EXIT.failed);
      this.combat = on;
      await this.refreshInfo();
    });
  }

  async applySound() {
    try {
      await sendRequest(this.window.endpoint, { SetSound: this.sound });
      this.soundLive = true;
    } catch {
      this.soundLive = false; // an engine without this request: the choice counts from the next start
    }
  }

  /** `{ muted, volume }`, either of them. */
  async setSound(changes) {
    this.sound = { ...this.sound, ...changes };
    if (this.soundLive && !this.window.gone) await this.applySound();
    this.ui.changed();
  }

  /** Brings the game window to the front. */
  async showWindow() {
    this.requireRunning();
    try {
      await sendRequest(this.window.endpoint, 'ShowWindow');
    } catch {
      throw new CliError('This engine cannot bring its window to the front.');
    }
  }

  /** What the menu under the gear shows. A window that replaces another one opens the menu again. */
  showMenu(menu) {
    const { window } = this;
    if (!window?.endpoint || window.gone) return;
    const text = JSON.stringify(menu);
    if (window.menu === text) return;
    const first = window.menu === undefined;
    window.menu = text;
    // An engine without this request opens the options window from its gear.
    sendRequest(window.endpoint, { SetMenu: { menu: first ? { ...menu, open: this.menuOpen } : menu } }).catch(() => {});
  }

  /** The window has shown a choice before it was made, so it needs the menu again even if nothing changed. */
  menuAnswered() {
    if (this.window?.menu) this.window.menu = null;
  }

  /** The picture behind the UI: a file, or "black". */
  async setBackground(file) {
    this.background = file;
    if (!this.live || this.window.gone) return; // it counts from the next start
    await this.exclusive(async () => {
      const code = `if A_Admin.SetWorldBackground then local ok, message = A_Admin.SetWorldBackground(${luaString(file)}) if not ok then error(message, 0) end end`;
      const run = await this.exec({ library: false, code });
      if (run.failedStep) throw new CliError(run.failedStep.message, EXIT.failed);
    });
  }

  /** Changes the simulated world at once: any of the keys of `liveDefaults`. */
  setLive(changes) {
    return this.exclusive(async () => {
      this.requireRunning();
      const run = await this.exec({ library: false, code: liveCode(changes) });
      if (run.failedStep) throw new CliError(run.failedStep.message, EXIT.failed);
      Object.assign(this.world, changes);
      await this.refreshInfo();
    });
  }

  fireEvent(name, args = '') {
    if (!/^[A-Z][A-Z0-9_]*$/.test(name)) throw new CliError(`"${name}" is not an event name.`);
    return this.runLua(`A_Admin.FireEvent(${luaString(name)}${args.trim() ? `, ${args}` : ''})`);
  }

  /** What typing `text` into the chat does. The handler runs with the taint of the addon that owns it. */
  runSlash(text) {
    return this.runLua(slashCode(text));
  }

  /** The frames whose name contains `filter`, all of them or those that `addon` created. */
  listFrames({ filter = '', visible = true, addon = null }) {
    return this.exclusive(async () => {
      this.requireRunning();
      const answer = await sendRequest(this.window.endpoint, {
        DumpTree: { filter: filter || null, filter_key: null, visible_only: visible, verbose: false },
      });
      const frames = parseFrames(answer).filter((frame) =>
        (!addon || frame.addon === addon) && (!visible || (frame.width > 0 && frame.height > 0)));
      return { frames: frames.slice(0, MAX_FRAMES), total: frames.length };
    });
  }

  requireRunning() {
    if (this.phase !== 'running') throw new CliError('The game window is not open.');
  }

  /** Some choices only count from the start of the game. More of them may follow, so it waits a moment. */
  restartWhenNeeded() {
    clearTimeout(this.restartTimer);
    if (this.phase !== 'running' || !this.restartReasons().length) return;
    this.restartTimer = setTimeout(() => {
      if (this.phase !== 'running' || !this.restartReasons().length) return;
      this.restart().catch((error) => this.stopped || this.ui.say(`${red('error')} ${error.message}`));
    }, RESTART_DELAY_MS);
  }

  /** Class and race are fixed when the window opens. A specialization changes at once, as in the game. */
  setCharacter({ class: className, spec, race }) {
    return this.exclusive(async () => {
      const { classes = [], races = [] } = this.info;
      const { options } = this;
      const known = classes.find(({ name }) => same(name, className ?? options.class ?? this.info.class));
      if (className && classes.length && !known) throw new CliError(`There is no class "${className}".`);
      if (race && races.length && !races.some((name) => same(name, race))) throw new CliError(`There is no race "${race}".`);
      const wanted = spec ?? (className && !same(className, options.class ?? this.info.class) ? known?.specs[0] : options.spec);
      const index = known?.specs.findIndex((name) => same(name, wanted)) ?? -1;
      if (spec && known && index < 0) throw new CliError(`${known.name} has no specialization "${spec}".`);
      if (className) options.class = known?.name ?? className;
      if (race) options.race = race;
      options.spec = wanted;
      const openClass = this.applied?.class ?? this.info.class;
      if (this.phase === 'running' && spec && same(known?.name, openClass)) {
        const run = await this.exec({ library: false, code: `A_Admin.SetSpec(${index + 1})` });
        if (run.failedStep) throw new CliError(run.failedStep.message, EXIT.failed);
        // The class is named too, because a specialization alone does not say whose it is.
        options.class = this.applied.class = known.name;
        this.applied.spec = spec;
        await this.refreshInfo();
      }
      this.restartWhenNeeded();
      this.ui.changed();
    });
  }

  /** `size` null lets the game follow its window; that needs a restart. The UI scale changes at once. */
  setDisplay({ size, uiScale }) {
    return this.exclusive(async () => {
      if (size !== undefined) {
        if (size && !(size.width >= 640 && size.height >= 480 && size.width <= 7680 && size.height <= 4320)) {
          throw new CliError('The window size must be between 640x480 and 7680x4320.');
        }
        this.options.size = size ? { width: Math.round(size.width), height: Math.round(size.height) } : undefined;
        this.restartWhenNeeded();
      }
      if (uiScale !== undefined) {
        this.requireRunning();
        if (uiScale !== null && !(uiScale >= 0.3 && uiScale <= 2)) throw new CliError('The UI scale must be between 0.3 and 2.');
        const code = uiScale === null
          ? 'C_CVar.SetCVar("useUiScale", "1") C_CVar.SetCVar("uiScale", "1") C_CVar.SetCVar("useUiScale", "0")'
          : `C_CVar.SetCVar("useUiScale", "1") C_CVar.SetCVar("uiScale", "${Number(uiScale).toFixed(4)}")`;
        const run = await this.exec({ library: false, code });
        if (run.failedStep) throw new CliError(run.failedStep.message, EXIT.failed);
        await this.refreshInfo();
      }
      this.ui.changed();
    });
  }

  resetSavedVariables() {
    return this.restart(() => {
      this.forgetSettings();
      this.savedAt = null;
      this.saveProblem = null;
    });
  }

  async importSavedVariables(dir, who) {
    const names = this.addons.map(({ name }) => name);
    const files = readWtf(dir, names, who); // before the game closes, so that a wrong choice changes nothing
    return this.restart(() => replaceSaved(this.wtf, names, files));
  }

  /** Runs Lua as Blizzard's secure code, or with the taint of addon `as`. */
  runLua(code, as) {
    if (as && !this.addons.some(({ name }) => name === as)) throw new CliError(`The addon ${as} is not loaded.`);
    return this.exclusive(async () => {
      this.requireRunning();
      // The answer holds what the code printed; the engine's output repeats it and adds blocked actions.
      this.during = [];
      let run;
      let during;
      try {
        run = await this.exec({ library: false, code, taintAs: as || undefined });
        await new Promise((resolve) => setTimeout(resolve, OUTPUT_LAG_MS));
      } finally {
        during = this.during;
        this.during = null;
      }
      const prints = run.items.filter((item) => item.t === 'log').map((item) => item.text);
      const repeated = [...prints];
      for (const { text } of during.filter((item) => item.t === 'print')) {
        const at = repeated.indexOf(text);
        if (at < 0) this.ui.log({ source: 'print', text });
        else repeated.splice(at, 1);
      }
      await this.refreshInfo();
      return {
        ok: !run.failedStep, values: run.results ?? [], prints,
        error: run.failedStep?.message ?? null,
        blocked: during.filter((item) => item.t === 'blocked').map(({ event, action }) => `${event} for ${action}`),
      };
    });
  }

  /** Renders what the window shows into a .png file. */
  screenshot(output) {
    return this.exclusive(async () => {
      this.requireRunning();
      const width = Math.round(this.options.size?.width ?? this.info.width);
      const height = Math.round(this.options.size?.height ?? this.info.height);
      mkdirSync(path.dirname(output), { recursive: true });
      await sendRequest(this.window.endpoint, { Screenshot: { output, width, height, filter: null, crop: null, png: true } });
      if (!existsSync(output)) throw new CliError(`The engine wrote no image to ${output}.`, EXIT.load);
      return { output, width, height };
    });
  }

  // What the engine says ---------------------------------------------------------------------------

  report(headline, items) {
    const { errors, unmodelled, blocked, loadFailures } = interpret(items, this.stage);
    const own = errors.filter(({ origin }) => origin === 'addon');
    const noise = errors.length - own.length;
    this.reported = new Set(errors.map(({ message }) => message));
    this.ui.say([
      ...loadFailures.map((failure) => `${red('error')} ${failure}`),
      ...own.flatMap((error) => errorLines(error)),
      ...blockedLines(blocked.filter(({ origin }) => origin === 'addon')),
      ...unmodelledLines(unmodelled),
      `${headline}${own.length ? `, ${red(`${own.length} Lua error(s)`)}` : ''}${noise ? dim(` (${noise} more in Blizzard code or the engine)`) : ''}`,
    ]);
  }

  /** Every item of the current window, as it comes. */
  onLive(item, window) {
    if (this.window && window !== this.window) return;
    this.problems.addItem(item);
    if (item.t === 'print') {
      this.ui.say(dim(`print: ${item.text}`));
      if (!this.during) this.ui.log({ source: 'print', text: item.text });
    }
    if (item.t === 'print' || item.t === 'blocked') this.during?.push(item);
    if (item.t === 'loading' && this.phase === 'running') this.onOwnReload();
    if (item.t === 'options') this.ui.showOptions();
    if (item.t === 'menu') {
      if (typeof item.open === 'boolean') this.menuOpen = item.open;
      else this.ui.menuChanged(item);
    }
    if (item.t === 'screen') {
      this.info = { ...this.info, width: item.width, height: item.height };
      this.ui.changed();
    }
    if (item.t === 'combat' && this.info.combat !== item.on) {
      this.info = { ...this.info, combat: item.on };
      this.ui.changed();
    }
    if (!this.live || this.phase !== 'running' || !['lua-error', 'blocked', 'unmodelled'].includes(item.t)) return;
    const { errors, blocked, unmodelled } = interpret([item], this.stage);
    for (const error of errors) {
      if (error.origin !== 'addon' || this.reported.has(error.message)) continue;
      this.reported.add(error.message);
      this.ui.say(errorLines(error));
    }
    const lines = [...blockedLines(blocked.filter(({ origin }) => origin === 'addon')), ...unmodelledLines(item.t === 'unmodelled' ? unmodelled : [])];
    if (lines.length) this.ui.say(lines);
  }
}
