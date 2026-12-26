/**
 * Scripts in XML files. The client names the code of a handler after its file and the line of its element, as in
 * `[string "*Frames.xml:19_OnClick"]:2:`, and that of a <Script> after the file: `[string "Interface/AddOns/Foo/Frames.xml:<Scripts>"]:3:`.
 * A long name is cut. The lines of both count from the first one that has code.
 */
const SCRIPT = /^\[(?:string ")?(?:\*([^"\]\n]+\.xml):(\d+)_(\w+)|([^"\]\n]*\.xml):<Scr[^"\]\n]*)"?\]:(\d+): ?/i;

/** The same without brackets, as in a cleaned stack. */
const BLOCK = /^(Interface\/[^"\]\n]*\.xml):<Scripts>:(\d+): /i;

/** What `text` says at its start about a script in XML: `{ file, element, handler, line, text }`, or null. */
export function parseScriptName(text) {
  const [whole, file, element, handler, blockFile, line] = SCRIPT.exec(text) ?? [];
  if (whole) return { file: (file ?? blockFile).replaceAll('\\', '/'), element: element ? Number(element) : null, handler: handler ?? null, line: Number(line), text: whole };
  const block = BLOCK.exec(text);
  return block && { file: block[1], element: null, handler: null, line: Number(block[2]), text: block[0] };
}

/** Where a tag ends that starts at `start`: behind its ">", which can also stand in an attribute. */
function tagEnd(source, start) {
  let quote = null;
  for (let i = start; i < source.length; i++) {
    const c = source[i];
    if (quote) quote = c === quote ? null : quote;
    else if (c === '"' || c === "'") quote = c;
    else if (c === '>') return source[i - 1] === '/' ? null : i + 1;
  }
  return null;
}

/** The lines in the XML `source` that a script name can mean. */
export function scriptLines(source, { element, handler, line }, message = '') {
  const starts = [0];
  for (let i = source.indexOf('\n'); i >= 0; i = source.indexOf('\n', i + 1)) starts.push(i + 1);
  const lineOf = (offset) => starts.findLastIndex((start) => start <= offset) + 1;
  const tag = handler ? new RegExp(`<${handler}\\b`, 'gi') : /<Script(?=[\s>])/gi;
  const found = [];
  for (const match of source.matchAll(tag)) {
    if (handler && lineOf(match.index) !== element) continue;
    const end = tagEnd(source, match.index);
    if (end === null) continue;
    const code = end + /^\s*(?:<!\[CDATA\[\s*)?/.exec(source.slice(end))[0].length;
    const close = source.indexOf('</', code);
    const at = lineOf(code) + line - 1;
    if (close < 0 || at <= lineOf(close)) found.push(at);
  }
  // Several <Script> blocks have such a line: the names in the message tell which one it is.
  const names = [...message.matchAll(/'([\w.]+)'/g)].map(([, name]) => name);
  const lines = source.split('\n');
  const named = found.filter((at) => names.some((name) => lines[at - 1]?.includes(name)));
  return named.length ? named : found;
}
