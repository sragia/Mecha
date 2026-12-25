import { loadedSetting, settings } from '../../panel/settings.js';
import { CliError } from './errors.mjs';

// The menu under the gear of the game window. The engine draws it, the settings in it are those of the
// options window, and both change them with the same commands. It can also switch to other addons.

const all = (state) => {
  const loaded = loadedSetting(state);
  return [...(loaded ? [{ title: 'Addons', items: [loaded] }] : []), ...settings(state)];
};
const same = (a, b) => JSON.stringify(a) === JSON.stringify(b);
const allowed = ({ kind, options }, value) => (kind === 'switch' ? typeof value === 'boolean' : options.some(([each]) => same(each, value)));

/** What the engine draws, or null while the game has not said yet what there is. `wrong` is why the last change did not work. */
export function gameMenu(state, problems, wrong) {
  if (!state.session?.scenarios.length) return null;
  const count = problems.filter(({ side, severity }) => side === 'addon' && severity !== 'note').length;
  return {
    groups: all(state).map(({ title, items }) => ({ title, items: items.map(({ act, ...item }) => item) })),
    actions: [
      { id: 'reload', label: 'Reload' },
      count ? { id: 'options', label: `Show ${count} problem${count === 1 ? '' : 's'}`, problem: true } : { id: 'options', label: 'Open Mecha’s window' },
    ],
    problem: wrong,
  };
}

/** The command that makes the change, with its arguments: `[name, args]`. */
export function menuCommand(state, { id, value }) {
  if (id === 'reload') return ['reload', {}];
  if (id === 'options') return ['showOptions', {}];
  const item = state.session && all(state).flatMap(({ items }) => items).find((each) => each.id === id);
  if (!item || !allowed(item, value)) throw new CliError(`"${id}" cannot be ${JSON.stringify(value)}.`);
  return item.act(value);
}
