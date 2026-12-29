import { spawn } from 'node:child_process';
import { closeSync, existsSync, openSync, readFileSync, writeFileSync } from 'node:fs';
import path from 'node:path';
import { sendRequest } from './control.mjs';
import { CliError, EXIT } from './errors.mjs';
import { LogParser, describeBlocked, describeError, describeUnmodelled, mergeErrors } from './log.mjs';
import { API_MANIFEST, CLIENT_NAME, ENGINE, UI_DIR } from './paths.mjs';

const NEVER = '__mecha_no_such_frame__';

export function engineEnv(stage, { sound = false, wtf, bare = false, background } = {}) {
  const env = {
    ...process.env,
    WOW_SIM_ADDONS_PATH: stage.addonsDir,
    WOW_SIM_ADDONS_PATH_EXCLUSIVE: '1',
    // `mecha check` reports an outdated .toc; refusing to load it would only hide the rest.
    WOW_SIM_LOAD_OUT_OF_DATE_ADDONS: '1',
    WOW_SIM_DEBUG_NIL_GLOBALS: '1', // also prints files that failed to load
    WOW_SIM_NO_ERROR_DIALOG: '1',
    // As in the game: an addon that raised an error while loading still gets its settings saved.
    WOW_SIM_SAVE_FAILED_ADDONS: '1',
    // The engine refuses to load, and then to save, files above 2 MB; the game has no such limit.
    WOW_SIM_MAX_SAVED_VARIABLE_BYTES: '0',
    // Without this the engine imports SavedVariables from the real WTF folder.
    WOW_SIM_WTF_PATH: wtf ? path.resolve(wtf) : stage.emptyWtf,
  };
  // Only the game in the window: its other controls are in the control window.
  if (bare) env.WOW_SIM_BARE_WINDOW = '1';
  if (!sound) env.WOW_SIM_NO_SOUND = '1';
  // A picture, or "black". Only when asked for: without it the engine draws its own dark tiles, as the render tests expect.
  if (background) env.MECHA_BACKGROUND = background === 'black' ? background : path.resolve(background);
  else delete env.MECHA_BACKGROUND;
  if (existsSync(UI_DIR)) env.WOW_SIM_BLIZZARD_UI_PATH = UI_DIR;
  if (existsSync(API_MANIFEST)) env.WOW_SIM_API_MANIFEST = API_MANIFEST;
  return env;
}

export function requireEngine() {
  if (!existsSync(ENGINE)) {
    throw new CliError(`Engine not found: ${ENGINE}\nRun \`mecha setup --client ${CLIENT_NAME}\` to see what is missing, or set MECHA_ENGINE.`, EXIT.load);
  }
  return ENGINE;
}

export function engineFlags(options) {
  const flags = [];
  for (const name of ['class', 'spec', 'race', 'delay']) if (options[name]) flags.push(`--${name}`, String(options[name]));
  return [...flags, ...(options.engineArgs ?? [])];
}

const running = new Set();
process.on('exit', () => running.forEach((child) => child.kill('SIGKILL')));

export function trackChild(child) {
  running.add(child);
  child.on('exit', () => running.delete(child));
  return child;
}

/**
 * Runs one headless engine command and returns what it reported.
 * Stdout and stderr share one file, so events and errors stay in order.
 */
