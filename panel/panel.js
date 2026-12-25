import { ask, connect, native, useDemo } from './link.js';

// The control window. It shows what the backend says and asks it for things; it decides nothing.

const $ = (id) => document.getElementById(id);
const mac = /Mac/.test(navigator.platform);
const key = (letter) => (mac ? `⌘${letter}` : `Ctrl+${letter}`);

function h(tag, props = {}, ...children) {
  const node = document.createElement(tag);
  for (const [name, value] of Object.entries(props)) {
    if (value === undefined || value === null || value === false) continue;
    if (name.startsWith('on')) node.addEventListener(name.slice(2), value);
    else if (name === 'data') Object.assign(node.dataset, value);
    else if (name in node && name !== 'list') node[name] = value;
    else node.setAttribute(name, value);
  }
  node.append(...children.flat(3).filter((child) => child !== null && child !== undefined && child !== false));
  return node;
}

let hello = { home: '', editors: [] };
let state = null;
let problems = [];
let dropped = 0;
let tab = 'problems';
/** Problems of the addon at the last load that have not come back since. */
let before = [];
let seenLoad = null;
const opened = new Set(); // stacks that are unfolded
const sources = new Map();

const session = () => state?.session;
const own = () => session()?.addons.filter(({ role }) => role === 'addon') ?? [];
const plural = (count, one, many = `${one}s`) => `${count} ${count === 1 ? one : many}`;
const clock = (at) => new Date(at).toLocaleTimeString([], { hour: 'numeric', minute: '2-digit', second: '2-digit' });
const seconds = (ms) => `${(ms / 1000).toFixed(1)} s`;
const short = (file) => (hello.home && file.startsWith(hello.home) ? `~${file.slice(hello.home.length)}` : file);

let toastTimer;
function say(text) {
  $('toast').textContent = text;
  $('toast').classList.add('on');
  clearTimeout(toastTimer);
  toastTimer = setTimeout(() => $('toast').classList.remove('on'), Math.max(2500, text.length * 60));
}
const run = (command, args) => ask(command, args).catch((error) => { say(error.message); sync(); });

// Top bar ------------------------------------------------------------------------------------------

function buildBar() {
  $('bar').append(
    h('button', { id: 'addon', className: 'addon cut', title: 'Open another addon', onclick: showOpen }),
    h('span', { id: 'status', className: 'grow cut' }),
    h('button', { id: 'fold-situation', onclick: () => document.body.classList.toggle('situation-open') }, 'Situation'),
    h('label', {}, h('input', { id: 'auto', type: 'checkbox', onchange: (event) => run('setAutoReload', { on: event.target.checked }) }), 'Reload on save'),
    h('button', { id: 'show-game', title: 'Bring the game window to the front', onclick: showGame }, 'Show game'),
    h('button', { id: 'more', 'aria-haspopup': 'menu', onclick: (event) => showMenu(event.currentTarget) }, 'More'),
    h('button', { id: 'reload', className: 'main', onclick: reload }),
  );
}

const isClosed = () => ['closed', 'crashed', 'failed'].includes(session()?.phase);
const reload = () => run(isClosed() ? 'restart' : 'reload');

function status({ phase, message, held, pendingChanges, lastLoad, needsRestart }) {
  const broken = problems.find(({ id }) => id.startsWith('held:'));
  if (phase === 'starting') return ['Starting the game', 'wait'];
  if (phase === 'reloading') return ['Reloading', 'wait'];
  if (phase === 'closing') return ['Saving and closing', 'wait'];
  if (phase === 'crashed' || phase === 'failed') return [message ?? 'The game stopped', 'error'];
  if (phase === 'closed') return ['The game window is closed', ''];
  if (held) return [`Not reloaded: ${broken?.path ?? 'a file'} does not compile`, 'error'];
  if (needsRestart.length) return ['Restarting to apply your change', 'wait'];
  if (pendingChanges) return ['Saved changes are not loaded yet', 'wait'];
  if (!lastLoad) return ['', ''];
  const verb = lastLoad.kind === 'opened' ? 'Started' : 'Reloaded';
  return [`${verb} at ${clock(lastLoad.at)} in ${seconds(lastLoad.ms)}`, ''];
}

function syncBar() {
  const now = session();
  $('addon').textContent = own().map(({ name }) => name).join(', ');
  document.title = `${$('addon').textContent} – Mecha`;
  const [text, tone] = status(now);
  $('status').textContent = text;
  $('status').title = now.lastLoad?.files?.length ? `Changed: ${now.lastLoad.files.join(', ')}` : text;
  $('status').dataset.tone = tone;
  $('auto').checked = now.autoReload;
  $('reload').replaceChildren(isClosed() ? 'Start the game' : 'Reload', h('kbd', {}, key('R')));
  $('show-game').disabled = isClosed() || now.phase === 'starting';
  $('reload').disabled = ['starting', 'reloading', 'closing'].includes(now.phase);
}

