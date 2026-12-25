import { existsSync, readFileSync } from 'node:fs';
import { API_MANIFEST } from './paths.mjs';

/**
 * Which names the addon's code mentions are worth probing in the client: C_* members, globals the
 * 12.2 documentation lists as functions, and every other global with a `?` in front. Of those the
 * client reports what 12.2 lacks: functions of older clients and libraries of plain Lua.
 */
export function apiReferences(inspections) {
  if (!existsSync(API_MANIFEST)) return { names: [], classify: () => ({ unmodelled: [], unknown: [] }) };
  const manifest = JSON.parse(readFileSync(API_MANIFEST, 'utf8'));
  const { functions } = manifest;
  const undocumented = new Set(Array.isArray(manifest.undocumentedFunctions) ? manifest.undocumentedFunctions : Object.keys(manifest.undocumentedFunctions ?? {}));
  const isFunction = (name) => Object.hasOwn(functions, name) || undocumented.has(name);
  const isApi = (name) => /^C_\w+\./.test(name) || isFunction(name);
  const where = new Map();
  for (const { addon, refs } of inspections) {
    for (const [name, at] of refs) {
      if (!where.has(name)) where.set(name, { addon: addon.name, ...at });
    }
  }
  return {
    names: [...where.keys()].map((name) => (isApi(name) ? name : `?${name}`)),
    /**
     * Splits the names that are nil in the client into engine gaps and names 12.2 does not have.
     * Functions that only give a default answer are gaps too.
     */
    classify({ missingApi, defaultApi }) {
      const at = (name) => ({ name, ...where.get(name) });
      return { unmodelled: [...missingApi.filter(isFunction), ...defaultApi].map(at), unknown: missingApi.filter((name) => !isFunction(name)).map(at) };
    },
  };
}

/** Every event of the client with the names of its payload. */
export function listEvents() {
  if (!existsSync(API_MANIFEST)) return [];
  const { events } = JSON.parse(readFileSync(API_MANIFEST, 'utf8'));
  return Object.entries(events).map(([name, { payload = [] }]) => ({ name, payload: payload.map((item) => item.name) }));
}
