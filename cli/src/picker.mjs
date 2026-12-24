import { homedir } from 'node:os';
import path from 'node:path';
import { createInterface } from 'node:readline/promises';
import { addonsMeantBy, installedAddons } from './discover.mjs';
import { RECENTS_FILE } from './paths.mjs';
import { Recents } from './recents.mjs';
import { bold, dim } from './report.mjs';

const SHOWN = 20;

/** What can be picked: recent addons first, then installed ones that are not among them. */
export function pickerChoices(recents, installed) {
  const known = new Set(recents.flatMap(({ paths }) => paths));
  return [
    ...recents.map(({ names, paths }) => ({ name: names.join(', '), paths, note: paths[0] })),
    ...installed.filter(({ dir }) => !known.has(dir)).map(({ name, dir }) => ({ name, paths: [dir], note: dir })),
  ];
}

/** What an answer means: the folders to open, or null when it means nothing. */
export function pickerAnswer(text, choices) {
  const answer = text.trim().replace(/^(["'])(.*)\1$/, '$2');
  if (!answer) return choices[0]?.paths ?? null;
  if (/^\d+$/.test(answer) && choices[Number(answer) - 1]) return choices[Number(answer) - 1].paths;
  const named = choices.find(({ name }) => name.toLowerCase() === answer.toLowerCase());
  if (named) return named.paths;
  const folder = answer.startsWith('~') ? path.join(homedir(), answer.slice(1)) : answer;
  const addons = addonsMeantBy(folder);
  return addons.length ? addons.map(({ dir }) => dir) : null;
}

/** Asks in the terminal which addon to open. Resolves to folders, or null when the user leaves. */
export async function pickAddon({ input = process.stdin, output = process.stdout, choices = pickerChoices(new Recents(RECENTS_FILE).list(), installedAddons()) } = {}) {
  const shown = choices.slice(0, SHOWN);
  const width = Math.max(0, ...shown.map(({ name }) => name.length));
  shown.forEach(({ name, note }, index) => output.write(`${String(index + 1).padStart(3)}  ${bold(name.padEnd(width))}  ${dim(note)}\n`));
  if (choices.length > shown.length) output.write(dim(`     and ${choices.length - shown.length} more; type a name\n`));
  const lines = createInterface({ input, output });
  const left = new Promise((resolve) => lines.once('close', () => resolve(null)));
  try {
    const question = shown.length ? `Number, name or addon folder (Enter: ${shown[0].name}): ` : 'Addon folder: ';
    for (;;) {
      const answer = await Promise.race([lines.question(question), left]);
      if (answer === null) return null;
      const picked = pickerAnswer(answer, choices);
      if (picked) return picked;
      output.write('No addon there. An addon folder has a .toc file in it.\n');
    }
  } finally {
    lines.close();
  }
}