/** The Mac app gives its place at the front to the game; only the game can bring back a minimised window. */
const showGame = () => {
  native('showGame');
  run('showGame');
};

function showMenu(anchor) {
  if ($('menu')) return $('menu').remove();
  const item = (label, action, disabled) => h('button', { role: 'menuitem', disabled, onclick: () => { menu.remove(); action(); } }, label);
  const { sound } = state;
  const menu = h('div', { id: 'menu', role: 'menu' },
    item('Save a screenshot', screenshot, isClosed()),
    item('Restart the game', () => run('restart')),
    item('Close the game window', () => run('closeGame'), isClosed()),
    h('hr'),
    h('label', {}, 'Open files in', h('select', { onchange: (event) => run('setEditor', { editor: event.target.value }) },
      hello.editors.map(({ id, name }) => h('option', { value: id, selected: id === state.editor }, name)))),
    h('label', {}, 'Volume', h('input', { type: 'range', min: 0, max: 1, step: 0.05, value: sound.volume, onchange: (event) => run('setSound', { volume: Number(event.target.value) }) })),
    h('hr'),
    item('Close this addon', () => run('close')),
  );
  document.body.append(menu);
  const box = anchor.getBoundingClientRect();
  menu.style.top = `${box.bottom + 4}px`;
  menu.style.left = `${Math.max(6, Math.min(box.left, innerWidth - menu.offsetWidth - 6))}px`;
  menu.querySelector('button').focus();
  const away = (event) => {
    if (event.type === 'keydown' ? event.key !== 'Escape' : menu.contains(event.target) || event.target === anchor) return;
    menu.remove();
    if (event.type === 'keydown') anchor.focus();
    removeEventListener('pointerdown', away);
    removeEventListener('keydown', away);
  };
  addEventListener('pointerdown', away);
  addEventListener('keydown', away);
}

async function screenshot() {
  const stamp = new Date().toISOString().slice(0, 19).replace('T', ' ').replaceAll(':', '.');
  const shot = await run('screenshot', { output: `${hello.home}/Desktop/${own()[0].name} ${stamp}.png` });
  if (shot) say(`Saved to ${short(shot.output)}`);
}

// Situation: where the player is and what is going on ------------------------------------------------

const SCENARIOS = {
  'solo-idle': 'Open world', combat: 'Open world, fighting', 'party-dungeon': 'Dungeon', 'mythic-plus': 'Mythic+', raid: 'Raid', 'raid-boss': 'Raid boss',
  'pvp-arena': 'Arena', 'pvp-battleground': 'Battleground', 'max-auras': '40 buffs and debuffs', vehicle: 'In a vehicle', dead: 'Dead',
};
const ORDER = Object.keys(SCENARIOS);
const controls = []; // each puts what the backend says into one control

const live = (name, value) => run('setLive', { [name]: value });

function check(label, read, write) {
  const box = h('input', { type: 'checkbox', onchange: () => write(box.checked) });
  controls.push(() => { box.checked = read(); });
  return h('label', { className: 'check' }, box, label);
}

/** `options()` returns [value, label] pairs. The list is only rebuilt when it changes, so an open one stays open. */
function choose(label, options, read, write) {
  const select = h('select', { onchange: () => write(JSON.parse(select.value)) });
  let shown;
  controls.push(() => {
    const list = options();
    const text = JSON.stringify(list);
    if (text !== shown) select.replaceChildren(...list.map(([value, name]) => h('option', { value: JSON.stringify(value) }, name)));
    shown = text;
    select.value = JSON.stringify(read());
  });
  return h('label', { className: 'row' }, label, select);
}

