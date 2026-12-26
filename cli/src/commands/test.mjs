import { readFileSync, readdirSync, statSync, watch as watchFolder } from 'node:fs';
import path from 'node:path';
import { inspectAddon } from '../addons.mjs';
import { apiReferences } from '../api.mjs';
import { resolveAddons } from '../config.mjs';
import { runEngine, unmodelledCalls as callsWithoutModel } from '../engine.mjs';
import { CliError, EXIT } from '../errors.mjs';
import { driverSource, execSource } from '../execlua.mjs';
import { describeError, shortPath } from '../log.mjs';
import { TARGET } from '../paths.mjs';
import { blockedLines, dim, errorLines, green, json, print, problemLine, red, seconds, unmodelledLines, yellow } from '../report.mjs';
import { Stage } from '../stage.mjs';

const RUNNER = 'MechaTestRun';
const ASYNC_TIMEOUT = 10;
const MAX_JOBS = 4;

export async function test(options) {
  return options.watch ? watchTests(options) : runOnce(options);
}

/** Test files are *.lua anywhere in the tests folder. Names starting with "_" are helpers, not tests. */
function collectTests(addons, folder) {
  const found = [];
  for (const addon of folder ? addons.slice(0, 1) : addons) {
    const root = folder ? path.resolve(folder) : path.join(addon.dir, 'tests');
    if (!statSync(root, { throwIfNoEntry: false })?.isDirectory()) {
      if (folder) throw new CliError(`Not a folder: ${root}`);
      continue;
    }
    for (const relative of readdirSync(root, { recursive: true }).sort()) {
      if (!/\.lua$/i.test(relative) || path.basename(relative).startsWith('_')) continue;
      const file = path.join(root, relative);
      // Mecha takes the owning addon from ".../<addon>/tests/<file>.lua", so subfolders become part of the name.
      const chunk = `Interface/AddOns/${addon.name}/tests/${relative.split(path.sep).join('.')}`;
      found.push({ id: file, addon: addon.name, chunk, source: readFileSync(file, 'utf8') });
    }
  }
  return found;
}

function shard(files, { shared, jobs = MAX_JOBS }) {
  if (!shared) return files.map((file) => [file]);
  const shards = Array.from({ length: Math.min(jobs, files.length) }, () => []);
  files.forEach((file, index) => shards[index % shards.length].push(file));
  return shards;
}

async function runShards(shards, jobs, run) {
  const results = [];
  let next = 0;
  await Promise.all(
    Array.from({ length: Math.min(jobs, shards.length) }, async () => {
      while (next < shards.length) {
        const index = next++;
        results[index] = await run(shards[index], index);
      }
    }),
  );
  return results;
}

async function runOnce(options) {
  const { addons, dependencies } = resolveAddons(options);
  const files = collectTests(addons, options.tests);
  if (!files.length) {
    const where = options.tests ? path.resolve(options.tests) : addons.map((addon) => path.join(addon.dir, 'tests')).join(', ');
    throw new CliError(`No tests found: no .lua files in ${where}`, EXIT.noTests);
  }
  const inspections = addons.map((addon) => ({ addon, ...inspectAddon(addon) }));
  const api = apiReferences(inspections);
  const stage = new Stage([...addons, ...dependencies], { accessTables: true });
  const started = performance.now();
  try {
    const shards = shard(files, options);
    const exec = execSource({ scenario: options.scenario, probe: api.names });
    shards.forEach((part, index) => {
      const source = driverSource({ files: part, filter: options.filter ?? '', timeout: ASYNC_TIMEOUT });
      stage.addAddon(`${RUNNER}${index}`, { 'tests/driver.lua': source }, '');
    });
    const runs = await runShards(shards, options.jobs ?? MAX_JOBS, (part, index) =>
      runEngine(stage, ['run-tests', `${RUNNER}${index}`], { exec, options, label: `test${index}` }).then((run) => ({ part, run })),
    );
    const report = buildReport({ runs, stage, files, options, addons, api, inspections });
    report.durationMs = Math.round(performance.now() - started);
    const code = exitCode(report);
    report.ok = code === EXIT.ok;
    if (options.json) json(report);
    else print(render(report));
    return code;
  } finally {
    stage.remove();
  }
}

