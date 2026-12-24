import { spawn } from 'node:child_process';
import { existsSync } from 'node:fs';
import { homedir } from 'node:os';
import path from 'node:path';
import { pathToFileURL } from 'node:url';
import { CliError } from './errors.mjs';

// Editors that can be asked for a line through their own URL scheme, which needs no command on the PATH.
const KNOWN = [
  { id: 'vscode', name: 'Visual Studio Code', app: 'Visual Studio Code.app', scheme: 'vscode://file' },
  { id: 'cursor', name: 'Cursor', app: 'Cursor.app', scheme: 'cursor://file' },
  { id: 'windsurf', name: 'Windsurf', app: 'Windsurf.app', scheme: 'windsurf://file' },
  { id: 'vscodium', name: 'VSCodium', app: 'VSCodium.app', scheme: 'vscodium://file' },
  { id: 'zed', name: 'Zed', app: 'Zed.app', scheme: 'zed://file' },
  { id: 'sublime', name: 'Sublime Text', app: 'Sublime Text.app', tool: 'Contents/SharedSupport/bin/subl' },
];

const appFolders = () => ['/Applications', path.join(homedir(), 'Applications')];
const locate = ({ app }) => appFolders().map((dir) => path.join(dir, app)).find((file) => existsSync(file));

/** `[{ id, name }]`, the best guess first. "default" leaves the choice, and loses the line, to the system. */
export function findEditors({ platform = process.platform, env = process.env, find = locate } = {}) {
  const custom = env.MECHA_EDITOR ? [{ id: 'custom', name: 'MECHA_EDITOR' }] : [];
  // Elsewhere there is no cheap way to see what is installed, so only the most common one is offered.
  const known = KNOWN.filter((editor) => (platform === 'darwin' ? find(editor) : editor.id === 'vscode'));
  return [...custom, ...known.map(({ id, name }) => ({ id, name })), { id: 'default', name: 'System default' }];
}

/** The command that shows `file` at `line`, as `[program, ...arguments]`. */
export function editorCommand(id, file, line, { platform = process.platform, env = process.env, find = locate } = {}) {
  if (id === 'custom' && env.MECHA_EDITOR) {
    const parts = env.MECHA_EDITOR.match(/"[^"]*"|\S+/g).map((part) => part.replaceAll('"', ''));
    const filled = parts.map((part) => part.replaceAll('{file}', file).replaceAll('{line}', String(line ?? 1)));
    return parts.some((part) => part.includes('{file}')) ? filled : [...filled, file];
  }
  const system = { darwin: ['/usr/bin/open'], win32: ['rundll32', 'url.dll,FileProtocolHandler'] }[platform] ?? ['xdg-open'];
  const editor = KNOWN.find((item) => item.id === id);
  if (editor?.tool) return [path.join(find(editor), editor.tool), `${file}:${line ?? 1}`];
  if (editor) return [...system, `${editor.scheme}${pathToFileURL(file).pathname}:${line ?? 1}`];
  return [...system, file];
}

export function openInEditor(id, file, line) {
  if (!existsSync(file)) throw new CliError(`${file} no longer exists.`);
  const [program, ...args] = editorCommand(id, file, line);
  return new Promise((resolve, reject) => {
    const child = spawn(program, args, { stdio: 'ignore', detached: true });
    child.on('error', (error) => reject(new CliError(`Cannot start the editor: ${error.message}`)));
    child.on('spawn', () => {
      child.unref();
      resolve();
    });
  });
}