function buildSituation() {
  const list = h('div', { className: 'scenarios', role: 'radiogroup', 'aria-label': 'Place' });
  let shown;
  controls.push(() => {
    const known = [...session().scenarios].sort((a, b) => ((ORDER.indexOf(a.name) + 99) % 99) - ((ORDER.indexOf(b.name) + 99) % 99));
    const text = JSON.stringify(known);
    if (text !== shown) {
      list.replaceChildren(...known.map(({ name, description, unmodelled }) => h('label', {},
        h('input', { type: 'radio', name: 'scenario', value: name, onchange: () => run('setScenario', { name }) }),
        h('span', {}, SCENARIOS[name] ?? name),
        h('p', {}, description.replace(/ (Pass|pass) .*$/, '').replace(/[;,]$/, '.')),
        unmodelled?.length ? h('details', {}, h('summary', {}, 'What Mecha leaves out here'), h('ul', {}, unmodelled.map((item) => h('li', {}, item)))) : null)));
    }
    shown = text;
    for (const input of list.querySelectorAll('input')) input.checked = input.value === (session().scenario ?? 'solo-idle');
  });
  const now = () => session().live;
  const looks = () => session().character;
  const groups = () => [...new Set([1, 2, 3, 4, 5, 10, 15, 20, 25, 30, now().players])].sort((a, b) => a - b)
    .map((players) => [players, players === 1 ? 'Alone' : players > 5 ? `Raid of ${players}` : `${players} players`]);
  const enemies = () => [...new Set([0, 1, 3, 5, 10, 20, now().enemies])].sort((a, b) => a - b).map((count) => [count, count ? String(count) : 'None']);
  const sizes = () => {
    const { screen, display } = session();
    const all = [[1280, 720], [1920, 1080], [2560, 1440], [3440, 1440], [3840, 2160], [screen?.width, screen?.height], [display.width, display.height]].filter(([width]) => width);
    const unique = [...new Map(all.map((size) => [size.join(), size])).values()].sort((a, b) => a[0] - b[0] || a[1] - b[1]);
    return [[null, 'Fit the window'], ...unique.map((size) => [size, size.join(' × ')])];
  };
  $('situation').append(
    h('div', {}, h('h2', {}, 'Place'), list),
    h('div', {}, h('h2', {}, 'Right now'),
      check('In combat', () => session().combat, (on) => run('setCombat', { on })),
      choose('Group', groups, () => now().players, (value) => live('players', value)),
      choose('Enemies', enemies, () => now().enemies, (value) => live('enemies', value)),
      choose('Damage taken', () => ['None', 'Light', 'Medium', 'Heavy', 'Deadly'].map((name, index) => [index, name]), () => now().rotDamage, (value) => live('rotDamage', value)),
      h('div', { className: 'pair' },
        ['Moving', 'Mounted', 'Flying', 'Falling', 'Swimming'].map((label) => check(label, () => now()[label.toLowerCase()], (on) => live(label.toLowerCase(), on))))),
    h('div', {}, h('h2', {}, 'Character'),
      choose('Class', () => session().classes.map(({ name }) => [name, name]), () => looks().class, (value) => run('setCharacter', { class: value })),
      choose('Spec', () => (session().classes.find(({ name }) => name === looks().class)?.specs ?? []).map((name) => [name, name]), () => looks().spec, (value) => run('setCharacter', { spec: value })),
      choose('Race', () => session().races.map((name) => [name, name]), () => looks().race, (value) => run('setCharacter', { race: value })),
      choose('Experience', () => [[null, 'Max level'], [0, 'Empty bar'], [0.35, 'Third full'], [0.95, 'Almost full'], ...([null, 0, 0.35, 0.95].includes(now().xp) ? [] : [[now().xp, `${Math.round(now().xp * 100)} %`]])], () => now().xp, (value) => live('xp', value))),
    h('div', {}, h('h2', {}, 'Display'),
      choose('Resolution', sizes, () => (session().display.width ? [session().display.width, session().display.height] : null), (value) => run('setDisplay', { size: value && { width: value[0], height: value[1] } })),
      choose('UI scale', () => {
        const scale = session().display.uiScale;
        const usual = [0.64, 0.7, 0.8, 0.9, 1];
        return [[null, 'Automatic'], ...[...new Set([...usual, scale ?? 1])].sort().map((value) => [value, String(value)])];
      }, () => session().display.uiScale, (value) => run('setDisplay', { uiScale: value })),
      choose('Background', () => {
        const { file } = state.background;
        return [['default', 'Picture'], ['black', 'Black'], ...(file ? [['image', file.split(/[\\/]/).pop()]] : []), ['choose', 'Choose a picture…']];
      }, () => state.background.kind, (kind) => (kind === 'choose' ? chooseBackground() : run('setBackground', { kind }))),
      check('Sound', () => !state.sound.muted, (on) => run('setSound', { muted: !on }))),
  );
}

// Problems -------------------------------------------------------------------------------------------

const KINDS = {
  syntax: 'Does not compile', luaError: '', loadFailure: 'Did not load', blocked: 'Blocked', forbidden: 'Forbidden', missingDependency: 'Missing addon',
  toc: 'Out of date', unmodelledCall: 'Not simulated', unmodelledApi: 'Not simulated', unknownApi: 'Unknown API',
};
const EXPLAIN = {
  blocked: 'is protected in combat, and your addon’s code is not allowed to call it then.',
  forbidden: 'is only for Blizzard’s own code.',
};
const tone = ({ kind, severity }) => (['blocked', 'forbidden'].includes(kind) || severity === 'warning' ? 'taint' : severity === 'error' ? 'error' : 'note');
const mine = (list = problems) => list.filter(({ side }) => side === 'addon');
const toFix = (list) => mine(list).filter(({ severity }) => severity !== 'note');

const asText = (problem) => [
  `${problem.path ? `${problem.path}${problem.line ? `:${problem.line}` : ''}: ` : ''}${KINDS[problem.kind] ? `${KINDS[problem.kind]}: ` : ''}${problem.message}`,
  problem.detail && `In ${problem.detail}`, problem.count > 1 && `Seen ${problem.count} times`, ...problem.stack.map((line) => `  ${line}`),
].filter(Boolean).join('\n');

async function copy(text, said) {
  try { await navigator.clipboard.writeText(text); } catch { if (!native('copy', text)) return say('The clipboard is not available.'); }
  say(said);
}

