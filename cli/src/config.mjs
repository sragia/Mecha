import { existsSync, readFileSync } from 'node:fs';
import path from 'node:path';
import { discoverAddons, resolveDependency } from './addons.mjs';
import { CliError } from './errors.mjs';

const NAME = 'mecha.config.json';
const KEYS = {
  addons: 'array', dependencies: 'array', tests: 'string', scenario: 'string', class: 'string',
  spec: 'string', race: 'string', size: 'string', timeout: 'number',
};

/** Reads mecha.config.json from `start` or the nearest parent. Its paths are relative to the file. */
export function loadConfig(start = process.cwd()) {
  for (let dir = path.resolve(start); ; dir = path.dirname(dir)) {
    const file = path.join(dir, NAME);
    if (existsSync(file)) return parseConfig(file, dir);
    if (dir === path.dirname(dir)) return {};
  }
}

function parseConfig(file, dir) {
  let config;
  try {
    config = JSON.parse(readFileSync(file, 'utf8'));
  } catch (error) {
    throw new CliError(`${file}: ${error.message}`);
  }
  for (const [key, value] of Object.entries(config)) {
    if (!KEYS[key]) throw new CliError(`${file}: unknown key "${key}". Known keys: ${Object.keys(KEYS).join(', ')}.`);
    const actual = Array.isArray(value) ? 'array' : typeof value;
    if (actual !== KEYS[key]) throw new CliError(`${file}: "${key}" must be ${KEYS[key] === 'array' ? 'an array' : `a ${KEYS[key]}`}.`);
  }
  const locate = (value) => {
    const candidate = path.resolve(dir, value);
    return existsSync(candidate) ? candidate : value;
  };
  if (config.addons) config.addons = config.addons.map((item) => path.resolve(dir, item));
  if (config.dependencies) config.dependencies = config.dependencies.map(locate);
  if (config.tests) config.tests = path.resolve(dir, config.tests);
  return config;
}

/** Command-line values win over the config file. */
export function withConfig(options, paths, config = loadConfig()) {
  const merged = { ...config, ...Object.fromEntries(Object.entries(options).filter(([, value]) => value !== undefined)) };
  merged.dependencies = [...(config.dependencies ?? []), ...(options.dep ?? [])];
  merged.paths = paths.length ? paths : config.addons ?? [];
  merged.pathsGiven = paths.length > 0;
  if (merged.size) merged.size = parseSize(merged.size);
  return merged;
}

export function parseSize(value) {
  const match = /^(\d+)x(\d+)$/i.exec(value);
  if (!match || !Number(match[1]) || !Number(match[2])) throw new CliError(`--size must look like 1920x1080, not "${value}".`);
  return { width: Number(match[1]), height: Number(match[2]) };
}

/** `{ addons, dependencies }`: the addons being worked on, and what is loaded for them. */
export function resolveAddons(options, { required = true } = {}) {
  if (required && !options.paths.length) throw new CliError('Give the path of an addon folder, or list "addons" in mecha.config.json.');
  const addons = options.paths.flatMap(discoverAddons);
  const dependencies = options.dependencies.flatMap((dependency) => resolveDependency(dependency, addons));
  const seen = new Map();
  for (const addon of [...addons, ...dependencies]) {
    const known = seen.get(addon.name.toLowerCase());
    if (known && known.dir !== addon.dir) throw new CliError(`Two addons are named ${addon.name}: ${known.dir} and ${addon.dir}.`);
    seen.set(addon.name.toLowerCase(), addon);
  }
  const own = new Set(addons.map((addon) => addon.name));
  return { addons, dependencies: dependencies.filter((addon) => !own.has(addon.name)) };
}
