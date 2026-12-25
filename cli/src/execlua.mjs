import { existsSync, readFileSync } from 'node:fs';
import path from 'node:path';
import { CLI_LUA, MECHA_LUA } from './paths.mjs';

const lua = (name) => readFileSync(path.join(CLI_LUA, name), 'utf8');

/** `text` as a Lua string literal. Long brackets keep every byte, except that a first newline is dropped. */
export function luaString(text) {
  let level = '';
  while (text.includes(`]${level}]`) || text.endsWith(`]${level}`)) level += '=';
  return `[${level}[\n${text}]${level}]`;
}

export const luaTable = (items) => `{ ${items.join(', ')} }`;

export const bridgeSource = () => lua('emit.lua') + lua('bridge.lua');

export function driverSource({ files, filter, timeout }) {
  const entries = files.map(
    ({ id, addon, chunk, source }) =>
      `{ id = ${luaString(id)}, addon = ${luaString(addon)}, chunk = ${luaString(chunk)}, source = ${luaString(source)} }`,
  );
  return [
    lua('emit.lua'),
    `local FILES = ${luaTable(entries)}`,
    `local FILTER = ${luaString(filter.toLowerCase())}`,
    `local TIMEOUT = ${timeout}`,
    lua('driver.lua'),
  ].join('\n');
}

/**
 * The chunk run after startup: loads the Mecha library, applies the scenario, runs user code and
 * probes API names. Steps after a failed one are skipped. `repl` returns user results through the
 * socket's captured print output instead of stdout, which belongs to `mecha dev`. `settle` waits after
 * the code until the fades that it started are over.
 */
export function execSource({ library = true, scenario, code, taintAs, probe, repl = false, settle = false, extra } = {}) {
  const steps = [];
  if (library && existsSync(MECHA_LUA)) {
    steps.push(['library', `assert(loadstring(${luaString(readFileSync(MECHA_LUA, 'utf8'))}, "=mecha.lua"))()`]);
  }
  if (scenario) {
    steps.push(['scenario', `if not Mecha then error("lua/mecha.lua is missing", 0) end Mecha.ApplyScenario(${luaString(scenario)})`]);
  }
  if (code) {
    const run = `evaluate(${luaString(code)}, function(values) emit({ t = "result", values = values }) end)`;
    steps.push(['exec', taintAs ? `Mecha.RunTainted(${luaString(taintAs)}, function() ${run} end)` : run]);
  }
  if (settle) steps.push(['settle', 'if Mecha then Mecha.FinishAnimations() end']);
  if (extra) steps.push(['extra', extra]);
  if (probe?.length) {
    steps.push(['probe', `
      local missing, defaults = {}, {}
      local unmodelled = A_Admin and A_Admin.GetUnmodelledFunctions and A_Admin.GetUnmodelledFunctions() or {}
      for name in ([==[${probe.join(' ')}]==]):gmatch("%S+") do
        local other = name:match("^%?(.+)")
        if other then
          if A_Admin and A_Admin.IsHostGlobal and A_Admin.IsHostGlobal(other) then missing[#missing + 1] = other end
        else
          local value = _G
          for part in name:gmatch("[^.]+") do
            value = type(value) == "table" and value[part] or nil
          end
          if value == nil then missing[#missing + 1] = name
          elseif unmodelled[name] then defaults[#defaults + 1] = name end
        end
      end
      emit({ t = "probe", missing = missing, defaults = defaults })`]);
  }
  const capture = repl
    ? 'write = function(line) __repl_captured[#__repl_captured + 1] = line end'
    : '';
  const calls = steps.map(([name, body]) => `step("${name}", function() ${body}\nend)`);
  return `${lua('emit.lua')}\n${capture}\n${lua('run.lua')}\nlocal _ = ${calls.join('\nand ') || 'true'}\nemit({ t = "ready" })\n`;
}