const openFile = ({ file, line }) => file && run('openFile', { file, line });

function source(problem) {
  if (!problem.file || !problem.line) return null;
  const id = `${problem.file}:${problem.line}:${session().lastLoad?.at}`;
  const box = h('button', { className: 'lines', title: `Open line ${problem.line} in your editor`, tabIndex: -1, onclick: () => openFile(problem), hidden: true });
  const fill = ({ from, lines }) => {
    if (!lines.length) return;
    const text = lines.map((line) => line.replace(/^\t+/, (tabs) => '    '.repeat(tabs.length)));
    const indent = Math.min(...text.filter((line) => line.trim()).map((line) => line.search(/\S/)));
    box.replaceChildren(...text.map((line, index) => h('span', { className: from + index === problem.line ? 'hit' : '' }, h('i', {}, String(from + index)), line.slice(indent) || ' ')));
    box.hidden = false;
  };
  const known = sources.get(id);
  if (known) fill(known);
  else ask('readLines', { file: problem.file, line: problem.line }).then((found) => { sources.set(id, found); fill(found); }, () => {});
  return box;
}

function problemRow(problem) {
  const label = KINDS[problem.kind];
  const stack = problem.stack.length > 0 && h('button', {
    className: 'link', onclick: () => { opened.has(problem.id) ? opened.delete(problem.id) : opened.add(problem.id); showPage(); },
  }, opened.has(problem.id) ? 'Hide stack' : 'Show stack');
  return h('article', {
    className: 'problem', tabIndex: 0, data: { tone: tone(problem), id: problem.id },
    onkeydown: (event) => { if (event.key === 'Enter' && event.target === event.currentTarget) openFile(problem); },
    ondblclick: () => openFile(problem),
  },
  h('div', { className: 'head' },
    h('div', { className: 'what grow' }, label ? h('b', {}, label) : null, problem.message, EXPLAIN[problem.kind] ? ` ${EXPLAIN[problem.kind]}` : ''),
    h('span', { className: 'acts' }, h('button', { className: 'link', onclick: () => copy(asText(problem), 'Copied the problem') }, 'Copy')),
    problem.count > 1 ? h('span', { className: 'soft' }, `${problem.count} times`) : null),
  source(problem),
  problem.detail || stack ? h('div', { className: 'from' }, problem.detail ? `In ${problem.detail} ` : '', stack) : null,
  opened.has(problem.id) ? h('pre', {}, problem.stack.join('\n')) : null);
}

function byFile(list) {
  const files = new Map();
  for (const problem of list) {
    const name = problem.path ?? 'No file';
    files.set(name, [...(files.get(name) ?? []), problem]);
  }
  return [...files].map(([name, found]) => [
    h('div', { className: 'file' }, name),
    found.sort((a, b) => (a.line ?? 0) - (b.line ?? 0)).map(problemRow),
  ]);
}

const folded = { notes: false, gaps: false, simulator: false };
const fold = (name, title, list) => list.length > 0 && h('details', {
  className: 'fold', open: folded[name], ontoggle: (event) => { folded[name] = event.target.open; },
}, h('summary', {}, title), byFile(list));

function problemsPage() {
  const fix = toFix();
  const notes = mine().filter(({ severity }) => severity === 'note');
  const isGap = ({ kind }) => ['unmodelledCall', 'unmodelledApi'].includes(kind);
  const gaps = problems.filter((problem) => problem.side !== 'addon' && isGap(problem));
  const others = problems.filter((problem) => problem.side !== 'addon' && !isGap(problem));
  const gone = before.filter(({ id }) => !problems.some((problem) => problem.id === id));
  return [
    fix.length > 0 && h('div', { className: 'tools' },
      h('span', { className: 'grow' }, `${plural(fix.length, 'problem')} since the last reload`),
      h('button', { onclick: () => copy(fix.map(asText).join('\n\n'), `Copied ${plural(fix.length, 'problem')}`) }, 'Copy all'),
      h('button', { onclick: () => run('clearProblems') }, 'Clear')),
    fix.length ? byFile(fix) : h('div', { className: 'empty' },
      h('h3', {}, 'No problems since the last reload'),
      h('p', { className: 'soft' }, 'Use the addon, or try it in another place: many errors only show up in combat or in a dungeon.')),
    gone.length > 0 && h('details', { className: 'fold', open: true }, h('summary', {}, `${plural(gone.length, 'problem')} not seen since the reload`),
      gone.map((problem) => h('div', { className: 'gone' }, `${problem.path ?? ''}${problem.line ? `:${problem.line}` : ''} ${problem.message}`))),
    fold('notes', `${plural(notes.length, 'note')} about API your addon uses`, notes),
    fold('gaps', `${plural(gaps.length, 'call')} in your addon to functions that Mecha does not simulate`, gaps),
    fold('simulator', `${plural(others.length, 'message')} from the simulator or Blizzard’s code, nothing to fix in your addon`, others),
    dropped > 0 && h('p', { className: 'gone' }, `${dropped} more were not kept.`),
  ];
}

