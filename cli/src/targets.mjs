import { existsSync } from 'node:fs';
import { DEFAULT_CLIENT } from './clients.mjs';
import { Downloads, isDownload } from './downloads.mjs';
import { CLIENT_NAME, DOWNLOADS_DIR, WORKSPACES_DIR } from './paths.mjs';
import { dim } from './report.mjs';
import { Workspaces } from './workspaces.mjs';

// What somebody may type where an addon is asked for: a folder, the name of a workspace, or a link to download it from.

const workspaceNamed = (text, workspaces) => (existsSync(text) ? null : workspaces.named(text));

export const isTarget = (text, workspaces = new Workspaces(WORKSPACES_DIR)) => isDownload(text) || Boolean(workspaceNamed(text, workspaces));

/** Says on a terminal how far a download is, and in a log only what begins. */
function progress(output) {
  let last = '';
  return ({ text, share }) => {
    const line = share && !output.isTTY ? '' : text;
    if (!line || line === last) return;
    last = line;
    output.write(output.isTTY ? `\r\x1b[K${dim(line)}` : `${line}\n`);
  };
}

/** Fetches the links among the arguments. Each becomes the folders of its addons, the copy from last time when there is no way to get it. */
export async function withDownloads(args, { downloads = new Downloads(DOWNLOADS_DIR), output = process.stderr } = {}) {
  const found = [];
  for (const text of args) {
    if (!isDownload(text)) {
      found.push(text);
      continue;
    }
    const known = downloads.known(text);
    const clear = output.isTTY ? '\r\x1b[K' : '';
    try {
      const { paths, version, missing, edited, from } = await downloads.get(text, progress(output));
      const notes = [
        ...(edited.length ? [`not updated, because you changed ${edited.slice(0, 3).join(', ')} in it`] : []),
        ...missing.map(({ path, why }) => `without ${path}: ${why}`),
      ];
      output.write(`${clear}${[`${version} from ${from}`, ...notes].join('\n')}\n`);
      found.push(...paths);
    } catch (error) {
      if (!known) throw error;
      output.write(`${clear}${error.message}\nUsing ${known.version} from last time.\n`);
      found.push(...known.paths);
    }
  }
  return found;
}

/** The folders to open in a window. The folder of a workspace stands for it. */
export function foldersFor(args, workspaces = new Workspaces(WORKSPACES_DIR)) {
  return args.map((text) => {
    const workspace = workspaceNamed(text, workspaces);
    return workspace ? workspaces.folder(workspace.id) : text;
  });
}

/**
 * The same for commands without a window: `{ paths, options }`, where `options` are the choices made in a workspace, as the
 * command line gives them. A workspace on its own also keeps its settings.
 */
export function addonsFor(args, workspaces = new Workspaces(WORKSPACES_DIR)) {
  const found = args.map((text) => workspaceNamed(text, workspaces) ?? text);
  const paths = found.flatMap((item) => item.paths ?? [item]);
  const [workspace] = found.filter((item) => item.paths);
  if (!workspace) return { paths, options: {} };
  // A command simulates the client that it was asked for, and a specialization belongs to one client.
  const { size, client = DEFAULT_CLIENT, specs, spec, ...choices } = workspace.choices;
  const only = found.length === 1 && { workspace: workspace.id, settings: workspaces.settings(workspace) ?? undefined, autoReload: workspace.autoReload };
  return { paths, options: { ...choices, ...(client === CLIENT_NAME && spec && { spec }), ...(size && { size: `${size.width}x${size.height}` }), ...only } };
}
