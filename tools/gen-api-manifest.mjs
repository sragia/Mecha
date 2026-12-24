#!/usr/bin/env node
// Generates api/<version>.json from Blizzard_APIDocumentationGenerated.
// The Lua files are parsed as data (table literals and constant expressions); nothing is executed.
//
//   node tools/gen-api-manifest.mjs [--ui <dir>] [--out <file>] [--previous <AddOns dir>]... [--observed <dir>]
//
// <dir> holds Interface/AddOns and version.txt (default: newest <cache>/ui/12.2.0.*, see docs/ARCHITECTURE.md).
// The output shape is the "API manifest" contract in docs/ARCHITECTURE.md, plus `structures` and
// `callbacks`, which typed defaults need, and `removed`: what an older client's documentation has and
// this one's does not, so an engine that still models the older client can drop it.
// --observed is a wowless product directory (data/products/wowxptr: what a real client reports). It
// supplies enums the docs omit and corrects constants the docs print as 0; the docs win elsewhere.
// It also supplies `widgets`: the methods and script handlers of each widget type.
// --previous defaults to the 12.1.5 source the engine itself is written against.
import { existsSync, mkdirSync, readFileSync, readdirSync, writeFileSync } from 'node:fs';
import { homedir } from 'node:os';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const TOKEN = /\s+|--\[(=*)\[[\s\S]*?\]\1\]|--[^\n]*|("(?:[^"\\]|\\[\s\S])*"|'(?:[^'\\]|\\[\s\S])*')|(0[xX][0-9a-fA-F]+|\d+\.?\d*(?:[eE][+-]?\d+)?|\.\d+)|([A-Za-z_]\w*)|(.)/gy;
const ESCAPES = { n: '\n', t: '\t', r: '\r', a: '\x07', b: '\b', f: '\f', v: '\v' };

function tokenize(source) {
  const tokens = [];
  TOKEN.lastIndex = 0;
  let match;
  while (TOKEN.lastIndex < source.length && (match = TOKEN.exec(source))) {
    const [, , string, number, name, symbol] = match;
    const at = match.index;
    if (string) {
      const value = string.slice(1, -1).replace(/\\(\d{1,3}|[\s\S])/g, (_, e) =>
        /^\d/.test(e) ? String.fromCharCode(Number(e)) : (ESCAPES[e] ?? e));
      tokens.push({ kind: 'string', value, at });
    } else if (number) tokens.push({ kind: 'number', value: Number(number), at });
    else if (name) tokens.push({ kind: 'name', value: name, at });
    else if (symbol) tokens.push({ kind: symbol, value: symbol, at });
  }
  tokens.push({ kind: 'eof', at: source.length });
  return tokens;
}

/** A dotted path or arithmetic expression; resolved once every file has been read. */
class Expr {
  constructor(node) { this.node = node; }
  get text() {
    const show = (n) => (n.op ? `${show(n.lhs)} ${n.op} ${show(n.rhs)}` : n.path ?? String(n.number));
    return show(this.node);
  }
  toJSON() { return this.text; }
}