export async function runEngine(stage, command, { exec, options = {}, label = 'run' } = {}) {
  const engine = requireEngine();
  const args = ['--session-wtf-path', path.join(stage.sessionWtf, label), ...engineFlags(options)];
  if (exec) {
    const file = path.join(stage.root, `${label}.lua`);
    writeFileSync(file, exec);
    args.push('--exec-lua', `@${file}`);
  }
  args.push(...(command ?? ['dump-tree', '--filter', NEVER]));
  const logFile = path.join(stage.root, `${label}.log`);
  const log = openSync(logFile, 'a');
  const started = performance.now();
  const timeoutMs = (options.timeout ?? 120) * 1000;
  // The client ends when this pipe closes, also when this program is killed and cannot end it.
  const env = { ...engineEnv(stage, options), WOW_SIM_END_WITH_STDIN: '1' };
  const child = trackChild(spawn(engine, args, { env, stdio: ['pipe', log, log] }));
  child.stdin?.on('error', () => {});
  closeSync(log);
  let timedOut = false;
  const timer = setTimeout(() => {
    timedOut = true;
    child.kill('SIGKILL');
  }, timeoutMs);
  const { code, signal, error } = await new Promise((resolve) => {
    child.on('exit', (code, signal) => resolve({ code, signal }));
    child.on('error', (error) => resolve({ error }));
  });
  clearTimeout(timer);
  if (error) throw new CliError(`Cannot start the engine ${engine}: ${error.message}`, EXIT.load);

  const text = readFileSync(logFile, 'utf8');
  if (options.verbose) process.stderr.write(text);
  const items = [];
  const parser = new LogParser((item) => items.push(item));
  parser.write(text);
  parser.end();
  const run = { ...interpret(items, stage), items, text, code, signal, durationMs: Math.round(performance.now() - started) };
  if (timedOut) throw new CliError(`The engine did not finish within ${timeoutMs / 1000} s (raise --timeout).\n${tail(text)}`, EXIT.load);
  if (signal || (exec && !run.ready)) {
    throw new CliError(`The engine stopped before the UI was ready (${signal ? `signal ${signal}` : `exit code ${code}`}).\n${tail(text)}`, EXIT.load);
  }
  return run;
}

/** The part of the log that explains a failed run: the panic when there is one, else the end. */
function tail(text) {
  const lines = text.trimEnd().split('\n');
  const panic = lines.findIndex((line) => /panicked at/.test(line));
  return (panic < 0 ? lines.slice(-15) : lines.slice(panic, panic + 3)).join('\n');
}

/** The addon's own calls that got a default answer. Blizzard's code makes some too; its author is not here. */
export const unmodelledCalls = (items, stage) => items.filter(({ t }) => t === 'unmodelled').map((item) => describeUnmodelled(item, stage)).filter(({ file }) => file);

/** Sorts log items into errors, blocked actions, prints and step results. */
export function interpret(items, stage) {
  const of = (type) => items.filter((item) => item.t === type);
  const errors = mergeErrors(of('lua-error').map((item) => describeError(item.text, stage)));
  const failures = of('log')
    .map((item) => /^\s*\[failure\] (.*)$/.exec(item.text)?.[1])
    .filter((failure) => failure && !/Lua error:/.test(failure)); // those are in `errors`
  const isOwn = (failure) => stage.addons.some(({ name }) => failure.replaceAll('\\', '/').includes(`/Interface/AddOns/${name}/`));
  return {
    errors: errors.filter((error) => !error.unmodelled),
    unmodelled: [...errors.filter((error) => error.unmodelled), ...unmodelledCalls(items, stage)],
    blocked: of('blocked').map((event) => describeBlocked(event, stage)),
    prints: of('print').map((event) => event.text),
    results: of('result').at(-1)?.values ?? null,
    missingApi: of('probe').at(-1)?.missing ?? [],
    defaultApi: of('probe').at(-1)?.defaults ?? [],
    failedStep: of('step').find((step) => !step.ok) ?? null,
    ready: of('ready').length > 0,
    loadFailures: failures.filter(isOwn),
    blizzardLoadFailures: failures.filter((failure) => !isOwn(failure)),
  };
}

/** Runs a chunk from `execSource({ repl: true })` in a window. */
export async function windowExec(endpoint, source, stage) {
  const items = [];
  const parser = new LogParser((item) => items.push(item));
  parser.write(await sendRequest(endpoint, { Exec: { code: source } }));
  parser.end();
  return { ...interpret(items, stage), items };
}
