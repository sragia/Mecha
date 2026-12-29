#!/usr/bin/env node
import { existsSync } from 'node:fs';
import { parseArgs } from 'node:util';
import { CLIENTS, chosenClient, withoutClient } from './src/clients.mjs';
import { withConfig } from './src/config.mjs';
import { CliError, EXIT } from './src/errors.mjs';
import { addonsFor, foldersFor, isTarget, withDownloads } from './src/targets.mjs';

const text = { type: 'string' };
const flag = { type: 'boolean' };
const client = { client: text, scenario: text, class: text, spec: text, race: text, dep: { type: 'string', multiple: true }, wtf: text, timeout: text, verbose: flag };
const window = { window: text, headless: flag };

const COMMANDS = {
  setup: { load: () => import('./src/commands/setup.mjs'), options: { client: text, json: flag }, summary: 'check and fetch what Mecha needs' },
  dev: {
    load: () => import('./src/commands/dev.mjs'), usage: '<addon path...>', summary: 'open the game window and hot reload on save',
    options: { ...client, size: text, fresh: flag, 'no-sound': flag, exec: text, 'no-panel': flag },
  },
  control: { hidden: true, load: () => import('./src/commands/control.mjs'), options: { client: text, verbose: flag }, summary: 'backend for a control window (docs/CONTROL-PROTOCOL.md)' },
  test: {
    load: () => import('./src/commands/test.mjs'), usage: '<addon path>', summary: 'run the addon\'s tests headless',
    options: { ...client, json: flag, filter: text, tests: text, watch: flag, jobs: text, shared: flag, 'allow-lua-errors': flag },
  },
  check: { load: () => import('./src/commands/check.mjs'), usage: '<addon path>', summary: 'load the addon and report errors and taint', options: { ...client, json: flag } },
  shot: {
    load: () => import('./src/commands/inspect.mjs'), usage: '<addon path>', summary: 'render the UI to an image',
    options: { ...client, output: { type: 'string', short: 'o' }, size: text, frame: text, crop: text, exec: text, delay: text, background: text, json: flag },
  },
  tree: {
    load: () => import('./src/commands/inspect.mjs'), usage: '[addon path]', summary: 'print the frame tree',
    options: { ...client, ...window, size: text, frame: text, visible: flag, details: flag, exec: text, delay: text },
  },
  lua: {
    load: () => import('./src/commands/inspect.mjs'), usage: "'<code>' [addon path]", summary: 'run Lua in the open dev window, else headless',
    options: { ...client, ...window, as: text, json: flag },
  },
  scenarios: { load: () => import('./src/commands/inspect.mjs'), summary: 'list the scenarios', options: { client: text, json: flag, timeout: text } },
};

const HELP = `Usage: mecha                 open Mecha; in an addon's folder, with that addon
       mecha <addon path...> open Mecha with these addons, loaded together
       mecha <workspace>     open addons that you saved under a name in the window
       mecha <link>          download addons from GitHub, or their newest version, and open them
       mecha --client forever ...  the same with the WoW Forever client; the window can change it too
       mecha <command> [options] [-- engine options]

These need a terminal. In the window you choose the addon, scenario, character, sound and the rest.
The commands are for scripts and coding agents:

${Object.entries(COMMANDS).filter(([, { hidden }]) => !hidden).map(([name, { usage = '', summary }]) => `  ${`${name} ${usage}`.padEnd(28)}${summary}`).join('\n')}

Client options (dev, test, check, shot, tree, lua):
  --client <name>       the client to simulate: retail (the default) or forever; also setup, or set MECHA_CLIENT
  --scenario <name>     apply a scenario after login (mecha scenarios lists them)
  --class, --spec, --race <name>
  --dep <path|name>     also load this addon; a name is looked up next to the addon (repeatable)
  --wtf <folder>        import SavedVariables from a WTF folder (read only)
  --timeout <seconds>   give up on the engine (default 120); also the async test limit is 10 simulated seconds
  --verbose             show the engine's own output
dev:    --size WxH  --fresh (forget the window's SavedVariables)  --no-sound  --no-panel  --exec <lua>
test:   --json  --filter <text>  --tests <folder>  --watch  --jobs <n>  --shared (files share a client)  --allow-lua-errors
check:  --json
shot:   -o <file>  --frame <name>  --crop frame|WxH+X+Y  --size WxH  --exec <lua>  --json
        --background <image>  a PNG or JPEG behind the UI, or black
        --delay <ms>  simulated time that passes before --exec
        The picture waits until fades and other short animations have ended. To choose the moment yourself, call
        Mecha.AdvanceTime(seconds) at the end of the code; AdvanceTime(0) takes it at once.
tree:   --frame <name>  --visible  --details  --size WxH  --exec <lua>  --window <pid>  --headless
lua:    --as <addon> (run as that addon's tainted code)  --window <pid>  --headless  --json
Lua code may be @file.

Paths are folders with a .toc, or a folder holding several, and may be more than one. The name of a workspace stands for its addons
and the choices made in it, and a link to a repository on GitHub, or a .zip file, for the addons in it. What a .toc requires is
loaded too when it lies next to the addon. Defaults come from mecha.config.json.
Exit codes: 0 ok, 1 tests failed or the addon has errors, 2 usage, 3 the engine or the UI did not load, 4 no tests found.
`;

