# What is left

State of 26 December 2026. Mecha is ready for everyday addon work. This page lists what is missing, assumed or was never tried.
[FIDELITY.md](FIDELITY.md) says what was compared with the game.

## The last change is not in the installed engine yet

The sizes of texts follow the rules of the game now: `GetStringWidth`, `GetWrappedWidth`, `IsTruncated`, the "..." at the end, and
texts with icons ([spec](../engine/docs/specs/fontstring-text-size.md)). To use it, close Mecha and build the engine:

    cd engine && cargo build --release --bin wow-sim --features retail-12-2-0,tools && cd ..

A development build with this change passed all client rules except the known gap (702 of 703) and all 174 picture comparisons.
ExalityUI loaded in four scenarios without errors, and so did the five other addons that were tried. Not repeated with this change:
the click through Blizzard's 62 windows and the check of 21 public addons. After the build, run at least

    node tests/run-windows.mjs

## Only the game can answer

Until then Mecha assumes an answer. All of this works on the PTR.

- `/mechaprobe` next to enemies with nameplates, with a buff on you, then `/reload`. It has new questions about texts, HTML pages,
  buttons, edit boxes and scroll frames.
- Screenshots of `/cooldowncard` and `/animationcard` from `tools/RenderCard`.
- The restrictions in raids, arenas and battlegrounds. A raid encounter counts as the Mythic+ boss that was measured, arenas and
  battlegrounds follow Blizzard's documentation.
- What happens to the old texture of a button when `SetNormalTexture` gets another one.

## What an addon can notice

**Taint.** A local variable forgets the taint of its value. This is the one client rule that fails
(`taint.local-holding-tainted-value`).

**Texts and edit boxes**

- The second line of a chat message starts at the left edge. The game indents it by 15 pixels.
- Edit boxes do not show `|T...|t` pictures and do not apply `SetNonSpaceWrap(false)`.
- `FontString:ScaleTextToFit` does nothing. `CalculateScreenAreaFromCharacterSpan`, `FindCharacterIndexAtCoordinate` and
  `GetFieldSize` are not simulated.
- The speed with very long texts was not measured.

**Windows and mouse**

- Dragging a clamped window against the edge of the screen is not exact.
- The events `GLOBAL_REGION_MOUSE_DOWN` and `GLOBAL_REGION_MOUSE_UP` never come.

**Macros and fights**

- Macros and state drivers know the conditions `combat`, `mod`, `button`, `harm`, `help`, `exists`, `dead`, `group`, `vehicleui` and
  `unithasvehicleui`. All others are false, also `stance`, `form`, `bonusbar`, `mounted`, `pet`, `spec`, `known` and `channeling`.
- Auto attacks give no rage, a channel costs its price only once, empowered casts show "Channeled", and some descriptions of spells
  have wrong numbers.

**Blizzard's windows that need a server**

- The barber, the trading post and the stable without pets raise errors.
- Housing filters are remembered but change nothing. Trading and the guild bank show few details.

**Functions that only give a default answer.** `mecha check` lists them as `unmodelledCalls` when an addon calls one. Blizzard's
windows and public addons came across these: `IsWargame`, `InCinematic`, `UnitBattlePetType`, `UnitDistanceSquared`, `IsChatAFK`,
`IsChatDND`, `FlashClientIcon`, `Screenshot`, `PickupCompanion`, `GetPetActionsUsable`, `GetUICameraInfo`, `BNRequestInviteFriend`,
`Sound_GameSystem_RestartSoundSystem`, `C_Club.GetInfoFromLastCommunityChatLine`, `C_VoiceChat.SetPortraitTexture`,
`C_TaskQuest.GetQuestsOnMap` and parts of `C_QuestLog.GetInfo`.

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