/** Returns the table literals a documentation file assigns to locals. */
export function parseDocFile(source, file = '<input>') {
  const tokens = tokenize(source);
  let i = 0;
  const peek = () => tokens[i].kind;
  const fail = (wanted) => {
    const line = source.slice(0, tokens[i].at).split('\n').length;
    throw new Error(`${file}:${line}: expected ${wanted}, found ${tokens[i].value ?? 'end of file'}`);
  };
  const take = (kind) => (peek() === kind ? tokens[i++].value : fail(kind));

  function atom() {
    if (peek() === '(') { i++; const inner = sum(); take(')'); return inner; }
    if (peek() === '-') { i++; const n = atom(); return 'number' in n ? { number: -n.number } : { op: '-', lhs: { number: 0 }, rhs: n }; }
    if (peek() === 'number') return { number: tokens[i++].value };
    let path = take('name');
    while (peek() === '.') { i++; path += `.${take('name')}`; }
    return { path };
  }
  function chain(next, ops) {
    let lhs = next();
    while (ops.includes(peek())) { const op = tokens[i++].kind; lhs = { op, lhs, rhs: next() }; }
    return lhs;
  }
  const product = () => chain(atom, ['*', '/']);
  const sum = () => chain(product, ['+', '-']);

  function value() {
    if (peek() === '{') return table();
    if (peek() === 'string') return tokens[i++].value;
    if (peek() === 'name' && ['true', 'false', 'nil'].includes(tokens[i].value)) {
      return { true: true, false: false, nil: null }[tokens[i++].value];
    }
    const node = sum();
    return 'number' in node ? node.number : new Expr(node);
  }
  function table() {
    take('{');
    const array = [];
    const fields = {};
    while (peek() !== '}') {
      if (peek() === 'name' && tokens[i + 1].kind === '=') {
        const key = tokens[i].value;
        i += 2;
        fields[key] = value();
      } else array.push(value());
      if (peek() === ',' || peek() === ';') i++;
      else if (peek() !== '}') fail("',' or '}'");
    }
    i++;
    if (array.length && Object.keys(fields).length) fail('a table that is either an array or a record');
    return array.length || !Object.keys(fields).length ? array : fields;
  }

  const tables = [];
  while (peek() !== 'eof') {
    const word = take('name');
    if (word === 'local') {
      take('name'); take('=');
      tables.push(table());
    } else if (word === 'APIDocumentation') { // APIDocumentation:AddDocumentationTable(X)
      take(':'); take('name'); take('('); take('name'); take(')');
    } else fail("'local' or 'APIDocumentation'");
    while (peek() === ';') i++;
  }
  return tables;
}

/** C++ constants the docs reference but never give a value for, as a real 12.2.0 client reports them. */
const NATIVE_CONSTANTS = {
  NUM_BAG_SLOTS: 4, NUM_REAGENTBAG_SLOTS: 1, NUM_CHARACTERBANK_SLOTS: 9, NUM_ACCOUNTBANK_SLOTS: 9,
  FULLNAME_MAX_CHAR: 305, 'Constants.TalentConsts.NUM_TALENT_COLUMNS': 3,
};

/** The docs name a group per flavor; the client publishes these two flavors under the plain name. */
const publishedGroup = (name) => name.replace(/_(Retail|RetailAndClassic)$/, '');

const HANDLED = new Set(['Name', 'Type', 'Arguments', 'Returns', 'Payload', 'Fields', 'Values', 'Documentation', 'LiteralName',
  'Nilable', 'Default', 'SynchronousEvent', 'NumValues', 'MinValue', 'MaxValue']);
const STRING_TYPES = new Set(['string', 'cstring', 'stringView', 'textureAtlas', 'char']);
const annotations = (entry) => Object.fromEntries(Object.entries(entry).filter(([key]) => !HANDLED.has(key)));

const list = (entries) => (entries ?? []).map(arg);
function arg(entry) {
  const out = { name: entry.Name, type: entry.Type, nilable: entry.Nilable === true };
  if ('Default' in entry) out.default = entry.Default;
  return { ...out, ...annotations(entry) };
}

export function buildManifest(systems, version) {
  const [major, minor, patch] = version.split('.').map(Number);
  const manifest = {
    version, interface: major * 10000 + minor * 100 + patch,
    enums: {}, constants: {}, events: {}, functions: {}, methods: {}, structures: {}, callbacks: {},
  };
  const duplicates = [];
  const put = (target, key, entry) => {
    if (key in target && JSON.stringify(target[key]) !== JSON.stringify(entry)) duplicates.push(key);
    target[key] = entry;
  };
  const callable = (entry, system) => ({
    args: list(entry.Arguments), returns: list(entry.Returns),
    ...(system.Environment && system.Environment !== 'All' ? { Environment: system.Environment } : {}),
    ...annotations(entry),
  });
  for (const system of systems) {
    for (const fn of system.Functions ?? []) {
      if (system.Type === 'ScriptObject') put(manifest.methods[system.Name] ??= {}, fn.Name, callable(fn, system));
      else put(manifest.functions, system.Namespace ? `${system.Namespace}.${fn.Name}` : fn.Name, callable(fn, system));
    }
    for (const event of system.Events ?? []) {
      put(manifest.events, event.LiteralName, {
        system: system.Name ?? system.Namespace, synchronous: event.SynchronousEvent === true,
        payload: list(event.Payload), ...annotations(event),
      });
    }
    for (const table of system.Tables ?? []) {
      if (table.Type === 'Enumeration') {
        put(manifest.enums, table.Name, Object.fromEntries(table.Fields.map((f) => [f.Name, f.EnumValue])));
        // Clients expose <Enum>Meta beside each documented enum.
        put(manifest.enums, `${table.Name}Meta`,
          { NumValues: table.NumValues, MinValue: table.MinValue, MaxValue: table.MaxValue });
      } else if (table.Type === 'Constants') {
        put(manifest.constants, publishedGroup(table.Name), Object.fromEntries(table.Values.map((v) => {
          // An enum constant may be spelled as its bare field name: Type = "X", Value = "Field".
          const symbolic = typeof v.Value === 'string' && !STRING_TYPES.has(v.Type);
          return [v.Name, symbolic ? new Expr({ path: `Enum.${v.Type}.${v.Value}` }) : v.Value];
        })));
      } else if (table.Type === 'Structure') put(manifest.structures, table.Name, list(table.Fields));
      else if (table.Type === 'CallbackType') put(manifest.callbacks, table.Name, { args: list(table.Arguments), returns: list(table.Returns) });
      else throw new Error(`unknown table type ${table.Type} (${table.Name})`);
    }
  }
  return { manifest, duplicates, unresolved: resolveExpressions(manifest) };
}

