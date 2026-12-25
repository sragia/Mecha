# How close Mecha is to the game

Blizzard's own interface code for 12.2.0 (build 71601) runs in Mecha unchanged: the action bars, the unit frames, the talent window
and every template an addon inherits are the real files. What Mecha replaces is the part below them: the functions, widgets and
events of the client. This page says how far you can trust that part.

## Compared with the real client

MechaProbe (`tools/MechaProbe`) asked a 12.2.0.71601 client, and the answers of its 60 runs are in `tests/conformance/client/`.
The conformance tests compare Mecha with them.

| What | How it was checked |
| --- | --- |
| Which functions, widget methods, events, frames, enums and constants exist | list of the client |
| That nothing else exists: functions of older clients and libraries such as `io` are nil | list of the client |
| What an addon learns about units, auras, powers, casts and cooldowns, and which of it is secret | client answers in each situation |
| Secret values in Lua: operators, string and table functions, widgets that take them | client answers |
| Taint of an addon's code, its callbacks and coroutines | client answers |
| Which restrictions are active | client answers, also at the moment they change |
| Sizes of texts in the fonts of the client | client answers |
| Textures, borders, backdrops, fonts, status bars, masks, buttons | screenshots of `tools/RenderCard`, point by point |

Situations that were measured: open world, combat, party, follower dungeon, Mythic dungeon, Mythic+ with a boss, delve.

Lua's own library is compared with the original Lua 5.1.5 in about 11,000 calls, with its error texts. The changes that Blizzard made to
it (`string.format`, taint, secret values) follow the measured cases and public documentation.

Names, icons, item levels and flags of all spells and items, costs and descriptions of the spells, the talent trees and spell books
of every class, the entries of the cooldown manager and the files behind the sounds come from the tables of the build.

## Assumed

- **All other functions** follow Blizzard's documentation of the API and the way Blizzard's own code uses them.
- **Raids.** An encounter restricts as much as the measured Mythic+ boss, the rest of the raid as much as a dungeon.
- **Arena and battleground.** The restrictions follow Blizzard's documentation. Nobody measured them.
- **Nameplates, cooldown and animation details** follow the documentation and Blizzard's own code.
- **Spell tooltips.** The client builds the lines for cost, range, cast time, cooldown and remaining time itself, so their order and
  colours are assumed. The numbers in a description follow the formulas in the client's tables with the stats of the simulated
  character, and a condition that Mecha does not know counts as not met.
- **The numbers of a fight.** Enemies cast and lose health, and the damage meter fills, but the amounts are made up.

The source files mark each such rule with the word INFERRED.

## Not simulated

- 3D models and the world. A `PlayerModel` exists and answers, but draws nothing.
- Servers: other players, the auction house, mail or guild data exist only as far as a scenario or your test sets them.
- Fights as the game plays them: scenarios put units, casts and auras in place, and your test decides what happens.
- What a spell of the player does. A key press casts it, with its events, cast bar or channel, cooldown and charges, but it costs
  nothing, and only a few spells of the paladin damage, heal or leave a buff. Evoker spells do not charge up.
- The time limit of a script. Mecha counts instructions instead, so the same run always ends the same way.

## When Mecha does not know

Mecha does not guess in silence. A function that exists in the client but has no model here returns the default of its documented
type, and the report lists it: `unmodelledCalls` for calls that your code made, `unmodelledApi` for functions that it mentions.
A test that depends on such an answer proves nothing.

If something differs from the game, the game is right. `tools/MechaProbe` can ask the client the next question.