// Frames ---------------------------------------------------------------------------------------------

const search = { filter: '', visible: true, addon: true, regions: false };
let found = null;
let frameOpen = null;
async function findFrames() {
  if (isClosed()) { found = null; return showPage(); }
  const { addon, filter, visible } = search;
  found = await run('listFrames', { filter, visible, addon: addon ? own()[0].name : null }) ?? null;
  if (tab === 'frames') fillFrames();
}
let typing;
function framesPage() {
  findFrames();
  return [
    h('div', { className: 'tools' },
      h('input', { type: 'text', className: 'grow', placeholder: 'Name or type', value: search.filter, 'aria-label': 'Find frames', oninput: (event) => { search.filter = event.target.value; clearTimeout(typing); typing = setTimeout(findFrames, 200); } }),
      h('label', {}, h('input', { type: 'checkbox', checked: search.addon, onchange: (event) => { search.addon = event.target.checked; findFrames(); } }), 'Only this addon'),
      h('label', {}, h('input', { type: 'checkbox', checked: search.visible, onchange: (event) => { search.visible = event.target.checked; findFrames(); } }), 'Only shown'),
      h('label', {}, h('input', { type: 'checkbox', checked: search.regions, onchange: (event) => { search.regions = event.target.checked; fillFrames(); } }), 'Textures and text'),
      h('button', { onclick: findFrames }, 'Refresh')),
    h('div', { id: 'frames' }),
  ];
}
function fillFrames() {
  const box = $('frames');
  if (!box) return;
  if (!found) return box.replaceChildren(h('p', { className: 'empty soft' }, 'Start the game to see its frames.'));
  const rows = found.frames.filter(({ type }) => search.regions || !['Texture', 'FontString', 'MaskTexture', 'Line'].includes(type));
  if (!rows.length) return box.replaceChildren(h('p', { className: 'empty soft' }, 'No frame matches.'));
  const round = (value) => (value === null || value === undefined ? '' : Math.round(value));
  box.replaceChildren(h('table', {},
    h('thead', {}, h('tr', {}, ['Frame', 'Type', 'Size', 'Position', 'Layer', 'Level'].map((name) => h('th', { scope: 'col' }, name)))),
    h('tbody', {}, rows.slice(0, 500).flatMap((frame, index) => [
      h('tr', { className: frame.visible ? '' : 'off', onclick: () => { frameOpen = frameOpen === index ? null : index; fillFrames(); } },
        h('td', { className: 'cut', style: 'max-width: 320px', title: frame.name }, frame.name || 'unnamed'), h('td', {}, frame.type),
        h('td', { className: 'num' }, `${round(frame.width)} × ${round(frame.height)}`), h('td', { className: 'num' }, `${round(frame.x)}, ${round(frame.y)}`),
        h('td', {}, frame.strata), h('td', { className: 'num' }, frame.level)),
      frameOpen === index && h('tr', {}, h('td', { colSpan: 6, className: 'code soft', style: 'white-space: pre-wrap' }, [frame.details].flat().join('\n'))),
    ]))),
  rows.length > 500 || found.total > found.frames.length ? h('p', { className: 'empty soft' }, `Showing ${Math.min(rows.length, 500)}. There are more: type a name to narrow it down.`) : '');
}

// Events ---------------------------------------------------------------------------------------------

let events = null;
const event = { name: '', args: '' };
function eventsPage() {
  if (!events) ask('listEvents').then((result) => { events = result.events; if (tab === 'events') showPage(); }, () => {});
  const known = events?.find(({ name }) => name === event.name);
  const payload = h('p', { className: 'soft' });
  const tell = () => {
    const match = events?.find(({ name }) => name === event.name);
    payload.textContent = !event.name ? '' : !match ? 'Not an event of 12.2 so far.' : match.payload?.length ? `Passes ${match.payload.map((item) => item.name ?? item).join(', ')}` : 'Passes nothing.';
  };
  if (known || event.name) tell();
  return h('form', { className: 'sheet', onsubmit: (submit) => { submit.preventDefault(); run('fireEvent', event).then((result) => result && say(result.error ?? `Fired ${event.name}`)); } },
    h('p', { className: 'soft' }, 'Fires one event for every frame that registered it. The result and any errors appear in the console and under Problems.'),
    h('div', { className: 'line' }, h('input', { type: 'text', className: 'grow code', list: 'event-names', placeholder: 'PLAYER_TARGET_CHANGED', 'aria-label': 'Event', value: event.name, spellcheck: false, oninput: (input) => { event.name = input.target.value.trim().toUpperCase(); tell(); } })),
    h('datalist', { id: 'event-names' }, (events ?? []).map(({ name }) => h('option', { value: name }))),
    h('div', { className: 'line' }, h('input', { type: 'text', className: 'grow code', placeholder: '"player", 1', 'aria-label': 'Arguments as Lua values', value: event.args, spellcheck: false, oninput: (input) => { event.args = input.target.value; } }), h('button', { type: 'submit' }, 'Fire event')),
    payload);
}

