import { createHash } from 'node:crypto';
import { describeBlocked, describeError, describeUnmodelled } from './log.mjs';

const LIMIT = 300;

/** What each kind of problem says about whom. `side` decides which list it belongs to. */
const SEVERITY = {
  syntax: 'error', luaError: 'error', loadFailure: 'error', forbidden: 'error', blocked: 'error', missingDependency: 'error',
  toc: 'warning', unmodelledCall: 'warning', unknownApi: 'note', unmodelledApi: 'note',
};

/** Everything that went wrong since the UI was last loaded, grouped and counted. */
export class Problems {
  constructor(stage, changed = () => {}) {
    this.stage = stage;
    this.changed = changed;
    this.held = [];
    this.groups = new Map();
  }

  /** Forgets everything except the files that are still broken. */
  clear() {
    this.groups.clear();
    this.dropped = 0;
    this.changed();
  }

  /** Files that do not compile, so the last reload did not happen. */
  hold(problems) {
    this.held = problems;
    this.changed();
  }

  /** One item from the engine's output. Returns true when it was a problem. */
  addItem(item) {
    if (item.t === 'lua-error') {
      const error = describeError(item.text, this.stage);
      this.add({
        kind: error.unmodelled ? 'unmodelledCall' : 'luaError',
        side: error.unmodelled || error.origin !== 'addon' ? 'simulator' : 'addon',
        owner: error.addon, message: error.message, file: error.file, path: error.path, line: error.line,
        detail: error.handler, stack: error.stack, reports: error.count,
      });
      return true;
    }
    if (item.t === 'blocked') {
      const { kind, addon, origin, action, file, path, line, stack } = describeBlocked(item, this.stage);
      this.add({ kind, side: origin === 'addon' ? 'addon' : 'simulator', owner: addon, message: String(action), file, path, line, stack });
      return true;
    }
    if (item.t === 'unmodelled') {
      const { api, addon, message, file, path, line } = describeUnmodelled(item, this.stage);
      if (!file) return false; // Blizzard's code calls some too
      this.forget('unmodelledApi', api);
      this.add({ kind: 'unmodelledCall', side: 'simulator', owner: addon, message, file, path, line });
      return true;
    }
    const failure = item.t === 'log' && /^\s*\[failure\] (.*)$/.exec(item.text)?.[1];
    if (!failure || /Lua error:/.test(failure)) return false; // Lua errors arrive on their own
    const owner = this.stage.addons.find(({ name }) => failure.replaceAll('\\', '/').includes(`/Interface/AddOns/${name}/`));
    this.add({ kind: 'loadFailure', side: owner ? 'addon' : 'simulator', owner: owner?.name ?? null, message: failure });
    return true;
  }

  add({ kind, side, owner = null, message, file = null, path = null, line = null, detail = null, stack = [], reports = 1 }) {
    const key = [kind, message, path ?? file, line, kind === 'luaError' ? '' : owner].join('\n');
    const known = this.groups.get(key);
    if (known) {
      known.reports += reports;
      known.lastAt = Date.now();
      if (stack.length > known.stack.length) known.stack = stack;
      known.detail ??= detail;
      if (known.side !== 'addon' && side === 'addon') Object.assign(known, { side, owner });
    } else if (this.groups.size >= LIMIT) {
      this.dropped = (this.dropped ?? 0) + 1;
    } else {
      const id = createHash('sha1').update(key).digest('hex').slice(0, 10);
      this.groups.set(key, { id, kind, severity: SEVERITY[kind], side, owner, message, file, path, line, detail, stack, reports, lastAt: Date.now() });
    }
    this.changed();
  }

  /** The note that the addon mentions a function is out of date once it has called it. */
  forget(kind, api) {
    for (const [key, group] of this.groups) if (group.kind === kind && group.message.startsWith(`${api} `)) this.groups.delete(key);
  }

  list() {
    const held = this.held.map(({ addon, message, file, path, line }) => ({
      id: `held:${file}:${line}`, kind: 'syntax', severity: 'error', side: 'addon', owner: addon, message, file, path: `${addon}/${path}`, line: line ?? null,
      detail: null, stack: [], count: 1, lastAt: null,
    }));
    const isHeld = ({ kind, file, line }) => kind === 'syntax' && this.held.some((other) => other.file === file && (other.line ?? null) === line);
    const groups = [...this.groups.values()].filter((group) => !isHeld(group)).map(({ reports, ...group }) => ({
      ...group,
      // The engine reports most Lua errors twice, raw and through Blizzard's error handler.
      count: ['luaError', 'unmodelledCall'].includes(group.kind) ? Math.ceil(reports / 2) : reports,
    }));
    return [...held, ...groups];
  }
}
