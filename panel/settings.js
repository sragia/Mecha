// Everything that can be changed about the open game, as data. The options window builds its page from this and the
// backend sends it to the menu under the gear in the game window, so both always offer the same.

export const PLACES = {
  'solo-idle': 'Open world', combat: 'Open world, fighting', 'party-dungeon': 'Dungeon', 'mythic-plus': 'Mythic+', raid: 'Raid', 'raid-boss': 'Raid boss',
  'pvp-arena': 'Arena', 'pvp-battleground': 'Battleground', 'max-auras': '40 buffs and debuffs', vehicle: 'In a vehicle', dead: 'Dead',
};
const ORDER = Object.keys(PLACES);
const rank = ({ name }) => (ORDER.includes(name) ? ORDER.indexOf(name) : ORDER.length);

const numbers = (usual, value) => [...new Set([...usual, value])].sort((a, b) => a - b);
const names = (list) => list.map((name) => [name, name]);

const groupName = (players) => (players === 1 ? 'Alone' : players > 5 ? `Raid of ${players}` : `${players} players`);
const EXPERIENCE = [[null, 'Max level'], [0, 'Empty bar'], [0.35, 'Third full'], [0.95, 'Almost full']];

function resolutions({ screen, display }) {
  const all = [[1280, 720], [1920, 1080], [2560, 1440], [3440, 1440], [3840, 2160], [screen?.width, screen?.height], [display.width, display.height]];
  const sizes = [...new Map(all.filter(([width]) => width).map((size) => [size.join(), size])).values()].sort((a, b) => a[0] - b[0] || a[1] - b[1]);
  return [[null, 'Fit the window'], ...sizes.map((size) => [size, size.join(' × ')])];
}

function backgrounds({ file }) {
  return [['default', 'Picture'], ['black', 'Black'], ...(file ? [['image', file.split(/[\\/]/).pop()]] : []), ['choose', 'Choose a picture…']];
}

const LONGEST = 34;
const setName = (all) => {
  const text = all.join(', ');
  return text.length <= LONGEST || all.length < 3 ? text : `${all[0]} and ${all.length - 1} more`;
};

/**
 * What is loaded, as a setting like those below: workspaces and the addons opened before. Null when there is nothing to choose.
 * The options window has a list of its own for this.
 */
export function loadedSetting({ session, workspaces, recents }) {
  const own = session.addons.filter(({ role }) => role === 'addon');
  const paths = own.map(({ dir }) => dir);
  const isOpen = (item) => !session.workspace && item.paths.length === paths.length && item.paths.every((dir) => paths.includes(dir));
  const options = [
    ...workspaces.map(({ id, name }) => [{ workspace: id }, name]),
    ...(session.workspace ? [] : [[{ paths }, setName(own.map(({ name }) => name))]]),
    ...recents.filter((item) => !isOpen(item)).map((item) => [{ paths: item.paths }, setName(item.names)]),
  ];
  return options.length < 2 ? null : {
    id: 'loaded', label: 'Loaded', kind: 'choice', value: session.workspace ? { workspace: session.workspace } : { paths }, options,
    act: ({ workspace, paths: others }) => (workspace ? ['openWorkspace', { id: workspace }] : ['open', { paths: others }]),
  };
}

/**
 * The settings of the open session, in groups, from the `state` that the backend sends. An item is
 *   { id, label, kind: 'choice', value, options: [[value, label], ...], act }  one of several values, or
 *   { id, label, kind: 'switch', value, act }                                  on or off; `half` ones fit side by side.
 * `act(value)` returns the command of the control protocol that makes the change, with its arguments.
 */
export function settings(state) {
  const { session, background, sound } = state;
  const { live: now, character, display } = session;
  const live = (key, label, options) => ({ id: key, label, kind: 'choice', value: now[key], options, act: (value) => ['setLive', { [key]: value }] });
  const looks = (key, label, options) => ({ id: key, label, kind: 'choice', value: character[key], options, act: (value) => ['setCharacter', { [key]: value }] });
  const flag = (label) => {
    const key = label.toLowerCase();
    return { id: key, label, kind: 'switch', half: true, value: now[key], act: (value) => ['setLive', { [key]: value }] };
  };
  return [
    { title: 'Client', items: [{
      id: 'client', label: 'Client', kind: 'choice', value: session.client,
      options: state.clients.map(({ name, label, missing }) => [name, missing.length ? `${label} (not set up)` : label]),
      act: (client) => ['setClient', { client }],
    }] },
    { title: 'Place', items: [
      {
        id: 'place', label: 'Place', kind: 'choice', value: session.scenario ?? 'solo-idle',
        options: [...session.scenarios].sort((a, b) => rank(a) - rank(b)).map(({ name }) => [name, PLACES[name] ?? name]),
        act: (name) => ['setScenario', { name }],
      },
    ] },
    { title: 'Right now', items: [
      { id: 'combat', label: 'In combat', kind: 'switch', value: Boolean(session.combat), act: (on) => ['setCombat', { on }] },
      live('players', 'Group', numbers([1, 2, 3, 4, 5, 10, 15, 20, 25, 30], now.players).map((players) => [players, groupName(players)])),
      live('enemies', 'Enemies', numbers([0, 1, 3, 5, 10, 20], now.enemies).map((count) => [count, count ? String(count) : 'None'])),
      live('rotDamage', 'Damage taken', ['None', 'Light', 'Medium', 'Heavy', 'Deadly'].map((name, index) => [index, name])),
      ...['Moving', 'Mounted', 'Flying', 'Falling', 'Swimming'].map(flag),
    ] },
    { title: 'Character', items: [
      looks('class', 'Class', names(session.classes.map(({ name }) => name))),
      looks('spec', 'Spec', names(session.classes.find(({ name }) => name === character.class)?.specs ?? [])),
      looks('race', 'Race', names(session.races)),
      live('xp', 'Experience', EXPERIENCE.some(([value]) => value === now.xp) ? EXPERIENCE : [...EXPERIENCE, [now.xp, `${Math.round(now.xp * 100)} %`]]),
    ] },
    { title: 'Display', items: [
      {
        id: 'size', label: 'Resolution', kind: 'choice', value: display.width ? [display.width, display.height] : null, options: resolutions(session),
        act: (size) => ['setDisplay', { size: size && { width: size[0], height: size[1] } }],
      },
      {
        id: 'uiScale', label: 'UI scale', kind: 'choice', value: display.uiScale,
        options: [[null, 'Automatic'], ...numbers([0.64, 0.7, 0.8, 0.9, 1], display.uiScale ?? 1).map((value) => [value, String(value)])],
        act: (uiScale) => ['setDisplay', { uiScale }],
      },
      {
        id: 'background', label: 'Background', kind: 'choice', value: background.kind, options: backgrounds(background),
        act: (kind) => (kind === 'choose' ? ['chooseBackground', {}] : ['setBackground', { kind }]),
      },
      { id: 'sound', label: 'Sound', kind: 'switch', value: !sound.muted, act: (on) => ['setSound', { muted: !on }] },
    ] },
  ];
}