// Saved data -----------------------------------------------------------------------------------------

const wtf = { folders: null, dir: null, entries: null };
async function openWtf(dir) {
  wtf.dir = dir;
  wtf.entries = (await run('listWtf', { dir }))?.entries ?? [];
  showPage();
}
function savedPage() {
  const { savedVariables: saved } = session();
  const size = (bytes) => (bytes < 1024 ? `${bytes} bytes` : `${Math.round(bytes / 1024)} KB`);
  if (!wtf.folders) {
    wtf.folders = [];
    ask('findWtf').then(({ folders }) => { wtf.folders = folders.map((folder) => folder.dir ?? folder); if (tab === 'saved') showPage(); }, () => {});
  }
  return h('div', { className: 'sheet' },
    h('h2', {}, 'SavedVariables in Mecha'),
    saved.problem ? h('p', { style: 'color: var(--error)' }, saved.problem) : null,
    saved.files.length ? h('table', {}, h('tbody', {}, saved.files.map((file) => h('tr', {},
      h('td', { style: 'padding-left: 0' }, h('button', { className: 'link', onclick: () => run('openFile', { file: file.file }) }, `${file.addon}.lua`)),
      h('td', {}, file.scope === 'account' ? 'Account' : 'Character'), h('td', { className: 'num' }, size(file.bytes)), h('td', { className: 'soft' }, `saved ${clock(file.modifiedAt)}`))))) : h('p', { className: 'soft' }, 'Nothing saved yet. Mecha saves on reload and when the game closes, like the game does.'),
    h('div', { className: 'line' }, h('button', { onclick: () => confirm(`Delete what Mecha saved for ${own().map(({ name }) => name).join(', ')} and restart? Your real game settings are not touched.`) && run('resetSavedVariables') }, 'Start with empty settings')),
    h('h2', {}, 'Use settings from the game'),
    h('p', { className: 'soft' }, 'Copies the settings of one character into Mecha. The game’s own files are only read.'),
    h('div', { className: 'line' }, wtf.folders.map((dir) => h('button', { onclick: () => openWtf(dir), title: dir }, /_(\w+)_/.exec(dir)?.[1] ?? short(dir)))),
    wtf.entries && !wtf.entries.length ? h('p', { className: 'soft' }, 'No settings of this addon there.') : null,
    (wtf.entries ?? []).map((entry) => h('div', { className: 'line' },
      h('span', { className: 'grow' }, entry.character ? `${entry.character}, ${entry.realm}` : 'Account settings only', h('span', { className: 'soft' }, ` on ${entry.account}`)),
      h('button', { onclick: () => run('importSavedVariables', { dir: wtf.dir, account: entry.account, realm: entry.realm, character: entry.character }).then(() => say('Copied. The game is restarting with these settings.')) }, 'Use these'))));
}

// Tabs -----------------------------------------------------------------------------------------------

const PAGES = { problems: ['Problems', problemsPage], frames: ['Frames', framesPage], events: ['Events', eventsPage], saved: ['Saved data', savedPage] };

function syncTabs() {
  const count = toFix().length;
  $('tabs').replaceChildren(...Object.entries(PAGES).map(([name, [title]]) => h('button', {
    role: 'tab', 'aria-selected': String(name === tab), tabIndex: name === tab ? 0 : -1, onclick: () => { tab = name; syncTabs(); showPage(); },
  }, title, name === 'problems' && count > 0 ? h('b', {}, String(count)) : null)));
}
function showPage() {
  const page = $('page');
  const chosen = document.activeElement?.closest?.('.problem')?.dataset.id;
  const top = page.scrollTop;
  page.replaceChildren(...[PAGES[tab][1]()].flat(4).filter(Boolean));
  page.scrollTop = top;
  if (chosen) page.querySelector(`[data-id="${CSS.escape(chosen)}"]`)?.focus({ preventScroll: true });
}

// Console --------------------------------------------------------------------------------------------

