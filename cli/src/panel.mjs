import { spawn } from 'node:child_process';
import { constants, copyFileSync, existsSync, mkdirSync, readFileSync, renameSync, rmSync, statSync, utimesSync, writeFileSync } from 'node:fs';
import path from 'node:path';
import { requireEngine } from './engine.mjs';
import { GAME_APP, PANEL_APP, ROOT } from './paths.mjs';

/** The program of the control window on this platform, or null when there is none. */
export function findPanel(platform = process.platform, app = PANEL_APP) {
  if (platform === 'win32') return statSync(app, { throwIfNoEntry: false })?.isFile() ? app : null;
  const program = path.join(app, 'Contents/MacOS/Mecha');
  return platform === 'darwin' && existsSync(program) ? program : null;
}

/** Starts the control window with its protocol on stdin and stdout. */
export const startPanel = (program) => spawn(program, ['--attached'], { stdio: ['pipe', 'pipe', 'ignore'], detached: true });

/** Asks the app of the control window to come to the front. On macOS `open` does that, see optionsCommand(). */
export const frontByMessage = (platform = process.platform) => (platform === 'win32' ? { showOptions: (_, backend) => backend.send({ type: 'front' }) } : {});

const PLIST = `<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
  <key>CFBundleIdentifier</key><string>dev.mecha.game</string>
  <key>CFBundleName</key><string>Mecha Game</string>
  <key>CFBundleExecutable</key><string>wow-sim</string>
  <key>CFBundleIconFile</key><string>icon</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>NSHighResolutionCapable</key><true/>
  <key>LSUIElement</key><true/>
</dict></plist>
`;

/**
 * The engine as a macOS app that belongs to the control window: LSUIElement keeps it out of the
 * Dock, so the two windows show as one app. The engine is cloned, which takes no space or time on
 * APFS, because macOS finds the Info.plist only next to the real file, not through a link.
 */
export function wrapEngine(app = GAME_APP, engine = requireEngine()) {
  if (process.platform !== 'darwin') return engine;
  const contents = path.join(app, 'Contents');
  const program = path.join(contents, 'MacOS/wow-sim');
  const plist = path.join(contents, 'Info.plist');
  mkdirSync(path.dirname(program), { recursive: true });
  mkdirSync(path.join(contents, 'Resources'), { recursive: true });
  if (!existsSync(plist) || readFileSync(plist, 'utf8') !== PLIST) writeFileSync(plist, PLIST);
  const icon = path.join(ROOT, 'assets/icon/icon.icns');
  if (existsSync(icon)) copyFileSync(icon, path.join(contents, 'Resources/icon.icns'), constants.COPYFILE_FICLONE);
  const source = statSync(engine);
  const copy = statSync(program, { throwIfNoEntry: false });
  if (copy?.size !== source.size || Math.abs(copy.mtimeMs - source.mtimeMs) > 1) {
    // Renamed into place: a window that is open keeps the file it started from.
    const partial = `${program}.${process.pid}`;
    try {
      copyFileSync(engine, partial, constants.COPYFILE_FICLONE);
      utimesSync(partial, source.atime, source.mtime);
      renameSync(partial, program);
    } finally {
      rmSync(partial, { force: true });
    }
  }
  return program;
}
