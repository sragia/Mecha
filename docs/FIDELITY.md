# How close Mecha is to the game

Blizzard's own interface code for 12.2.0 (build 71601) runs in Mecha unchanged: the action bars, the unit frames, the talent window
and every template an addon inherits are the real files. What Mecha replaces is the part below them: the functions, widgets and
events of the client. This page says how far you can trust that part.

## Compared with the real client

MechaProbe (`tools/MechaProbe`) asked a 12.2.0.71601 client the same questions, and the answers are in `tests/conformance/client/`.

| What | How it was checked |
| --- | --- |
| Which functions, widget methods, events, enums and constants exist | list of the client |
| What functions answer without arguments, for units that do not exist, for wrong arguments | client answers, over 18,000 |
| Secret values: what each function and widget method does with them, which data is secret when | client answers, over 7,900 |
| Taint: what tainted code may call, and what the message says | client answers |
| Textures, borders, backdrops, fonts, status bars, masks, buttons | screenshots of `tools/RenderCard`, point by point |

Situations that were measured: open world, combat, party, follower dungeon, Mythic dungeon, Mythic+ with a boss, delve.

Names, icons, item levels and flags of all spells and items, and the talent trees of every class, come from the tables of the build.

## Assumed

- **Raids.** An encounter restricts as much as the measured Mythic+ boss, the rest of the raid as much as a dungeon.
- **Arena and battleground.** The restrictions follow Blizzard's documentation. Nobody measured them.
- **Nameplates, cooldown and animation details** follow the documentation and Blizzard's own code. The source files mark each such
  rule with the word INFERRED.

## Not simulated

- 3D models and the world. A `PlayerModel` exists and answers, but draws nothing.
- Servers: other players, the auction house, mail or guild data exist only as far as a scenario or your test sets them.
- The combat log, and fights that play by themselves. Scenarios put units, casts and auras in place; your test moves them.
- The time limit of a script. Mecha counts instructions instead, so the same run always ends the same way.

## When Mecha does not know

Mecha does not guess in silence. A function that exists in the client but has no model here returns the default of its documented
type, and the report lists it: `unmodelledCalls` for calls that your code made, `unmodelledApi` for functions that it mentions.
A test that depends on such an answer proves nothing.

If something differs from the game, the game is right. `tools/MechaProbe` can ask the client the next question.
