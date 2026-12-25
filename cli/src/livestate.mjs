import { CliError } from './errors.mjs';
import { luaString } from './execlua.mjs';

// The part of the simulated world that can change while the game runs: what the engine's own
// window offered in its options. The engine takes these through its A_Admin functions.

const MAX_PARTY = 5;
const MAX_RAID = 40;
const MAX_ENEMIES = 20;

export const liveDefaults = {
  players: 5, // in the group, the player among them; more than MAX_PARTY make a raid
  enemies: 0, // creatures around the player, besides a boss or arena opponents
  rotDamage: 0, // index into the engine's damage levels, 0 is off
  xp: null, // filled part of the bar, or null at the maximum level
  moving: false, mounted: false, flying: false, falling: false, swimming: false,
};
const FLAGS = ['moving', 'mounted', 'flying', 'falling', 'swimming'];
const capital = (word) => word[0].toUpperCase() + word.slice(1);

export function checkLive(changes) {
  const known = {
    players: (value) => Number.isInteger(value) && value >= 1 && value <= MAX_RAID,
    enemies: (value) => Number.isInteger(value) && value >= 0 && value <= MAX_ENEMIES,
    rotDamage: (value) => Number.isInteger(value) && value >= 0 && value <= 4,
    xp: (value) => value === null || (typeof value === 'number' && value >= 0 && value <= 1),
    ...Object.fromEntries(FLAGS.map((flag) => [flag, (value) => typeof value === 'boolean'])),
  };
  for (const [key, value] of Object.entries(changes)) {
    if (!Object.hasOwn(known, key)) throw new CliError(`Unknown live setting "${key}".`);
    if (!known[key](value)) throw new CliError(`"${key}" cannot be ${JSON.stringify(value)}.`);
  }
  return changes;
}

// The engine has no experience points to set, so the two functions that read them are replaced for
// the player, as the engine's own window did. The level is really changed.
const xpCode = (part) => `
  local original = MechaOriginalXP or { UnitXP, UnitXPMax }
  MechaOriginalXP = original
  ${part === null
    ? 'UnitXP, UnitXPMax = original[1], original[2]'
    : `UnitXP = function(unit) if unit == "player" then return ${Math.round(100_000 * part)} end return original[1](unit) end
  UnitXPMax = function(unit) if unit == "player" then return 100000 end return original[2](unit) end`}
  A_Admin.SetPlayerLevel(GetMaxPlayerLevel()${part === null ? '' : ' - 1'})
  A_Admin.FireEvent("${part === null ? 'DISABLE_XP_GAIN' : 'ENABLE_XP_GAIN'}")
  A_Admin.FireEvent("PLAYER_XP_UPDATE", "player")`;

export const liveCode = (changes) =>
  Object.entries(changes).map(([key, value]) => {
    if (key === 'players') return value > MAX_PARTY ? `A_Admin.SetRaidSize(${value})` : `A_Admin.SetPartySize(${value - 1})`;
    if (key === 'enemies') return `Mecha.SetEnemies(${value})`;
    if (key === 'rotDamage') return `A_Admin.SetRotDamage(${value})`;
    if (key === 'xp') return `do ${xpCode(value)}\nend`;
    return `A_Admin.Set${capital(key)}(${value})`;
  }).join('\n');

/** Types `text` into the chat, whose own code finds the command and calls the handler. */
export function slashCode(text) {
  if (!/^\s*\/\S/.test(text)) throw new CliError('A slash command starts with "/".');
  return `
  local box = ChatFrame1EditBox
  box:SetText(${luaString(text.trim())})
  local ok, message = pcall(box.ParseText, box, 1)
  box:SetText("")
  if not ok then error(message, 0) end`;
}