/** Resolves chunk names of test files, which are not part of the stage. */
function testLocator(stage, files) {
  const byChunk = new Map(files.map((file) => [file.chunk.toLowerCase(), file]));
  return {
    addons: stage.addons,
    locate(reference) {
      const suffix = reference.replace(/^\.\.\./, '').toLowerCase();
      const hits = [...byChunk].filter(([chunk]) => chunk.endsWith(suffix) || suffix.endsWith(chunk));
      if (hits.length === 1) return { addon: hits[0][1].addon, path: path.relative(path.dirname(path.dirname(hits[0][1].id)), hits[0][1].id), file: hits[0][1].id };
      return stage.locate(reference);
    },
    locateScript: (...script) => stage.locateScript(...script),
  };
}

function buildReport({ runs, stage, files, options, addons, api, inspections }) {
  const locator = testLocator(stage, files);
  const tests = [];
  const fileErrors = [];
  const errors = [];
  const blocked = [];
  const unmodelledCalls = [];
  for (const { part, run } of runs) {
    const { inTests, outside } = splitItems(run.items);
    const describe = (message, stack) => describeError(`${message}\nstack traceback:\n${stack ?? ''}`, locator);
    for (const { start, end, items } of inTests) {
      const during = items.filter((item) => item.t === 'lua-error').map((item) => describeError(item.text, locator));
      const raised = dedupe(during.filter((error) => error.origin === 'addon' && !error.unmodelled));
      const unmodelled = dedupe([...during.filter((error) => error.unmodelled), ...callsWithoutModel(items, locator)]);
      const problem = end ? (end.ok ? null : describe(end.message, end.stack)) : { message: 'the engine stopped during this test', stack: [] };
      const fromHandler = !problem && !options['allow-lua-errors'] ? raised[0] : null;
      const cause = problem ?? fromHandler;
      tests.push({
        name: start.name,
        file: start.file,
        line: cause?.file === start.file ? cause.line : null,
        status: cause ? 'failed' : 'passed',
        message: cause ? (fromHandler ? `Lua error during the test: ${cause.message}` : cause.message) : null,
        stack: cause?.stack ?? [],
        durationMs: end ? Math.round(end.ms * 100) / 100 : null,
        luaErrors: raised,
        blocked: items.filter((item) => item.t === 'blocked').map((item) => describeBlockedIn(item, locator)),
        unmodelled,
        output: items.filter((item) => item.t === 'print').map((item) => item.text),
      });
      unmodelledCalls.push(...unmodelled);
      errors.push(...during);
    }
    for (const item of outside) {
      if (item.t === 'file-error') fileErrors.push({ file: item.file, ...pick(describe(item.message, item.stack)) });
    }
    const planned = run.items.find((item) => item.t === 'planned')?.count;
    if (planned === undefined) fileErrors.push({ file: part[0].id, message: 'the engine stopped before the tests started', line: null, stack: [] });
    else if (planned !== inTests.length) {
      fileErrors.push({ file: part[0].id, message: `${planned - inTests.length} of ${planned} tests did not run`, line: null, stack: [] });
    }
    if (run.failedStep) fileErrors.push({ file: null, message: `${run.failedStep.name}: ${run.failedStep.message}`, line: null, stack: [] });
    const loadItems = outside.filter((item) => item.t === 'lua-error').map((item) => describeError(item.text, locator));
    errors.push(...loadItems);
    unmodelledCalls.push(...loadItems.filter((error) => error.unmodelled), ...callsWithoutModel(outside, locator));
    blocked.push(...outside.filter((item) => item.t === 'blocked').map((item) => describeBlockedIn(item, locator)));
  }
  const testErrors = new Set(tests.flatMap((item) => item.luaErrors.map((error) => error.message)));
  const real = dedupe(errors.filter((error) => !error.unmodelled));
  const passed = tests.filter(({ status }) => status === 'passed').length;
  return {
    ok: false,
    client: `${TARGET.version}.${TARGET.build}`,
    addons: addons.map(({ name, dir }) => ({ name, dir })),
    scenario: options.scenario ?? null,
    summary: { total: tests.length, passed, failed: tests.length - passed, files: files.length },
    tests,
    fileErrors: uniqueBy(fileErrors, (item) => `${item.file}${item.message}`),
    problems: inspections.flatMap(({ problems }) => problems),
    // Errors outside any test: while the addon loaded, or while a test file did.
    luaErrors: real.filter((error) => error.origin === 'addon' && !testErrors.has(error.message)),
    blocked,
    unmodelledCalls: dedupe(unmodelledCalls),
    unmodelledApi: api.classify({ missingApi: allOf(runs, 'missingApi'), defaultApi: allOf(runs, 'defaultApi') }).unmodelled,
    noise: { errors: real.filter((error) => error.origin !== 'addon') },
  };
}

