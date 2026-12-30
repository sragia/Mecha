# What is left

State of 30 December 2026. Mecha is ready for everyday addon work. This page lists what is missing, assumed or was never tried.
[FIDELITY.md](FIDELITY.md) says what was compared with the game.

## Only the game can answer

Until then Mecha assumes an answer. All of this works on the PTR.

- About 1,000 answers of the open world differ from Mecha's or have no function in Mecha yet. Many depend on the character, others are
  real gaps: `node tests/conformance/run-client-probe.mjs tests/conformance/client/12.2.0.71601-probe9.json` lists them. The largest
  groups are nameplates, moving status bars, text tooltips and errors without file and line.
- When a text to speech begins and ends. The voice of the measured computer answered with an internal error.
- The restrictions in raids, arenas and battlegrounds. A raid encounter counts as the Mythic+ boss that was measured, arenas and
  battlegrounds follow Blizzard's documentation.

## What an addon can notice

**Taint.** A local variable forgets the taint of its value. This is the one client rule that fails
(`taint.local-holding-tainted-value`).

**Texts and edit boxes**

- Edit boxes do not show `|T...|t` pictures and do not apply `SetNonSpaceWrap(false)`.
- `CalculateScreenAreaFromCharacterSpan` and `FindCharacterIndexAtCoordinate` are not simulated. Measured (`span.*`): positions are
  bytes from 1, the end is the one behind the last, at most `#text + 1`, and an empty span is 4.4 wide at a size of 16. A span that ends
  inside an escape sequence stops the game with a fatal error, so Mecha should report one.
- The speed with very long texts was not measured.

**Cooldowns and animations.** Compared by eye with screenshots of the client. Not compared, `/nextcard` of
`tools/MechaProbe` shows all of it on one page:

- `SetUseCircularEdge` with another scale than the default, and `SetRadialProgressBarFeather` in reverse or on a full circle.
- Whether the cut of a frame with `SetClipsChildren` moves along while an animation moves it. In Mecha it does.
- A text of several lines whose font grows by a scale animation.

**Windows and mouse**

- Dragging a clamped window against the edge of the screen is not exact.
- When `GLOBAL_REGION_MOUSE_DOWN` and `GLOBAL_REGION_MOUSE_UP` come, and which of several frames they name, is assumed: before the
  scripts, and the topmost. Squares 21 to 24 of `/nextcard` ask.
- Who takes the mouse beside a frame with `SetToplevel` is assumed: its siblings are not compared by level across it.

**Macros and fights**

- In conditions of macros and state drivers, `pet:` knows the name of the pet but not its family, and `indoors` never holds. When
  `pvpcombat` holds, `party` and `raid` in a raid, and how names after `:` match was never compared with the game. A member of the
  party once did not count for `party`; why is unknown. Mecha has no members in another zone, for whom `help` does not hold.
- Auto attacks give no rage, a channel costs its price only once, empowered casts show "Channeled", and some descriptions of spells
  have wrong numbers.

**Blizzard's windows that need a server**

- The barber, the trading post and the stable without pets raise errors.
- Housing filters are remembered but change nothing. Trading and the guild bank show few details.

**Functions that only give a default answer.** `mecha check` lists them as `unmodelledCalls` when an addon calls one. Blizzard's
windows call `UnitPredictedPowerCost`, `GetActionBarToggles`, `GetTotemInfo` (`modRate`, `spellID`), `UnitTrialBankedLevels` and
`C_Container.GetContainerItemInfo` (`hasLoot`) at every login. Assumed: `UnitDistanceSquared` is 10 yards for members of the group in
range and 60 for others, and `GetPetActionsUsable` holds when the pet has an action bar.

## WoW Forever

`--client forever` loads addons, runs tests and scenarios, and follows Forever's own documentation for secret values. State of 29 December
2026: 486 of the 705 conformance cases pass (`node tests/run-conformance.mjs --client forever`). They describe Retail; 92 of the others are
about secret capabilities, which Forever does not have. Nothing was compared with the real client. Wrong or missing:

- Secret values, found by a review and not fixed. In restricted content `GetAuraDispelTypeColor` shows addons the dispel type of secret
  auras. A cooldown that secure code sets from a secret aura has no duration, so its swipe is missing. `SetEnabled`, `SetButtonState`,
  `SetVerticalScroll`, `SetHorizontalScroll` and `SetFont` misread secret values from secure code. Frames that deny access while auras are
  secret stay accessible. Auras that are never secret cannot be found by their spell. `C_DamageMeter` raises an error during a fight.
- `Mecha.Click` and `Mecha.Drag` do not work, nameplates have no unit tokens, and forbidden frames do not refuse all calls.
- The raid scenarios have classes that Forever's interface does not know, which gives one error in Blizzard_RaidUI.
- The packed Mecha (build.yml) has the Retail engine only.

On both clients `C_UnitAuras.GetAuraCasterGUID` gives addons a public value where the documentation asks for a secret or a refusal.

## Never tried by a person

- `Mecha.exe` in everyday use. It was opened on one Windows 11 PC; its dialogs, dropped folders and Windows 10 were not tried. The last
  build of Mecha for Linux was 630cbd10.
- Copy and paste with the real clipboard, the voice of text to speech, and links in the window.
- Dropping a `.zip` on the window, and an addon from GitHub that gets an update while it runs.
- A changed layout of Edit Mode after a restart.

## Upkeep

- **Rust tests of wow-ui-sim.** More than 1,000 of the 13,800 integration tests and 83 of the 2,120 core tests fail. Most were written for
  another version of the client. Remove or adapt them, so that a failure means something. Until then, compare the failures before
  and after a change. GitHub runs only Mecha's own tests.
- **Saved settings** lie in `~/Library/Caches/mecha`, which programs that clean up may empty. They need a safer place.
- **Changes of wow-ui-sim and new game builds.** A workflow looks for them every week and opens a pull request or an issue.
- **Releases.** Start the Build workflow, or push a tag such as `v0.1.0`.
