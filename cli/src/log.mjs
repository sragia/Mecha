import path from 'node:path';
import { parseScriptName } from './xmlscripts.mjs';

const EVENT = '@@MECHA ';
const TIMESTAMP = /^\[\s*\d+\.\d+s\]/;
const ENGINE_LINES = /^(QuadBatch:|Saved \d|CASC|asset-cache|Running \d|=== |  \x1b\[)/;
const LOCATION = /((?:\.\.\.|Interface[\\/]AddOns[\\/])[^\s:'"<>\]]*?\.(?:lua|xml)):(\d+)/i;
/** The code of `mecha lua` and `--exec`: where its error is, and its functions on the stack. */
const GIVEN_CODE = /^lua:(\d+): /;
const GIVEN_FUNCTION = /^\[=lua\]:(\d+): in function/;
const INTERNAL_FRAME = /^\s*=?(?:\(string\):|\[C\]:+ in function 'native_xpcall'|[([]tail call[)\]]|generated\/|\[C\]: \?|\?: \?|\[C\]:: )/;
const LUA_ERROR = /^Lua error(?: suppressed (\d+) additional times)?: /;
const UNMODELLED_CALL = /^\[unmodelled\] (\S.*?) called from (.+):(\d+)$/;
const UNMODELLED = /not modell?ed|unmodell?ed|not implemented by the simulator/i;

/** Splits engine output into Mecha events, Lua error texts and everything else. Feed it chunks in order. */
export class LogParser {
  constructor(onItem) {
    this.onItem = onItem;
    this.rest = '';
    this.error = null;
  }

  write(chunk) {
    const lines = (this.rest + chunk).split(/\r?\n/);
    this.rest = lines.pop();
    for (const line of lines) this.line(line);
  }

  end() {
    if (this.rest) this.line(this.rest);
    this.rest = '';
    this.flushError();
  }

  flushError() {
    if (!this.error) return;
    const text = this.error.join('\n').trim();
    this.error = null;
    this.onItem({ t: 'lua-error', text });
  }

  line(line) {
    const at = line.indexOf(EVENT);
    if (at >= 0) {
      this.flushError();
      if (at > 0) this.onItem({ t: 'log', text: line.slice(0, at) });
      try {
        this.onItem(JSON.parse(line.slice(at + EVENT.length)));
      } catch {
        this.onItem({ t: 'log', text: line });
      }
    } else if (UNMODELLED_CALL.test(line)) {
      this.flushError();
      const [, name, source, number] = UNMODELLED_CALL.exec(line);
      this.onItem({ t: 'unmodelled', name, source, line: Number(number) });
    } else if (LUA_ERROR.test(line)) {
      this.flushError();
      this.error = [line];
    } else if (this.error && line !== '' && !TIMESTAMP.test(line) && !ENGINE_LINES.test(line)) {
      this.error.push(line);
    } else {
      this.flushError();
      if (line) this.onItem({ t: 'log', text: line });
    }
  }
}

/** Drops the engine's, the bridge's and the test runner's own frames. */
function cleanStack(stack) {
  // debugstack writes [file]:line, tracebacks write file:line.
  const lines = stack.replace(/\[((?:\.\.\.|Interface[\\/])[^\]\n]*)\]/g, '$1').split('\n').map((line) => line.trim());
  const driver = lines.findIndex((line) => line.includes('/tests/driver.lua'));
  const own = (driver < 0 ? lines : lines.slice(0, driver)).filter(
    (line) => line && !INTERNAL_FRAME.test(line) && !/^stack traceback:|AddOns\/(?:TestFramework|!Mecha)\//.test(line),
  );
  while (/^\[C\]: in function '(error|xpcall|pcall|securecall)'/.test(own.at(-1))) own.pop();
  while (/^\[C\]: in function 'error'/.test(own[0])) own.shift();
  return own;
}

/**
 * One engine error text as `{ message, addon, file, path, line, origin, unmodelled, stack }`.
 * `origin` is "addon" when the addon's code raised it or is on the stack, "code" for a function of the code on the command
 * line, "blizzard" otherwise.
 */
export function describeError(text, stage) {
  let body = text.replace(LUA_ERROR, '');
  for (let previous; previous !== body; ) {
    previous = body;
    body = body.replace(/^(?:Lua error|runtime error): /i, '').replace(/^@?Interface[\\/]\S+?\.(?:lua|xml): (?=Lua error)/i, '');
  }
  const split = body.search(/\n\s*(stack traceback:|\?: \?|=|\[=lua\]:|\[\*[^\]\n]+\]:|\[C\]:|\[tail call\]:|\[string "|\[?Interface\/|\t)/);
  const head = (split < 0 ? body : body.slice(0, split)).trim();
  const stack = split < 0 ? [] : cleanStack(body.slice(split));

  const handler = /^\[(\w+)\] frame=(\S+) (?:addon=(\S+) )?(?:source=@?(\S+): )?/.exec(head) ?? /^\[(On\w+)\] (\S+): /.exec(head);
  let message = handler ? head.slice(handler[0].length) : head;
  // An error in a script of an XML file: the message starts with its name, which can be cut, or the stack does.
  const named = parseScriptName(message);
  if (named) message = message.slice(named.text.length);
  const script = named && !named.file.startsWith('...') ? named : /^\[string /.test(message) ? parseScriptName(stack[0] ?? '') : named;
  if (script && !named) message = message.replace(/^\[string "[^\n]*?"\]:\d+: /, '');
  const inXml = script && stage?.locateScript?.(script, message);

  const location = script ? null : LOCATION.exec(message.slice(0, 300)) ?? LOCATION.exec(stack.join('\n'));
  if (location && message.startsWith(location[0])) message = message.slice(location[0].length).replace(/^:\s*/, '');

  // The engine counts Lua instructions, at an estimated rate; the game measures time.
  if (/script ran too long$/.test(message)) message += ' (the simulator\'s time limit is an estimate; the game\'s may differ)';

  const given = GIVEN_CODE.exec(message) ?? stack.map((line) => GIVEN_FUNCTION.exec(line)).find(Boolean);
  if (GIVEN_CODE.test(message)) message = message.replace(GIVEN_CODE, '');

  const own = inXml ?? (location && stage?.locate(location[1]));
  const frames = [handler?.[4] ?? '', ...stack].map((line) => LOCATION.exec(line) ?? LOCATION.exec(`${line}:0`));
  const onStack = own ?? frames.map((match) => match && stage?.locate(match[1])).find(Boolean) ?? stack.map((line) => scriptOnStack(line, stage)).find(Boolean);
  const mentioned = stage?.addons.find(
    ({ name }) => handler?.[3] === name || message.toLowerCase().replaceAll('\\', '/').includes(`interface/addons/${name.toLowerCase()}/`),
  );
  const owner = onStack?.addon ?? mentioned?.name;
  const blizzard = /AddOns[\\/](Blizzard_\w+)/i.exec(location?.[1] ?? '')?.[1] ?? handler?.[3];
  return {
    message,
    addon: owner ?? blizzard ?? null,
    origin: owner ? 'addon' : given ? 'code' : 'blizzard',
    file: own?.file ?? null,
    path: own ? `${own.addon}/${own.path}` : location?.[1] ?? script?.file ?? (given ? 'lua' : null),
    line: inXml ? inXml.line : location ? Number(location[2]) : script ? script.element : given ? Number(given[1]) : null,
    handler: handler ? `${handler[1]} of ${handler[2]}` : null,
    unmodelled: UNMODELLED.test(message),
    stack,
    // How many reports this stands for: at the end the engine sums up what it stopped printing.
    count: Number(LUA_ERROR.exec(text)?.[1] ?? 1),
  };
}

function scriptOnStack(line, stage) {
  const script = parseScriptName(line);
  return script && stage?.locateScript?.(script);
}

/** The engine reports most errors twice, raw and through Blizzard's error handler. */
export function mergeErrors(errors) {
  const merged = new Map();
  for (const error of errors) {
    const key = `${error.message}\n${error.path}:${error.line}`;
    const known = merged.get(key);
    if (!known) {
      merged.set(key, { ...error, reports: error.count });
      continue;
    }
    known.reports += error.count;
    if (known.origin !== 'addon' && error.origin === 'addon') Object.assign(known, { origin: 'addon', addon: error.addon });
    if (error.stack.length > known.stack.length) known.stack = error.stack;
    known.handler ??= error.handler;
  }
  return [...merged.values()].map(({ reports, count, ...error }) => ({ ...error, count: Math.ceil(reports / 2) }));
}

/** A call that Mecha answered with a default, because it does not simulate the function or some of its fields. */
export function describeUnmodelled({ name, source, line }, stage) {
  const own = stage?.locate(source);
  const [api, fields] = name.split(': ');
  return {
    api,
    message: fields ? `${api} gave default values for ${fields}` : `${api} gave a default answer`,
    addon: own?.addon ?? null,
    file: own?.file ?? null,
    path: own ? `${own.addon}/${own.path}` : source,
    line,
  };
}

export function describeBlocked(event, stage) {
  const stack = cleanStack(event.stack ?? '');
  let own = null;
  for (const line of stack) {
    const match = LOCATION.exec(line);
    const at = match && stage?.locate(match[1]);
    if (!at) continue;
    own = { match, at };
    break;
  }
  return {
    kind: /FORBIDDEN/.test(event.event) ? 'forbidden' : 'blocked',
    event: event.event,
    addon: event.addon ?? null,
    action: event.action,
    origin: stage?.addons.some(({ name }) => name === event.addon) ? 'addon' : 'blizzard',
    file: own?.at.file ?? null,
    path: own ? `${own.at.addon}/${own.at.path}` : null,
    line: own ? Number(own.match[2]) : null,
    stack,
  };
}

export const shortPath = (file) => {
  const relative = path.relative(process.cwd(), file);
  return relative.startsWith('..') ? file : relative;
};