const history = JSON.parse(localStorage.getItem('history') ?? '[]');
let at = history.length;
function buildConsole() {
  const input = h('textarea', { id: 'line', rows: 1, spellcheck: false, placeholder: 'Lua, or a /slash command', 'aria-label': 'Lua or slash command' });
  const as = h('select', { id: 'as', 'aria-label': 'Run as', title: 'Your addon’s code is tainted, Blizzard’s is not. That decides what may be called in combat.' });
  const send = () => {
    const text = input.value.trim();
    if (!text) return;
    if (history.at(-1) !== text) history.push(text);
    history.splice(0, history.length - 100);
    localStorage.setItem('history', JSON.stringify(history));
    at = history.length;
    input.value = '';
    // Errors are written into the console by the backend.
    (text.startsWith('/') ? ask('runSlash', { text }) : ask('runLua', { code: text, as: as.value || null })).catch(() => {});
  };
  input.addEventListener('keydown', (press) => {
    if (press.isComposing) return;
    const one = !input.value.includes('\n');
    if (press.key === 'Enter' && !press.shiftKey) { press.preventDefault(); send(); }
    if (one && (press.key === 'ArrowUp' || press.key === 'ArrowDown') && history.length) {
      press.preventDefault();
      at = Math.max(0, Math.min(history.length, at + (press.key === 'ArrowUp' ? -1 : 1)));
      input.value = history[at] ?? '';
    }
  });
  $('console').append(h('div', { id: 'log', tabIndex: 0, role: 'log', 'aria-label': 'Console output' }), h('div', { id: 'entry' }, input, as, h('button', { onclick: send }, 'Run'), h('button', { title: `Clear the console (${key('K')})`, onclick: clearLog }, 'Clear')));
  const split = $('split');
  const size = (height) => { const value = Math.max(90, Math.min(height, innerHeight - 220)); document.body.style.setProperty('--console', `${value}px`); localStorage.setItem('console', value); };
  if (localStorage.getItem('console')) size(Number(localStorage.getItem('console')));
  split.addEventListener('pointerdown', (down) => {
    split.setPointerCapture(down.pointerId);
    const start = $('console').offsetHeight + down.clientY;
    split.onpointermove = (move) => size(start - move.clientY);
    split.onpointerup = () => { split.onpointermove = null; };
  });
  split.addEventListener('keydown', (press) => { if (press.key === 'ArrowUp' || press.key === 'ArrowDown') size($('console').offsetHeight + (press.key === 'ArrowUp' ? 20 : -20)); });
}
function clearLog() { $('log').replaceChildren(); ask('clearConsole').catch(() => {}); }
function write(kind, text, title) {
  const log = $('log');
  const end = log.scrollHeight - log.scrollTop - log.clientHeight < 30;
  const line = h('div', { className: kind, title }, text);
  log.append(line);
  while (log.childElementCount > 1000) log.firstElementChild.remove();
  if (end) log.scrollTop = log.scrollHeight;
  return line;
}
function syncConsole() {
  const names = session().addons.map(({ name }) => name);
  const text = names.join();
  if ($('as').dataset.names === text) return;
  $('as').dataset.names = text;
  $('as').replaceChildren(...names.map((name) => h('option', { value: name }, `as ${name}`)), h('option', { value: '' }, 'as Blizzard'));
}

// Opening an addon -------------------------------------------------------------------------------------

let installed = null;
const needed = () => session()?.addons.filter(({ role }) => role !== 'addon') ?? [];
/** The macOS app calls these too, for folders chosen in its own dialog or dropped on it. */
window.mechaOpen = (paths) => run('open', { paths });
window.mechaAdd = (paths) => run('setDependencies', { paths: [...new Set([...needed().map(({ dir }) => dir), ...paths])] });
window.mechaBackground = ([file]) => run('setBackground', { kind: 'image', file });
async function chooseBackground() {
  controls.forEach((put) => put()); // the list goes back to what is shown now, in case nothing is chosen
  if (native('chooseImage')) return;
  const chosen = await run('chooseImage');
  if (chosen?.path) window.mechaBackground([chosen.path]);
}
async function chooseFolder(then) {
  if (native('chooseFolder', then)) return;
  const chosen = await run('chooseFolder');
  if (chosen?.path) window[then]([chosen.path]);
}
function openList(done) {
  const go = (paths) => { done(); run('open', { paths }); };
  const box = h('div', { className: 'open' });
  const draw = () => {
    const recent = state?.recents ?? [];
    const others = (installed ?? []).filter(({ dir }) => !recent.some(({ paths }) => paths.includes(dir)));
    const pick = (name, dir, paths) => h('button', { className: 'pick', onclick: () => go(paths) }, h('span', {}, name), h('span', { className: 'soft cut grow' }, short(dir)));
    box.replaceChildren(...[
      h('h2', {}, 'Open an addon'),
      recent.length > 0 && h('div', { className: 'list' }, recent.map(({ names, paths }) => pick(names.join(', '), paths[0], paths))),
      others.length > 0 && h('h3', {}, 'Installed in the game'),
      others.length > 0 && h('div', { className: 'list' }, others.map(({ name, dir }) => pick(name, dir, [dir]))),
      h('button', { onclick: () => { done(); chooseFolder('mechaOpen'); } }, 'Choose a folder'),
      session() && h('h2', { style: 'margin-top: 28px' }, `Load together with ${own().map(({ name }) => name).join(', ')}`),
      session() && h('p', { className: 'soft' }, 'For addons that yours needs or works with.'),
      session() && needed().map(({ name, dir }) => h('div', { className: 'with' }, h('span', { className: 'grow' }, name),
        h('button', { onclick: () => { done(); run('setDependencies', { paths: needed().map((addon) => addon.dir).filter((other) => other !== dir) }); } }, 'Remove'))),
      session() && h('div', { className: 'with' },
        h('select', { className: 'grow', 'aria-label': 'Addon to load too', onchange: (event) => { done(); window.mechaAdd([event.target.value]); } },
          h('option', { value: '' }, 'Add an installed addon'), others.filter(({ dir }) => !needed().some((addon) => addon.dir === dir)).map(({ name, dir }) => h('option', { value: dir }, name))),
        h('button', { onclick: () => { done(); chooseFolder('mechaAdd'); } }, 'Choose a folder')),
    ].filter(Boolean));
  };
  draw();
  ask('findAddons').then(({ addons }) => { installed = addons; draw(); }, () => {});
  return box;
}
function showOpen() {
  const dialog = h('dialog', { onclose: () => dialog.remove(), onclick: (click) => { if (click.target === dialog) dialog.close(); } });
  dialog.append(openList(() => dialog.close()));
  document.body.append(dialog);
  dialog.showModal();
}

