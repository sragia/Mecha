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
| Status bars that move, follow a timer or are hidden: when the value and when the texture changes | client answers, frame by frame |
| Times and countdown texts of cooldowns, and when animations run their scripts | client answers |
| Auras of a new target, heal prediction, `EnumerateFrames`, radial progress, where a moved or sized window hangs | client answers in the open world (PTR) |
| What `debugstack` and `debuglocals` show | client answers |
| Nameplates: type, protection, strata and levels, secrets of the health bar, hit-test points, which frame is used again, CVars | client answers in the open world (PTR) |
| Order of mouse scripts: clicks, drags, sliders, focus, and what frames below hear | `/mousecard` of `tools/MechaProbe`, 19 tasks done by hand |

Situations that were measured: open world, combat, party, follower dungeon, Mythic dungeon, Mythic+ with a boss, delve.

Lua's own library is compared with the original Lua 5.1.5 in about 11,000 calls, with its error texts. The changes that Blizzard made to
it (`string.format`, taint, secret values) follow the measured cases and public documentation.

Names, icons, item levels and flags of all spells and items, costs and descriptions of the spells, the talent trees and spell books
of every class, the entries of the cooldown manager and the files behind the sounds come from the tables of the build.

## Errors for wrong calls

Code that calls a function wrongly gets the error of the game, word for word where players or tests have seen it. The sources are
error reports of 2024 to 2026, public wikis and the tests that wowless ran on the client.

| Mistake | What happens |
| --- | --- |
| No value, or one of the wrong kind | `bad argument #1 to 'SetText' (Usage: self:SetText(text [, color, alpha, wrap]))` |
| A number out of range | `... (outside of expected range 0 to 65535 - Usage: ...)`; for a member of an `Enum` only the usage. Text counts as 0 there |
| An unknown option such as `"MIDLE"` | the usage of the function; `SetPoint` says which point it does not know |
| A template, frame type, event or font file that does not exist | `CreateFrame(): Couldn't find inherited node 'X'` and the like, without file and line, as in the game |
| A frame anchored to itself or to one that depends on it, a secure frame anchored to a text or texture | `Action[SetPoint] failed because[...]` |
| A point that ties a frame to a second place on the screen, such as `UIParent` and a window that was dragged | `Action[SetPoint] failed because[SetPoint would result in anchor family connection]` |
| Asking for the place of a frame that hangs on a nameplate, or for the hit-test points of one | `Action[FrameMeasurement] failed because[Can't measure restricted regions]` |
| A text without a font | `FontString:SetText(): Font not set` |
| `SetPoint` with the name of a region that does not exist | `Frame:SetPoint(): Couldn't find region named 'X'` |

A division by zero gives `inf`, as in the released client. The client of the PTR raises `Division by zero` instead.
It also names what was called (`attempt to call field 'x' (a nil value)`), where released Retail and Forever, and so Mecha, say `attempt to call a nil value`.

Not an error, but often a mistake: `SetPoint("CENTER", nil, "CENTER")` anchors to the screen and not to the parent, as in the game.

Assumed: the ranges of most enumerations, that a line with one end at a nameplate is refused like a point, that a list of templates is named as a whole, and the form of the text for a missing font.

## Assumed

- **All other functions** follow Blizzard's documentation of the API and the way Blizzard's own code uses them.
- **Raids.** An encounter restricts as much as the measured Mythic+ boss, the rest of the raid as much as a dungeon.
- **Arena and battleground.** The restrictions follow Blizzard's documentation. Nobody measured them.
- **Where nameplates stand, their size and alpha, and which plate is on top** follow the documentation and the descriptions of the
  CVars; there is no camera. Why `UnitFrame` has level 2 is not known.
- **What a cooldown or an animation looks like while it runs** follows the documentation and Blizzard's own code, corrected where a screenshot of
  the client showed something else.
- **Spell tooltips.** The client builds the lines for cost, range, cast time, cooldown and remaining time itself. The shape of the
  data of `C_TooltipInfo` for a spell and for a buff was compared with the client on 12.2: line types, empty texts and the two
  cost lines. Not simulated: the lines for a required form or weapon, the cast line of an empowered spell, and the client's
  line ends in descriptions (`\n` here, `\r\n` there). Which spells hide their range comes from the tables of 12.1.5, the rules
  of the cast line too. The order and colours of the other lines are assumed.
  The numbers in a description follow the formulas in the client's tables with the stats of the simulated
  character, and a condition that Mecha does not know counts as not met.
- **Pages of `SimpleHTML` frames.** A player's list of the regions of a page shows that it consists of texts and textures. How they hang
  together, and which tags count, follows rebuilt code of the 3.3.5 client.
- **Power.** How fast each power recharges or fades comes from the client's tables, how fast mana does and how often the events
  come is assumed.
- **Text to speech.** The client has two voices of Windows, "Microsoft David" and "Microsoft Zira". Texts follow each other with the
  events of the documentation. A silent client takes 15 letters a second; a window with sound lets the computer speak and waits for it.
- **The numbers of a fight.** Enemies cast and lose health, and the damage meter fills, but the amounts are made up.

The source files mark each such rule with the word INFERRED.

## Not simulated

- 3D models and the world. A `PlayerModel` exists and answers, but draws nothing.
- Servers: other players, the auction house, mail or guild data exist only as far as a scenario or your test sets them.
- Fights as the game plays them: scenarios put units, casts and auras in place, and your test decides what happens.
- What a spell of the player does. A key press casts it, with its events, cast bar or channel, cooldown, charges and cost, and it
  gives the power that its description names. Only a few spells of the paladin damage, heal or leave a buff. Evoker spells do not
  charge up.
- The time limit of a script. Mecha counts instructions instead, so the same run always ends the same way.

## When Mecha does not know

Mecha does not guess in silence. A function that exists in the client but has no model here returns the default of its documented
type, and the report lists it: `unmodelledCalls` for calls that your code made, `unmodelledApi` for functions that it mentions.
A test that depends on such an answer proves nothing.

If something differs from the game, the game is right. `tools/MechaProbe` can ask the client the next question.
