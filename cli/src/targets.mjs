import { existsSync } from 'node:fs';
import { WORKSPACES_DIR } from './paths.mjs';
import { Workspaces } from './workspaces.mjs';

// What somebody may type where an addon is asked for: a folder, or the name of a workspace.

const workspaceNamed = (text, workspaces) => (existsSync(text) ? null : workspaces.named(text));

export const isTarget = (text, workspaces = new Workspaces(WORKSPACES_DIR)) => Boolean(workspaceNamed(text, workspaces));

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
  const { size, ...choices } = workspace.choices;
  const only = found.length === 1 && { workspace: workspace.id, settings: workspaces.settings(workspace) ?? undefined, autoReload: workspace.autoReload };
  return { paths, options: { ...choices, ...(size && { size: `${size.width}x${size.height}` }), ...only } };
}