/** Values and defaults become numbers; annotations such as Enum.ForbiddenAspect.X stay symbolic. */
function resolveExpressions(manifest) {
  // The docs spell a few constants as C++ globals; some appear as members of a constant group.
  const globals = { ...NATIVE_CONSTANTS };
  for (const group of Object.values(manifest.constants)) for (const [name, value] of Object.entries(group)) globals[name] ??= value;
  const lookup = (path, depth) => {
    const parts = path.split('.');
    const root = { Enum: manifest.enums, Constants: manifest.constants }[parts[0]];
    const found = globals[path] ?? root?.[parts[1]]?.[parts[2]];
    return found instanceof Expr ? evaluate(found.node, depth + 1) : found;
  };
  const evaluate = (node, depth = 0) => {
    if (depth > 20) return undefined;
    if ('number' in node) return node.number;
    if (node.path) return lookup(node.path, depth);
    const [a, b] = [evaluate(node.lhs, depth), evaluate(node.rhs, depth)];
    if (a === undefined || b === undefined) return undefined;
    return { '+': a + b, '-': a - b, '*': a * b, '/': a / b }[node.op];
  };
  const unresolved = [];
  const settle = (holder, key, where, drop) => {
    if (!(holder[key] instanceof Expr)) return;
    const value = evaluate(holder[key].node);
    if (value !== undefined) { holder[key] = value; return; }
    unresolved.push(`${where} = ${holder[key].text}`);
    if (drop) delete holder[key];
  };
  for (const [section, groups] of [['Constants', manifest.constants], ['Enum', manifest.enums]]) {
    for (const [name, group] of Object.entries(groups)) for (const key of Object.keys(group)) settle(group, key, `${section}.${name}.${key}`, true);
  }
  const args = (where, entries) => entries.forEach((a) => settle(a, 'default', `${where}(${a.name})`, false));
  for (const [name, fn] of Object.entries(manifest.functions)) args(name, [...fn.args, ...fn.returns]);
  for (const [object, methods] of Object.entries(manifest.methods)) for (const [name, fn] of Object.entries(methods)) args(`${object}:${name}`, [...fn.args, ...fn.returns]);
  for (const [name, fields] of Object.entries(manifest.structures)) args(name, fields);
  for (const [name, event] of Object.entries(manifest.events)) args(name, event.payload);
  return unresolved;
}

export function counts(manifest) {
  const size = (o) => Object.keys(o).length;
  return {
    enums: Object.keys(manifest.enums).filter((n) => !(n.endsWith('Meta') && n.slice(0, -4) in manifest.enums)).length,
    constants: size(manifest.constants), events: size(manifest.events), functions: size(manifest.functions),
    scriptObjects: size(manifest.methods), methods: Object.values(manifest.methods).reduce((sum, m) => sum + size(m), 0),
    structures: size(manifest.structures), callbacks: size(manifest.callbacks),
  };
}

function readSystems(addonsDir) {
  const docs = join(addonsDir, 'Blizzard_APIDocumentationGenerated');
  return readdirSync(docs).filter((f) => f.endsWith('.lua')).sort()
    .flatMap((f) => parseDocFile(readFileSync(join(docs, f), 'utf8'), f));
}

