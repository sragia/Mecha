import { spawn } from 'node:child_process';
import { closeSync, existsSync, mkdirSync, openSync, readFileSync, writeFileSync } from 'node:fs';
import { availableParallelism, constants, setPriority } from 'node:os';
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

/** Starts one headless engine command. Stdout and stderr share one file, so events and errors stay in order. */
async function startEngine(stage, command, { exec, options, label, timeoutMs }) {
  const engine = requireEngine();
  const args = ['--session-wtf-path', path.join(stage.sessionWtf, label), ...engineFlags(options)];
  if (exec) {
    const file = path.join(stage.root, `${label}.lua`);
    writeFileSync(file, exec);
    args.push('--exec-lua', `@${file}`);
  }
  args.push(...command);
  const logFile = path.join(stage.root, `${label}.log`);
  const log = openSync(logFile, 'a');
  const started = performance.now();
  // The client ends when this pipe closes, also when this program is killed and cannot end it.
  const env = { ...engineEnv(stage, options), WOW_SIM_END_WITH_STDIN: '1' };
  const child = trackChild(spawn(engine, args, { env, stdio: ['pipe', log, log] }));
  child.stdin?.on('error', () => {});
  closeSync(log);
  yieldToOthers(child);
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
  return { text: readFileSync(logFile, 'utf8'), code, signal, timedOut, durationMs: Math.round(performance.now() - started) };
}

/** Clients without a window work in the background: the programs that a person uses go first. */
function yieldToOthers(child) {
  try {
    if (child.pid) setPriority(child.pid, constants.priority.PRIORITY_BELOW_NORMAL);
  } catch {
    // It has ended already, or the system does not allow it.
  }
}

function readRun(stage, { text, code, signal, timedOut, durationMs }, { exec, options, timeout }) {
  if (options.verbose) process.stderr.write(text);
  const items = [];
  const parser = new LogParser((item) => items.push(item));
  parser.write(text);
  parser.end();
  const run = { ...interpret(items, stage), items, text, code, signal, durationMs };
  if (timedOut) throw new CliError(`The engine did not finish within ${timeout} s (raise --timeout).\n${tail(text)}`, EXIT.load);
  if (signal || (exec && !run.ready)) {
    throw new CliError(`The engine stopped before the UI was ready (${signal ? `signal ${signal}` : `exit code ${code}`}).\n${tail(text)}`, EXIT.load);
  }
  return run;
}

/** Each client takes a gigabyte of memory. Copies share most of theirs. */
export const CLIENTS_AT_A_TIME = 4;
export const COPIES_AT_A_TIME = Math.min(8, Math.max(CLIENTS_AT_A_TIME, Math.floor(availableParallelism() / 2)));

const timeoutOf = (options) => options.timeout ?? 120;

/** Runs one headless engine command and returns what it reported. */
export async function runEngine(stage, command, { exec, options = {}, label = 'run' } = {}) {
  const timeout = timeoutOf(options);
  const ended = await startEngine(stage, command ?? ['dump-tree', '--filter', NEVER], { exec, options, label, timeoutMs: timeout * 1000 });
  return readRun(stage, ended, { exec, options, timeout });
}

/**
 * Runs each test file of an addon in the stage in a fresh client, and returns what each reported.
 * The client loads once; each file then gets a copy of that process. Where the system cannot copy
 * it, each file starts its own client.
 */
export async function runTestFiles(stage, addon, files, { exec, options = {} }) {
  if (process.env.MECHA_COPIES !== '0') {
    const runs = await runInCopies(stage, addon, files, { exec, options, jobs: options.jobs ?? COPIES_AT_A_TIME });
    if (runs) return runs;
  }
  return pool(files, options.jobs ?? CLIENTS_AT_A_TIME, (file) => runEngine(stage, ['run-tests', addon, '--file', file], { exec, options, label: path.basename(file, '.lua') }));
}

async function runInCopies(stage, addon, files, { exec, options, jobs }) {
  const timeout = timeoutOf(options);
  const folder = path.join(stage.root, 'copies');
  mkdirSync(folder, { recursive: true });
  const command = ['run-tests', addon, '--copies', folder, '--jobs', String(jobs), '--copy-timeout', String(Math.ceil(timeout))];
  // The engine ends a copy that takes too long; this limit is for the engine itself.
  const timeoutMs = timeout * 1000 * (1 + Math.ceil(files.length / jobs));
  const loaded = await startEngine(stage, command, { exec, options, label: 'loaded', timeoutMs });
  if (/^The client could not be copied: /m.test(loaded.text)) return null;
  return files.map((file) => {
    const read = (extension) => {
      const name = path.join(folder, `${path.basename(file, '.lua')}.${extension}`);
      return existsSync(name) ? readFileSync(name, 'utf8') : null;
    };
    const exit = read('exit');
    // Without an exit code, the engine ended before this copy did.
    const own = exit === null ? {} : { code: Number(exit), timedOut: exit === 'timeout' };
    return readRun(stage, { ...loaded, ...own, text: loaded.text + (read('log') ?? '') }, { exec, options, timeout });
  });
}

/** Calls `run` for every item, `jobs` at a time. */
export async function pool(items, jobs, run) {
  const results = [];
  let next = 0;
  await Promise.all(
    Array.from({ length: Math.min(jobs, items.length) }, async () => {
      while (next < items.length) {
        const index = next++;
        results[index] = await run(items[index], index);
      }
    }),
  );
  return results;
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