const allOf = (runs, key) => [...new Set(runs.flatMap(({ run }) => run[key]))];
const pick = ({ message, line, stack }) => ({ message, line, stack });

function describeBlockedIn(item, locator) {
  const { t, stack, ...rest } = item;
  const described = describeError(`${item.action}\nstack traceback:\n${stack ?? ''}`, locator);
  return { ...rest, kind: /FORBIDDEN/.test(item.event) ? 'forbidden' : 'blocked', file: described.file, path: described.path, line: described.line, stack: described.stack };
}

function uniqueBy(items, key) {
  return [...new Map(items.map((item) => [key(item), item])).values()];
}

const dedupe = (errors) => uniqueBy(errors, (error) => `${error.message}|${error.path}|${error.line}`);

/** Groups log items by the test that was running when they were written. */
function splitItems(items) {
  const inTests = [];
  const outside = [];
  let current = null;
  for (const item of items) {
    if (item.t === 'test-start') {
      current = { start: item, end: null, items: [] };
      inTests.push(current);
    } else if (item.t === 'test-end') {
      current.end = item;
      current = null;
    } else (current?.items ?? outside).push(item);
  }
  return { inTests, outside };
}

function exitCode(report) {
  if (report.fileErrors.length || report.problems.length || report.luaErrors.length) return EXIT.load;
  if (report.summary.failed) return EXIT.failed;
  return report.summary.total ? EXIT.ok : EXIT.noTests;
}

function render(report) {
  const lines = [];
  for (const file of new Set(report.tests.map((item) => item.file))) {
    lines.push(shortPath(file));
    for (const item of report.tests.filter((candidate) => candidate.file === file)) {
      const time = item.durationMs === null ? '' : dim(` ${item.durationMs.toFixed(1)} ms`);
      lines.push(`  ${item.status === 'passed' ? green('pass') : red('FAIL')} ${item.name}${time}`);
      if (item.status === 'failed') {
        lines.push(`    ${item.message}`, ...item.stack.slice(0, 8).map((line) => dim(`      ${line}`)));
        lines.push(...item.output.slice(-10).map((line) => dim(`      print: ${line}`)));
      }
      lines.push(...blockedLines(item.blocked).map((line) => `    ${line}`));
      lines.push(...unmodelledLines(item.unmodelled).map((line) => `    ${line}`));
    }
  }
  lines.push(...report.problems.map(problemLine));
  lines.push(...report.fileErrors.flatMap((item) => [`${red('error')} ${item.file ? shortPath(item.file) : 'client'}${item.line ? `:${item.line}` : ''}: ${item.message}`, ...item.stack.slice(0, 5).map((line) => dim(`    ${line}`))]));
  if (report.luaErrors.length) lines.push('Lua errors outside the tests (loading):', ...report.luaErrors.flatMap((error) => errorLines(error, { stack: false })));
  lines.push(...blockedLines(report.blocked));
  if (report.unmodelledApi.length) {
    lines.push(yellow(`${report.unmodelledApi.length} API functions this addon mentions are not simulated and give default answers: ${report.unmodelledApi.slice(0, 5).map(({ name }) => name).join(', ')}${report.unmodelledApi.length > 5 ? ', ... (--json lists all)' : ''}`));
  }
  const { total, passed, failed, files } = report.summary;
  if (!total) lines.push('No tests ran: the files register none, or --filter matches none.');
  lines.push(`${report.ok ? green('ok') : red('failed')} ${total} tests, ${passed} passed, ${failed} failed in ${files} file(s), ${seconds(report.durationMs)}`);
  return lines;
}

async function watchTests(options) {
  const { addons, dependencies } = resolveAddons(options);
  const folders = [...new Set([...addons, ...dependencies].map(({ dir }) => dir).concat(options.tests ? [path.resolve(options.tests)] : []))];
  let pending = true;
  let running = false;
  const run = async () => {
    if (running) return;
    running = true;
    while (pending) {
      pending = false;
      try {
        await runOnce(options);
      } catch (error) {
        if (!(error instanceof CliError)) throw error;
        print(error.message);
      }
      print(dim('Waiting for changes. Ctrl+C stops.'));
    }
    running = false;
  };
  let timer;
  for (const folder of folders) {
    watchFolder(folder, { recursive: true }, (_, name) => {
      if (name && /(^|[\\/])\./.test(name)) return;
      clearTimeout(timer);
      timer = setTimeout(() => {
        pending = true;
        run();
      }, 100);
    });
  }
  await run();
  return new Promise((resolve) => process.once('SIGINT', () => resolve(EXIT.ok)));
}
