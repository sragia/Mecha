import { shortPath } from './log.mjs';

const colour = process.stdout.isTTY && !process.env.NO_COLOR;
const paint = (code) => (text) => (colour ? `\x1b[${code}m${text}\x1b[0m` : text);
export const red = paint(31);
export const green = paint(32);
export const yellow = paint(33);
export const bold = paint(1);
export const dim = paint(2);

const place = (item) => (item.file ? `${shortPath(item.file)}${item.line ? `:${item.line}` : ''}` : item.path ? `${item.path}:${item.line}` : item.addon ?? 'unknown place');

export function errorLines(error, { stack = true } = {}) {
  const lines = [`${red('error')} ${place(error)}: ${error.message}${error.count > 1 ? dim(` (${error.count} times)`) : ''}`];
  if (error.handler) lines.push(dim(`    in ${error.handler}`));
  if (stack) lines.push(...error.stack.slice(0, 8).map((line) => dim(`    ${line}`)));
  return lines;
}

/** Calls that Mecha answered with a default: no fault of the addon, but nothing that builds on them is proved. */
export const unmodelledLines = (calls) => calls.map((call) => `${yellow('not simulated')} ${call.message}${call.file ? `, at ${place(call)}` : ''}`);

export const problemLine = (problem) => `${red('error')} ${place(problem)}: ${problem.message}`;

export function blockedLines(items) {
  const counts = new Map();
  for (const item of items) {
    const key = `${item.kind}|${item.addon}|${item.action}|${item.file}|${item.line}`;
    counts.set(key, { item, count: (counts.get(key)?.count ?? 0) + 1 });
  }
  return [...counts.values()].map(
    ({ item, count }) => `${yellow(item.kind)} ${item.action} (tainted by ${item.addon ?? 'a macro'}) at ${place({ ...item, addon: null })}${count > 1 ? dim(` (${count} times)`) : ''}`,
  );
}

export const print = (lines) => process.stdout.write(`${[lines].flat().join('\n')}\n`);
export const json = (value) => process.stdout.write(`${JSON.stringify(value, null, 2)}\n`);
export const seconds = (ms) => `${(ms / 1000).toFixed(2)} s`;
