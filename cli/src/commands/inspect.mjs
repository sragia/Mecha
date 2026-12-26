import { copyFileSync, existsSync, mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import path from 'node:path';
import { resolveAddons } from '../config.mjs';
import { sendRequest } from '../control.mjs';
import { runEngine, windowExec } from '../engine.mjs';
import { CliError, EXIT } from '../errors.mjs';
import { execSource } from '../execlua.mjs';
import { describeUnmodelled } from '../log.mjs';
import { blockedLines, errorLines, json, print, red, unmodelledLines } from '../report.mjs';
import { cropImage, decodePng, encodePng } from '../png.mjs';
import { findSession } from '../session.mjs';
import { Stage } from '../stage.mjs';

const DEFAULT_SIZE = { width: 1600, height: 1200 };

const readCode = (code) => {
  if (!code?.startsWith('@')) return code;
  const file = path.resolve(code.slice(1));
  if (!existsSync(file)) throw new CliError(`No such file: ${file}`);
  return readFileSync(file, 'utf8');
};

/** Runs `use` with a stage of the addons on the command line. */
async function withStage(options, use) {
  const { addons, dependencies } = resolveAddons(options, { required: false });
  const stage = new Stage([...addons, ...dependencies]);
  try {
    return await use(stage);
  } finally {
    stage.remove();
  }
}

/** The window to talk to: --window, else the newest `mecha dev` window unless an addon path or --headless asks otherwise. */
function pickWindow(options) {
  if (options.headless || (options.pathsGiven && !options.window)) return null;
  const session = findSession(options.window);
  if (!session && options.window) throw new CliError(`No mecha dev window with pid ${options.window}.`);
  return session;
}

function requireSteps(run) {
  if (!run.failedStep) return;
  const { name, message } = run.failedStep;
  throw new CliError(`${name === 'exec' ? 'Lua error' : name}: ${message}`, name === 'exec' ? EXIT.failed : EXIT.load);
}

function printDiagnostics(run) {
  const own = run.errors.filter(({ origin }) => origin !== 'blizzard');
  const lines = [...own.flatMap((error) => errorLines(error, { stack: false })), ...blockedLines(run.blocked.filter((item) => item.origin === 'addon'))];
  if (lines.length) process.stderr.write(`${lines.join('\n')}\n`);
  return own;
}

/** What the code given on the command line printed. A headless run also reports the prints of the addon's startup and has steps before and after the code. */
function printsOf(run, kind = 'print') {
  const steps = run.items.flatMap((item, index) => (item.t === 'step' ? [index] : []));
  const own = steps.findIndex((index) => run.items[index].name === 'exec');
  return run.items.slice((steps[own - 1] ?? -1) + 1, steps[own + 1]).filter((item) => item.t === kind).map((item) => item.text);
}

// Rectangles in the 0,0 = top left pixels of the image. GetRect counts from the bottom left in the
// frame's own scale, and the screen is UIParent's parent.
const rectSource = (name) => `
  local frame = _G[${JSON.stringify(name)}]
  if type(frame) ~= "table" or not frame.GetRect then error("there is no frame named ${name}", 0) end
  local left, bottom, width, height = frame:GetRect()
  if not left then error("${name} has no position (no anchors, or no size)", 0) end
  local scale, screen = frame:GetEffectiveScale(), WorldFrame:GetHeight() * WorldFrame:GetEffectiveScale()
  emit({ t = "rect", left = left * scale, top = screen - (bottom + height) * scale, width = width * scale,
    height = height * scale, screen = screen, visible = frame:IsVisible() and true or false })`;

export async function shot(options) {
  if (!options.output) throw new CliError('Give the image file: mecha shot <addon path> -o file.png');
  const output = path.resolve(options.output);
  const extension = path.extname(output).toLowerCase();
  if (extension !== '.png' && extension !== '.webp') throw new CliError('-o must end in .png or .webp.');
  if (options.background && options.background !== 'black' && !existsSync(options.background)) throw new CliError(`${options.background} does not exist.`);
  const cropToFrame = options.crop === 'frame';
  if (cropToFrame && !options.frame) throw new CliError('--crop frame needs --frame <name>.');
  const rectangle = options.crop && !cropToFrame ? /^(\d+)x(\d+)\+(\d+)\+(\d+)$/.exec(options.crop) : null;
  if (options.crop && !cropToFrame && !rectangle) throw new CliError('--crop is "frame" or WxH+X+Y.');
  if (cropToFrame && extension !== '.png') throw new CliError('--crop frame writes .png files only.');
  const { width, height } = options.size ?? DEFAULT_SIZE;
  const code = readCode(options.exec);
  // Code that moves the time chooses the moment of the picture itself.
  const settle = !/\bMecha\s*\.\s*(AdvanceTime|WaitForEvent|FinishAnimations)\b/.test(code ?? '');

  return withStage(options, async (stage) => {
    const temporary = path.join(stage.root, `shot${extension}`);
    const command = ['screenshot', '--output', temporary, '--width', String(width), '--height', String(height)];
    if (extension === '.png') command.push('--png');
    else command.push('--quality', '90');
    if (options.frame && !cropToFrame) command.push('--filter', options.frame);
    if (rectangle) command.push('--crop', options.crop);
    const run = await runEngine(stage, command, {
      exec: execSource({ scenario: options.scenario, code, settle, extra: options.frame && rectSource(options.frame) }),
      options,
    });
    requireSteps(run);
    if (run.code !== 0 || !existsSync(temporary)) throw new CliError(`The engine wrote no image.\n${run.text.trimEnd().split('\n').slice(-5).join('\n')}`, EXIT.load);
    const rect = run.items.find((item) => item.t === 'rect');
    if (rect && !rect.visible) process.stderr.write(`warning: ${options.frame} is hidden, so it is not in the image\n`);
    mkdirSync(path.dirname(output), { recursive: true });
    if (cropToFrame) {
      const scale = height / rect.screen;
      const area = { x: rect.left * scale, y: rect.top * scale, width: rect.width * scale, height: rect.height * scale };
      const cropped = cropImage(decodePng(readFileSync(temporary)), area);
      if (!cropped) throw new CliError(`${options.frame} is off screen.`, EXIT.failed);
      writeFileSync(output, encodePng(cropped));
    } else copyFileSync(temporary, output);
    const errors = printDiagnostics(run);
    const prints = options.exec ? printsOf(run) : [];
    if (options.json) json({ ok: !errors.length, output, frame: options.frame ?? null, rect: rect ?? null, prints, errors, blocked: run.blocked });
    else print([...prints, output]);
    return errors.length ? EXIT.failed : EXIT.ok;
  });
}

export async function tree(options) {
  const session = pickWindow(options);
  if (session) {
    const answer = await sendRequest(session.endpoint, {
      DumpTree: { filter: options.frame ?? null, filter_key: null, visible_only: Boolean(options.visible), verbose: Boolean(options.details) },
    });
    print(answer.trimEnd() || 'No frame matches.');
    return EXIT.ok;
  }
  const { width, height } = options.size ?? DEFAULT_SIZE;
  return withStage(options, async (stage) => {
    const command = ['dump-tree', '--width', String(width), '--height', String(height)];
    if (options.frame) command.push('--filter', options.frame);
    if (options.visible) command.push('--visible-only');
    if (options.details) command.push('--verbose');
    const run = await runEngine(stage, command, { exec: execSource({ scenario: options.scenario, code: readCode(options.exec) }), options });
    requireSteps(run);
    const body = run.text.split('=== Frame Tree ===\n')[1]?.split(/^Lua error/m)[0].trim();
    printDiagnostics(run);
    print([...(options.exec ? printsOf(run) : []), body || 'No frame matches.']);
    return body ? EXIT.ok : EXIT.failed;
  });
}

export async function lua(options) {
  const code = readCode(options.code);
  const session = pickWindow(options);
  if (session) return showResult(await windowExec(session.endpoint, execSource({ library: false, code, taintAs: options.as, repl: true })), options, true);
  return withStage(options, async (stage) =>
    showResult(await runEngine(stage, null, { exec: execSource({ scenario: options.scenario, code, taintAs: options.as }), options }), options),
  );
}

function showResult(run, options, viaWindow = false) {
  const prints = printsOf(run, viaWindow ? 'log' : 'print'); // through a window, print output arrives as plain lines
  const failed = run.failedStep;
  // Errors in the timers, events and scripts of the given code.
  const later = run.errors.some(({ origin }) => origin === 'code');
  // Only what the given code called: a value that is a default must not pass for an answer of the game.
  const called = run.items.filter(({ t, source }) => t === 'unmodelled' && source === 'lua');
  const defaults = [...new Map(called.map((item) => [item.name, describeUnmodelled(item)])).values()];
  if (options.json) {
    json({ ok: !failed && !later, values: run.results ?? [], prints, error: failed && { message: failed.message, stack: failed.stack }, errors: run.errors, blocked: run.blocked, unmodelledCalls: defaults });
  } else {
    if (prints.length) print(prints);
    if (run.results?.length) print(run.results);
    printDiagnostics(run);
    if (defaults.length) process.stderr.write(`${unmodelledLines(defaults).join('\n')}\n`);
    if (failed) process.stderr.write(`${red('error')} ${failed.message}\n`);
  }
  return failed || later ? EXIT.failed : EXIT.ok;
}

export async function scenarios(options) {
  return withStage({ ...options, paths: [], dependencies: [] }, async (stage) => {
    const extra = `
      local found = {}
      for key, item in pairs(Mecha.ListScenarios()) do
        if type(item) == "table" then found[#found + 1] = { name = item.name or tostring(key), description = item.description or "" }
        else found[#found + 1] = { name = type(item) == "string" and type(key) == "number" and item or tostring(key), description = type(key) == "string" and tostring(item) or "" } end
      end
      table.sort(found, function(a, b) return a.name < b.name end)
      emit({ t = "scenarios", found = found })`;
    const run = await runEngine(stage, null, { exec: execSource({ extra }), options });
    requireSteps(run);
    const { found } = run.items.find((item) => item.t === 'scenarios');
    const width = Math.max(0, ...found.map(({ name }) => name.length));
    if (options.json) json(found);
    else print(found.map(({ name, description }) => `${name.padEnd(width)}  ${description}`.trimEnd()));
    return EXIT.ok;
  });
}