const scalar = (raw) => (raw === 'true' || raw === 'false' ? raw === 'true'
  : raw !== '' && !Number.isNaN(Number(raw)) ? Number(raw) : raw.replace(/^(['"])(.*)\1$/, '$2'));

/** Reads the nested string-keyed maps wowless writes; anything else in those files is not used here. */
export function parseMaps(text) {
  const root = {};
  const stack = [{ indent: -1, map: root }];
  for (const line of text.split('\n')) {
    const match = /^( *)([^\s:#][^:]*):(?: (.*))?$/.exec(line);
    if (!match) continue;
    const [, { length: indent }, key, raw] = match;
    while (stack.at(-1).indent >= indent) stack.pop();
    const value = raw === undefined ? {} : scalar(raw);
    stack.at(-1).map[key] = value;
    if (raw === undefined) stack.push({ indent, map: value });
  }
  return root;
}

/** The observed client is build 71569. The docs of 71601 have `hassecretcaps` and `secretwrapwithcaps` in place of these. */
const RENAMED = ['hassecrettag', 'secretwrapwithtag'];
// Documented, but the client answers "Attempt to register unknown event".
const REFUSED_EVENTS = ['COMBAT_LOG_EVENT_INTERNAL_UNFILTERED'];
// INFERRED: neither documented nor observed, but Blizzard's in-game files register it without a check: Blizzard_SocialUI.
const USED_EVENTS = ['FRAMES_LOADED'];

/** Fills in what the docs leave out or print wrongly, from what a real client reported. */
export function applyObserved(manifest, observed) {
  const changes = [];
  for (const [name, { values }] of Object.entries(observed.enums)) if (!manifest.enums[name]) { manifest.enums[name] = values; changes.push(`Enum.${name}`); }
  for (const [group, values] of Object.entries(observed.constants)) {
    const documented = manifest.constants[group] ??= {};
    for (const [name, value] of Object.entries(values)) {
      const old = documented[name];
      const wrong = old === undefined || old === 0 || typeof old !== typeof value || old === value + 2 ** 32;
      if (wrong && old !== value) { documented[name] = value; changes.push(`Constants.${group}.${name}`); }
    }
  }
  // A real client also has events and functions the docs do not mention.
  const used = Object.fromEntries(USED_EVENTS.map((name) => [name, {}]));
  for (const [name, flags] of Object.entries(observed.events ? { ...used, ...observed.events } : {})) {
    const event = manifest.events[name] ??= { system: null, synchronous: false, payload: [], Undocumented: true };
    for (const flag of ['callback', 'noscript', 'restricted']) if (flags[flag]) event[flag] = true;
  }
  for (const name of REFUSED_EVENTS) if (observed.events && !(name in observed.events)) delete manifest.events[name];
  const undocumented = (names) => (names ?? []).filter((name) => !(name in manifest.functions) && !RENAMED.includes(name));
  manifest.undocumentedFunctions = undocumented(observed.functions);
  if (observed.secureFunctions) manifest.undocumentedSecureFunctions = undocumented(observed.secureFunctions);
  if (observed.widgets) manifest.widgets = observed.widgets;
  return changes;
}

/** What each widget type adds to the types it inherits from. The docs do not say which type has which script object. */
export function widgetTypes(uiobjects) {
  const names = (map) => Object.keys(map ?? {});
  return Object.fromEntries(Object.entries(uiobjects).map(([name, type]) => [name, {
    ...(type.objectType && { objectType: type.objectType }), ...(type.virtual && { virtual: true }),
    inherits: names(type.inherits), methods: names(type.methods), scripts: names(type.scripts),
  }]));
}

/** The functions that only Blizzard's secure code can reach. */
export function secureFunctions(apis, capsule = {}) {
  const hidden = (name) => name in (capsule.globalapis ?? {}) || name.split('.')[0] in (capsule.apinamespaces ?? {});
  return Object.keys(apis).filter((name) => apis[name]?.secureonly || hidden(name)).sort();
}

export function readObserved(dir) {
  const read = (file) => parseMaps(readFileSync(join(dir, file), 'utf8'));
  const apis = read('apis.yaml');
  return {
    enums: read('enums.yaml'), constants: read('globals.yaml').Constants, events: read('events.yaml'),
    functions: Object.keys(apis).sort(), secureFunctions: secureFunctions(apis, read('config.yaml').addon?.capsule),
    widgets: widgetTypes(read('uiobjects.yaml')),
  };
}

export function generate(uiDir, previousAddonsDirs = [], observedDir) {
  const version = readFileSync(join(uiDir, 'version.txt'), 'utf8').trim();
  const result = buildManifest(readSystems(join(uiDir, 'Interface/AddOns')), version);
  result.observed = observedDir ? applyObserved(result.manifest, readObserved(observedDir)) : [];
  result.manifest.removed = removedSince(previousAddonsDirs.map((dir) => buildManifest(readSystems(dir), '0.0.0').manifest), result.manifest);
  return result;
}

export function removedSince(previous, current) {
  const gone = (section) => [...new Set(previous.flatMap((old) => Object.keys(old[section])))].filter((name) => !(name in current[section])).sort();
  const constants = new Set(previous.flatMap((old) => Object.entries(old.constants).flatMap(([group, values]) =>
    Object.keys(values).filter((name) => current.constants[group] && !(name in current.constants[group])).map((name) => `${group}.${name}`))));
  const alive = new Set(current.undocumentedFunctions);
  return {
    enums: gone('enums'), constants: [...gone('constants'), ...constants].sort(), events: gone('events'),
    functions: gone('functions').filter((name) => !alive.has(name)),
  };
}

/** One entry per line inside each section keeps diffs between builds readable. */
export function serialize(manifest) {
  const sections = Object.entries(manifest).map(([key, value]) => {
    if (typeof value !== 'object' || Array.isArray(value)) return `${JSON.stringify(key)}: ${JSON.stringify(value)}`;
    const lines = Object.keys(value).sort().map((name) => `  ${JSON.stringify(name)}: ${JSON.stringify(value[name])}`);
    return `${JSON.stringify(key)}: {\n${lines.join(',\n')}\n}`;
  });
  return `{\n${sections.join(',\n')}\n}\n`;
}

/** The user's cache directory. Mecha uses `mecha` in it, the engine `wow-ui-sim`. */
export function userCacheDir(env = process.env, platform = process.platform, home = homedir()) {
  if (platform === 'win32') return env.LOCALAPPDATA || join(home, 'AppData', 'Local');
  if (platform === 'darwin') return join(home, 'Library', 'Caches');
  return env.XDG_CACHE_HOME || join(home, '.cache');
}

export function defaultUiDir(env = process.env) {
  const base = join(env.MECHA_CACHE_DIR ? resolve(env.MECHA_CACHE_DIR) : join(userCacheDir(env), 'mecha'), 'ui');
  const build = (name) => Number(name.split('.').at(-1));
  const newest = readdirSync(base).filter((d) => d.startsWith('12.2.0.')).sort((a, b) => build(a) - build(b)).at(-1);
  if (!newest) throw new Error(`no 12.2.0 UI source in ${base}; pass --ui <dir>`);
  return join(base, newest);
}

const ENGINE_BASE_UI = join(userCacheDir(), 'wow-ui-sim', 'blizzard-ui', 'retail', 'AddOns');

function main(argv) {
  const previous = argv.flatMap((flag, i) => (flag === '--previous' ? [argv[i + 1]] : []));
  if (!previous.length && existsSync(ENGINE_BASE_UI)) previous.push(ENGINE_BASE_UI);
  if (!previous.length) console.error('no --previous source: `removed` will be empty');
  const option = (name) => { const at = argv.indexOf(name); return at < 0 ? undefined : argv[at + 1]; };
  const { manifest, duplicates, unresolved, observed } = generate(option('--ui') ?? defaultUiDir(), previous, option('--observed'));
  const root = dirname(dirname(fileURLToPath(import.meta.url)));
  const out = resolve(option('--out') ?? join(root, 'api', `${manifest.version}.json`));
  mkdirSync(dirname(out), { recursive: true });
  writeFileSync(out, serialize(manifest));
  console.log(`${out}\n${JSON.stringify(counts(manifest))}`);
  if (observed.length) console.log(`${observed.length} entries from the observed client: ${observed.join(', ')}`);
  if (duplicates.length) console.error(`conflicting duplicate entries, last one kept: ${duplicates.join(', ')}`);
  for (const line of unresolved) console.error(`unresolved expression: ${line}`);
}

if (process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url)) main(process.argv.slice(2));