// Messages ---------------------------------------------------------------------------------------------

function sync() {
  const now = session();
  for (const id of ['bar', 'work']) $(id).hidden = !now;
  $('welcome').hidden = Boolean(now);
  if (!now) {
    document.title = 'Mecha';
    if (!$('welcome').childElementCount) $('welcome').append(openList(() => {}));
    return;
  }
  $('welcome').replaceChildren();
  native('game', now.pid ?? 0);
  syncBar();
  controls.forEach((put) => put());
  syncConsole();
  syncTabs();
}

let known = '';
let shownAddon = null;
let loading = null;
function receive(message) {
  if (message.type === 'hello') hello = message;
  if (message.type === 'state') {
    const addon = JSON.stringify(message.session?.addons ?? null);
    if (addon !== known) { before = []; problems = []; $('log').replaceChildren(); Object.assign(wtf, { dir: null, entries: null }); }
    known = addon;
    state = message;
    const load = session()?.lastLoad;
    // The line goes above what the addon prints while it loads, and gets its time at the end.
    if (['starting', 'reloading'].includes(session()?.phase)) loading ??= write('mark', session().phase === 'starting' ? 'Starting' : 'Reloading');
    if (load && load.at !== seenLoad) {
      seenLoad = load.at;
      loading ??= write('mark', '');
      loading.textContent = `${load.kind === 'opened' ? 'Started' : 'Reloaded'} ${clock(load.at)}`;
      loading.title = load.files?.join('\n') ?? '';
      loading = null;
      if (tab === 'frames') findFrames();
    }
    sync();
    const fresh = !$('page').childElementCount || addon !== shownAddon;
    if (session() && (fresh || (tab === 'saved' && !$('page').contains(document.activeElement)))) showPage();
    shownAddon = addon;
  }
  if (message.type === 'problems') {
    const gone = toFix().filter(({ id }) => !message.problems.some((problem) => problem.id === id));
    // The backend empties the list when a load begins; what was in it then is what to compare with.
    if (session()?.phase === 'reloading' && gone.length) before = gone;
    problems = message.problems;
    dropped = message.dropped;
    if (session()) { syncBar(); syncTabs(); if (tab === 'problems') showPage(); }
  }
  if (message.type === 'console') write(message.entry.source, message.entry.text, clock(message.entry.at));
  if (message.type === 'bye') close();
}

function lost() {
  document.body.replaceChildren(h('div', { className: 'open' }, h('h2', {}, 'Mecha stopped'), h('p', {}, 'The game window was closed and its settings were saved if it still answered. Start Mecha again to go on.')));
}

addEventListener('keydown', (press) => {
  if (!session() || (mac ? !press.metaKey : !press.ctrlKey) || press.altKey) return;
  const action = {
    r: () => $('reload').disabled || reload(), k: clearLog, l: () => $('line').focus(), o: showOpen,
    ...Object.fromEntries(Object.keys(PAGES).map((name, index) => [String(index + 1), () => { tab = name; syncTabs(); showPage(); }])),
  }[press.key.toLowerCase()];
  if (!action || document.querySelector('dialog[open]')) return;
  press.preventDefault();
  action();
});
$('page').addEventListener('keydown', (press) => {
  const row = press.target.closest?.('.problem');
  if (!row || !['ArrowUp', 'ArrowDown'].includes(press.key)) return;
  const rows = [...$('page').querySelectorAll('.problem')].filter((item) => item.offsetParent);
  rows[rows.indexOf(row) + (press.key === 'ArrowDown' ? 1 : -1)]?.focus();
  press.preventDefault();
});
$('tabs').addEventListener('keydown', (press) => {
  const names = Object.keys(PAGES);
  const step = { ArrowRight: 1, ArrowLeft: -1 }[press.key];
  if (!step) return;
  tab = names[(names.indexOf(tab) + step + names.length) % names.length];
  syncTabs();
  showPage();
  $('tabs').querySelector('[aria-selected=true]').focus();
});

buildBar();
buildSituation();
buildConsole();
if (new URLSearchParams(location.search).has('demo')) import('./demo.js').then(({ demo }) => demo(receive, useDemo, (name) => { tab = name; }));
else connect(receive, lost);