/** Whether an argument that is not a command means a folder. A folder named like a command needs "./". */
const isPath = (text) => !text.startsWith('-') && (/[\\/~]|^\.{1,2}$/.test(text) || existsSync(text));

function parse(name, argv) {
  const command = Object.hasOwn(COMMANDS, name) && COMMANDS[name];
  if (!command) throw new CliError(`Unknown command "${name}".\n\n${HELP}`);
  const split = argv.indexOf('--');
  const own = split < 0 ? argv : argv.slice(0, split);
  let parsed;
  try {
    parsed = parseArgs({ args: own, options: { ...command.options, help: { type: 'boolean', short: 'h' } }, allowPositionals: true });
  } catch (error) {
    throw new CliError(`mecha ${name}: ${error.message}`);
  }
  const { values, positionals } = parsed;
  for (const key of ['timeout', 'jobs', 'delay']) {
    if (values[key] === undefined) continue;
    values[key] = Number(values[key]);
    if (!(values[key] > 0)) throw new CliError(`--${key} must be a positive number.`);
  }
  return { command, values: { ...values }, positionals, engineArgs: split < 0 ? [] : argv.slice(split + 1) };
}

async function main([name, ...argv]) {
  const asked = chosenClient([name ?? '', ...argv], process.env);
  if (!Object.hasOwn(CLIENTS, asked)) throw new CliError(`Unknown client "${asked}". Mecha simulates: ${Object.keys(CLIENTS).join(', ')}.`);
  // Without a command it is for the window: `mecha --client forever MyAddon`.
  if (!Object.hasOwn(COMMANDS, name ?? '')) [name, ...argv] = withoutClient([name ?? '', ...argv]).filter((item, index) => item || index);
  // Without a terminal nobody is there to look at a window: an agent or a CI job gets the help.
  const person = process.stdin.isTTY && process.stdout.isTTY;
  if (!name && person) return (await import('./src/commands/launch.mjs')).launch([]);
  if (!name || name === 'help' || name === '--help' || name === '-h') {
    process.stdout.write(HELP);
    return name ? EXIT.ok : EXIT.usage;
  }
  if (!Object.hasOwn(COMMANDS, name) && (isPath(name) || isTarget(name))) {
    const option = argv.find((item) => item.startsWith('-'));
    if (option) throw new CliError(`${option} belongs to a command, for example: mecha dev ${name} ${option}`);
    if (!person) throw new CliError(`Opening ${name} in a window needs a terminal. Use a command, for example: mecha check ${name}\n\n${HELP}`);
    return (await import('./src/commands/launch.mjs')).launch(foldersFor(await withDownloads([name, ...argv])));
  }
  const { command, values, positionals, engineArgs } = parse(name, argv);
  delete values.client; // cli/src/paths.mjs has read it
  if (values.help) {
    process.stdout.write(HELP);
    return EXIT.ok;
  }
  const code = name === 'lua' ? positionals.shift() : undefined;
  if (name === 'lua' && !code) throw new CliError("Usage: mecha lua '<code>' [addon path]");
  const { paths, options: chosen } = addonsFor(await withDownloads(positionals));
  if (values.dep) values.dep = await withDownloads(values.dep);
  const options = { ...withConfig({ ...chosen, ...values }, paths), engineArgs, code };
  return (await command.load())[name](options);
}

// Exit handlers stop the engine and remove temporary folders; a signal alone would skip them.
for (const signal of ['SIGINT', 'SIGTERM', 'SIGHUP']) process.once(signal, () => {
  // These two close the game first, so that it saves; plain `mecha` may have become `dev`.
  const [name] = process.argv.slice(2);
  if (!name || ['dev', 'control'].includes(name) || !Object.hasOwn(COMMANDS, name)) return;
  process.exit(130);
});
// A closed pipe (`mecha tree | head`) is a normal way to stop.
process.stdout.on('error', (error) => process.exit(error.code === 'EPIPE' ? 0 : 1));

try {
  process.exitCode = await main(process.argv.slice(2));
} catch (error) {
  if (!(error instanceof CliError)) throw error;
  process.stderr.write(`${error.message}\n`);
  process.exitCode = error.exitCode;
}
