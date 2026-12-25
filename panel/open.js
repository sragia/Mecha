import { h } from './dom.js';
import { ask } from './link.js';

// Choosing what runs: a workspace, what was open before, or any addons that Mecha knows. Ticked ones are loaded together.

const RECENT = 5;
const CLIENTS = { _retail_: 'Retail', _xptr_: 'PTR', _ptr_: 'PTR', _beta_: 'Beta', _classic_: 'Classic', _classic_era_: 'Classic Era', _classic_ptr_: 'Classic PTR', _anniversary_: 'Anniversary' };
const clientName = (folder) => CLIENTS[folder] ?? folder.replace(/_/g, ' ').trim().replace(/\b\w/g, (letter) => letter.toUpperCase());
const sameSet = (a, b) => a.length === b.length && a.every((item) => b.includes(item));

let known = []; // kept, so that the list is there at once the next time

/**
 * `page` has `state()`, `run(command, args)`, `say(text)`, `short(path)` and `chooseFolder()`; `done()` closes the list.
 * Returns the element with `add(folders)`, which ticks more folders, and `update()` for a new state.
 */
export function openList(page, done = () => {}) {
  const session = () => page.state()?.session ?? null;
  const loaded = () => session()?.addons.map(({ dir }) => dir) ?? [];
  const folders = []; // chosen here, not opened yet
  const ticked = new Set(loaded());
  const first = new Set(ticked); // stay on top, so that no row moves when it is ticked
  let saving = null; // what the form for a workspace holds
  let asked = null; // the workspace that is being renamed or deleted: { id, what }
  let drawn = null; // the part of the state that is shown

  const search = h('input', {
    type: 'text', className: 'search', placeholder: 'Search your addons', 'aria-label': 'Search your addons', spellcheck: false, autocomplete: 'off', oninput: drawList,
    onkeydown: (press) => {
      if (press.key !== 'Enter' || press.isComposing) return;
      press.preventDefault();
      if (!search.value.trim()) return open();
      const [match] = rows();
      if (match) tick(match, true);
      search.value = '';
      drawList();
    },
  });
  const list = h('div', { className: 'scroll' });
  const foot = h('div', { className: 'foot' });
  const box = h('div', { className: 'open' }, h('div', { className: 'top' }, search), list, foot);

  const matches = (...texts) => {
    const text = texts.flat().join(' ').toLowerCase();
    return search.value.toLowerCase().split(/\s+/).every((word) => text.includes(word));
  };
  const isTicked = ({ paths }) => paths.every((dir) => ticked.has(dir));
  const rows = () => known.filter(({ name, parts, paths }) => matches(name, parts, paths))
    .sort((a, b) => b.paths.some((dir) => first.has(dir)) - a.paths.some((dir) => first.has(dir)));
  const chosen = () => known.filter(isTicked);

  function tick({ paths }, on) {
    for (const dir of paths) on ? ticked.add(dir) : ticked.delete(dir);
    drawFoot();
  }
  async function go(work) {
    done();
    const result = await work;
    if (result?.missing?.length) page.say(`Opened without ${result.missing.join(', ')}: the folder is gone.`);
  }
  const openPaths = (paths) => go(page.run('open', { paths }));
  const isOpen = () => session() && sameSet(chosen().flatMap(({ paths }) => paths), loaded());
  function open() {
    const paths = chosen().flatMap((row) => row.paths);
    if (paths.length && !isOpen()) openPaths(paths);
  }

  // Workspaces and recent sets: a click opens them ------------------------------------------------------

  const quick = (title, note, action, acts) => h('div', { className: 'pick' },
    h('button', { className: 'what', onclick: action }, h('span', { className: 'name cut' }, title), h('span', { className: 'soft cut grow' }, note)),
    h('span', { className: 'acts' }, acts));
  const act = (label, action) => h('button', { className: 'link', onclick: action }, label);
  const ask1 = (id, what) => { asked = id && { id, what }; drawList(); };

  function workspaceRow({ id, name, names, ownSettings }) {
    if (asked?.id === id && asked.what === 'delete') {
      return h('div', { className: 'pick sure' }, h('span', { className: 'grow' }, `Delete ${name}${ownSettings ? ' and the settings saved in it' : ''}? The addons stay.`),
        h('button', { onclick: () => { page.run('deleteWorkspace', { id }); ask1(null); } }, 'Delete'), h('button', { onclick: () => ask1(null) }, 'Keep'));
    }
    if (asked?.id === id) {
      const input = h('input', { type: 'text', value: name, 'aria-label': 'Name of the workspace', className: 'grow', maxLength: 60 });
      const save = async (event) => { event.preventDefault(); if (input.value.trim() && input.value !== name) await page.run('renameWorkspace', { id, name: input.value }); ask1(null); };
      const form = h('form', { className: 'pick sure', onsubmit: save, onkeydown: (press) => { if (press.key === 'Escape') { press.preventDefault(); press.stopPropagation(); ask1(null); } } },
        input, h('button', { type: 'submit' }, 'Rename'), h('button', { type: 'button', onclick: () => ask1(null) }, 'Cancel'));
      setTimeout(() => input.select());
      return form;
    }
    const isCurrent = session()?.workspace === id;
    return quick(name, `${isCurrent ? 'Open now: ' : ''}${names.join(', ')}`, () => go(page.run('openWorkspace', { id })), [act('Rename', () => ask1(id, 'rename')), act('Delete', () => ask1(id, 'delete'))]);
  }
  const recentRow = ({ names, paths }) => quick(names.join(', '), paths.length > 1 ? '' : page.short(paths[0]), () => openPaths(paths), act('Remove', () => page.run('forgetRecent', { paths })));

  // Every addon: a tick loads it with the others ---------------------------------------------------------

  function addonRow(row) {
    const { name, paths, parts, clients } = row;
    const inGame = clients.length && /[\\/]Interface[\\/]AddOns[\\/]/i.test(paths[0]);
    const box = h('input', { type: 'checkbox', checked: isTicked(row), onchange: () => tick(row, box.checked) });
    return h('div', { className: 'pick' },
      h('label', { className: 'what' }, box, h('span', { className: 'name cut' }, name),
        h('span', { className: 'soft cut grow', title: parts.length ? `With ${parts.join(', ')}` : paths[0] },
          `${inGame ? clients.map(clientName).join(', ') : page.short(paths[0])}${parts.length ? `, with ${parts.length} part${parts.length > 1 ? 's' : ''}` : ''}`)),
      h('span', { className: 'acts' }, act('Open only this', () => openPaths(paths))));
  }

  const part = (title, found, action = null) => (found.length || action) && h('section', {}, h('h2', {}, h('span', { className: 'grow' }, title), action), found);

  function drawList() {
    const { workspaces = [], recents = [] } = page.state() ?? {};
    const all = rows();
    const top = list.scrollTop;
    list.replaceChildren(...[
      part('Workspaces', workspaces.filter(({ name, names }) => matches(name, names)).map(workspaceRow)),
      part('Recent', recents.filter(({ names, paths }) => matches(names, paths)).slice(0, RECENT).map(recentRow)),
      part('All addons', all.map(addonRow), h('button', { onclick: page.chooseFolder }, 'Add a folder')),
      !all.length && h('p', { className: 'soft none' }, search.value.trim() ? 'Nothing matches.' : 'Add the folder of an addon: the one with the .toc file in it, or one with several addons.'),
    ].filter(Boolean));
    list.scrollTop = top;
  }

  function drawFoot() {
    const names = chosen().map(({ name }) => name);
    if (saving && names.length) return foot.replaceChildren(saveForm());
    saving = null;
    foot.replaceChildren(
      h('span', { className: `cut grow${names.length ? '' : ' soft'}`, title: names.join(', ') }, names.join(', ') || 'Tick addons to load them together'),
      h('button', { disabled: !names.length, onclick: startSaving }, 'Save as workspace'),
      h('button', { className: 'main', disabled: !names.length || isOpen(), onclick: open }, names.length > 1 ? `Open ${names.length} addons` : 'Open'));
  }

  function startSaving() {
    const current = page.state().workspaces.find(({ id }) => id === session()?.workspace);
    saving = { name: current?.name ?? '', ownSettings: current?.ownSettings ?? false };
    drawFoot();
    foot.querySelector('input').select();
  }
  function saveForm() {
    const hint = h('p', { className: 'soft' });
    const tell = () => {
      const other = page.state().workspaces.find(({ name }) => name.toLowerCase() === saving.name.trim().toLowerCase());
      hint.textContent = other ? `${other.name} exists already and gets these addons.` : saving.ownSettings ? 'It starts with the settings that the addons have now, and changes stay in it.' : 'The addons keep the settings that they have everywhere else.';
    };
    const cancel = () => { saving = null; drawFoot(); };
    const form = h('form', {
      onsubmit: (event) => {
        event.preventDefault();
        if (saving.name.trim()) go(page.run('saveWorkspace', { ...saving, paths: chosen().flatMap(({ paths }) => paths) }));
      },
      onkeydown: (press) => { if (press.key === 'Escape') { press.preventDefault(); press.stopPropagation(); cancel(); } },
    },
    h('div', { className: 'line' },
      h('input', { type: 'text', className: 'grow', placeholder: 'Name, for example Raid night', 'aria-label': 'Name of the workspace', value: saving.name, maxLength: 60, oninput: (event) => { saving.name = event.target.value; tell(); } }),
      h('button', { type: 'button', onclick: cancel }, 'Cancel'), h('button', { type: 'submit', className: 'main' }, isOpen() ? 'Save' : 'Save and open')),
    h('label', {}, h('input', { type: 'checkbox', checked: saving.ownSettings, onchange: (event) => { saving.ownSettings = event.target.checked; tell(); } }), 'Separate saved settings'), hint);
    tell();
    return form;
  }

  async function find() {
    const { addons } = await ask('findAddons', { folders });
    known = addons;
    drawList();
    drawFoot();
  }
  drawList();
  drawFoot();
  find().catch(() => {});

  return Object.assign(box, {
    /** Ticks folders that were chosen in a dialog of the system or dropped here. */
    async add(paths) {
      const before = new Set(known.flatMap((row) => row.paths));
      folders.push(...paths);
      try {
        await find();
      } catch (error) {
        folders.length -= paths.length;
        return page.say(error.message);
      }
      // A folder may be a link, or hold several addons: what is new belongs to it.
      for (const row of known) if (row.paths.some((dir) => paths.includes(dir) || !before.has(dir))) { tick(row, true); row.paths.forEach((dir) => first.add(dir)); }
      search.value = '';
      drawList();
    },
    /** The state changes all the time, so this only draws when it is about this list and nobody is typing in it. */
    update() {
      const { workspaces = [], recents = [] } = page.state() ?? {};
      const now = JSON.stringify([workspaces, recents, loaded(), session()?.workspace]);
      if (now === drawn || asked?.what === 'rename') return;
      drawn = now;
      drawList();
      if (!saving) drawFoot();
    },
    focusSearch: () => search.focus(),
  });
}
