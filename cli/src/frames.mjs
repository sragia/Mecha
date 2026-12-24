// The engine describes frames as indented text; front ends get fields instead.

const LINE = /^( *)(.+?) \[(\w+)\] \((-?[\d.]+)x(-?[\d.]+)\)(?: \[[^\]]*\])* (visible|hidden) (\w+):(-?\d+)(?: @(\S+))?.*? x=(-?[\d.]+), y=(-?[\d.]+)/;
const DETAIL = /^ *\[(anchor|texture|atlas)\] (.+)$/;

/**
 * Every frame, texture and text of a tree. A region without a creator of its own belongs to its
 * parent's, and a part known only by its key is named after the nearest parent with a name.
 */
export function parseFrames(text) {
  const frames = [];
  const parents = [];
  for (const line of text.split('\n')) {
    const detail = DETAIL.exec(line);
    if (detail) {
      frames.at(-1)?.details.push(`${detail[1]} ${detail[2]}`);
      continue;
    }
    const match = LINE.exec(line);
    if (!match) continue;
    const [, { length: indent }, name, type, width, height, shown, strata, level, addon, x, y] = match;
    while (parents.length && parents.at(-1).indent >= indent) parents.pop();
    const parent = parents.at(-1);
    const anonymous = name === '(anonymous)';
    const frame = {
      name: anonymous ? null : name.startsWith('.') && parent?.path ? parent.path + name : name,
      type, width: Number(width), height: Number(height), x: Number(x), y: Number(y),
      visible: shown === 'visible', strata, level: Number(level), addon: addon ?? parent?.addon ?? null, details: [],
    };
    parents.push({ indent, path: frame.name ?? (parent?.path ? `${parent.path}.?` : null), addon: frame.addon });
    frames.push(frame);
  }
  return frames;
}
