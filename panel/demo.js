// Made-up content for working on the window without a game: index.html?demo, &tab=frames, &case=clean|broken|welcome|first. A link to example/missing does not work.
export function demo(receive, useDemo, setTab) {
  const query = new URLSearchParams(location.search);
  const kind = query.get('case');
  const at = new Date(2026, 11, 24, 17, 48, 2).getTime();
  const home = '/Users/me';
  const problem = (more) => ({ severity: 'error', side: 'addon', owner: 'ExalityUI', detail: null, stack: [], count: 1, lastAt: at, file: `${home}/${more.path}`, id: `${more.path}${more.line}`, ...more });
  const source = {
    230: ['        for index = 1, #units do', '            local unit = units[index]', '            local text = healthText:GetText()', '            if text ~= frame.lastText then', '                frame.lastText = text', '            end'],
    88: ['    local function Reposition()', '        local anchor = self.anchor or UIParent', '        self.bar:SetPoint("CENTER", anchor)', '        self.bar:Show()', '    end'],
    41: ['local locale = GetLocale()', 'if (locale == "enUS" then', '    return', 'end'],
  };
  const list = [
    problem({ kind: 'luaError', path: 'ExalityUI/Modules/UnitFrames/Health.lua', line: 232, message: "attempt to compare local 'text' (a secret string value, while execution tainted by 'ExalityUI')", detail: 'OnEvent of ElvUF_Target, UNIT_HEALTH', count: 14, stack: ["Interface/AddOns/ExalityUI/Modules/UnitFrames/Health.lua:233: in function 'UpdateText'", 'Interface/AddOns/ExalityUI/Core.lua:71: in function <...>'] }),
    problem({ kind: 'blocked', path: 'ExalityUI/Modules/ActionBars.lua', line: 90, message: 'ExalityUIBar1:SetPoint()', count: 2, stack: ["Interface/AddOns/ExalityUI/Modules/ActionBars.lua:90: in function 'Reposition'"] }),
    problem({ kind: 'unknownApi', severity: 'note', path: 'ExalityUI/Core.lua', line: 12, message: 'GetSpellInfo is not in 12.2, so it is nil' }),
    problem({ kind: 'unmodelledApi', severity: 'note', side: 'simulator', path: 'ExalityUI/Core.lua', line: 30, message: 'C_Housing.GetCurrentHouseInfo is missing in the simulator' }),
  ];
  const broken = problem({ id: 'held:1', kind: 'syntax', path: 'ExalityUI/Locales/enUS.lua', line: 42, message: "')' expected near 'then'" });
  const place = (name, description) => ({ name, description, unmodelled: ['enemies stand in fixed places, and no camera moves their nameplates', 'no combat log or damage meter data'] });
  const session = {
    addons: [{ name: 'ExalityUI', dir: `${home}/ExalityUI`, role: 'addon' }], client: 'retail', workspace: null, phase: 'running', message: null, held: kind === 'broken', pendingChanges: false, autoReload: true, needsRestart: [],
    lastLoad: { kind: 'reloaded', at, ms: 1870, files: ['Modules/UnitFrames/Health.lua'] }, scenario: 'party-dungeon', combat: true,
    scenarios: [
      place('combat', 'Alone in the open world, fighting three enemies. Combat lockdown and combat secrets are on.'), place('dead', 'The player died in the open world.'), place('max-auras', '40 buffs and 40 debuffs.'),
      place('mythic-plus', 'Active keystone run.'), place('party-dungeon', 'In a five-player dungeon with a full party, between pulls. Map restriction only; pass combat = true to pull.'), place('pvp-arena', 'Arena match.'), place('pvp-battleground', 'Battleground.'), place('raid', 'In a raid instance with 30 players, between bosses. Map restriction only, as in a dungeon (assumed); pass combat = true to pull trash.'), place('raid-boss', 'Raid encounter.'), place('solo-idle', 'Alone in the open world.'), place('vehicle', 'Driving a vehicle.'),
    ],
    classes: [{ name: 'Paladin', specs: ['Holy', 'Protection', 'Retribution'] }, { name: 'Monk', specs: ['Brewmaster', 'Mistweaver', 'Windwalker'] }], races: ['Human', 'Dwarf'],
    character: { class: 'Paladin', spec: 'Retribution', race: 'Human' }, display: { width: null, height: null, uiScale: null }, screen: { width: 3024, height: 1964 },
    live: { players: 5, enemies: 5, rotDamage: 0, xp: null, moving: false, mounted: false, flying: false, falling: false, swimming: false },
    savedVariables: { dir: '', savedAt: at, problem: null, files: [{ addon: 'ExalityUI', scope: 'account', file: '', bytes: 48210, modifiedAt: at }] },
  };
  const frame = (name, type, width, height, x, y, strata, level) => ({ name, type, width, height, x, y, strata, level, visible: true, addon: 'ExalityUI', details: ['anchored CENTER to UIParent CENTER 0, 0'] });
  const addOns = (client) => `/Applications/World of Warcraft/${client}/Interface/AddOns`;
  const installed = (name, clients, parts = []) => ({ name, parts: parts.map((part) => `${name}_${part}`), clients, paths: ['', ...parts.map((part) => `_${part}`)].map((part) => `${addOns(clients[0])}/${name}${part}`) });
  const known = [
    installed('!BugGrabber', ['_retail_']), installed('BigWigs', ['_retail_', '_xptr_'], ['Core', 'Options', 'Plugins']), installed('BugSack', ['_retail_']), installed('Cell', ['_retail_']),
    installed('Details', ['_retail_'], ['Streamer', 'TinyThreat']), { name: 'ExalityUI', parts: [], clients: ['_retail_', '_xptr_'], paths: [`${home}/ExalityUI`] }, { name: 'IsItWorth', parts: [], clients: [], paths: [`${home}/Projects/IsItWorth`] },
    installed('OmniCC', ['_retail_'], ['Config']), installed('Plater', ['_retail_']), installed('Questie', ['_classic_era_']), installed('WeakAuras', ['_retail_'], ['Options']),
  ];
  known.forEach((addon) => { addon.download = null; });
  const downloaded = (name, link, version) => ({ name, parts: [], clients: [], paths: [`${home}/Library/Application Support/mecha/downloads/${name}/addons/${name}`], download: { id: link.slice(19).replace('/', '-'), link, from: 'GitHub', version, isFixed: false, fetchedAt: at } });
  known.push(downloaded('HidingBar', 'https://github.com/sfmict/HidingBar', '12.2.1'));
  const wait = (ms) => new Promise((resolve) => setTimeout(resolve, ms));
  const pathsOf = (...names) => names.flatMap((name) => known.find((addon) => addon.name === name).paths);
  const workspaces = kind === 'first' ? [] : [
    { id: 'raid-night', name: 'Raid night', names: ['ExalityUI', 'BigWigs', 'Details'], paths: pathsOf('ExalityUI', 'BigWigs', 'Details'), ownSettings: false },
    { id: 'fresh-install', name: 'Fresh install', names: ['ExalityUI'], paths: pathsOf('ExalityUI'), ownSettings: true },
  ];
  useDemo((command, { line, link } = {}) => ({
    download: async () => {
      if (link.includes('example/missing')) throw new Error('GitHub has no repository example/missing that you may read.');
      for (let mb = 0; mb <= 4; mb += 0.5) { receive({ type: 'download', link, text: `Downloading ${mb.toFixed(1)} of 4.0 MB`, share: mb / 4 }); await wait(250); }
      const [, , , owner, repo] = link.split('/');
      known.push(downloaded(repo, link, 'v3.1.0'));
      return { id: `${owner}-${repo}`, version: 'v3.1.0', was: null, paths: [], missing: [], edited: [] };
    },
    readLines: () => { const [from, lines] = Object.entries(source).map(([first, text]) => [Number(first), text]).find(([first, text]) => line >= first && line < first + text.length) ?? [0, []]; return { from, lines }; },
    findAddons: () => ({ addons: kind === 'first' ? [] : known }),
    listFrames: () => ({ total: 3, frames: [frame('ExalityUIOptions', 'Frame', 1100, 720, 410, 180, 'DIALOG', 100), frame('ExalityUIOptions.CloseButton', 'Button', 32, 32, 1468, 188, 'DIALOG', 120), frame('ExalityUIBar1', 'Frame', 480, 36, 720, 1010, 'MEDIUM', 4)] }),
    listEvents: () => ({ events: [{ name: 'PLAYER_TARGET_CHANGED', payload: [] }, { name: 'UNIT_HEALTH', payload: ['unitTarget'] }] }),
    findWtf: () => ({ folders: ['/Applications/World of Warcraft/_retail_/WTF', '/Applications/World of Warcraft/_xptr_/WTF'] }),
  })[command]?.() ?? null);
  setTab(query.get('tab') ?? 'problems');
  receive({ type: 'hello', home, editors: [{ id: 'vscode', name: 'Visual Studio Code' }, { id: 'default', name: 'System default' }] });
  const closed = ['welcome', 'first'].includes(kind);
  const recents = kind === 'first' ? [] : [['ExalityUI'], ['ExalityUI', 'BugSack', '!BugGrabber'], ['IsItWorth']].map((names) => ({ names, paths: pathsOf(...names) }));
  const clients = [{ name: 'retail', label: 'Retail', missing: [] }, { name: 'forever', label: 'WoW Forever', missing: ['engine'] }];
  const state = { type: 'state', clients, session: closed ? null : session, workspaces, recents, editor: 'vscode', sound: { muted: true, volume: 0.8, live: true }, background: { kind: 'default', file: null } };
  if (!closed && kind !== 'broken') {
    receive({ ...state, session: { ...session, phase: 'reloading', lastLoad: null } });
    receive({ type: 'problems', problems: [problem({ kind: 'luaError', path: 'ExalityUI/Modules/Minimap.lua', line: 1926, message: "attempt to index field 'roundBorder' (a nil value)" })], dropped: 0 });
    receive({ type: 'problems', problems: [], dropped: 0 });
  }
  receive(state);
  if (closed) return;
  receive({ type: 'problems', problems: kind === 'clean' ? [] : kind === 'broken' ? [broken] : list, dropped: 0 });
  for (const [from, text] of [['output', 'ExalityUI 1.0.0-dev loaded, /exui opens the options'], ['input', 'return UnitHealth("target")'], ['result', '<secret number>'], ['input', '/exui unlock'], ['output', 'Frames unlocked']]) receive({ type: 'console', entry: { at, source: from, text } });
}
