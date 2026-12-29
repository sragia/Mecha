# Working on a WoW addon with Mecha

Mecha loads an addon in a simulated 12.2.0 client (interface 120200), without the game. Use it to check every change. Commands are
`node <mecha folder>/cli/mecha.mjs <command>`, written `mecha` below. A headless run takes a few seconds and opens no window.

## Loop

1. `mecha check <addon> --json`: does it load? Lists Lua errors with file and line, blocked and forbidden actions, an outdated .toc.
2. `mecha test <addon> --json`: runs `<addon>/tests/**/*.lua`. Add `--filter <text>` while working on one test.
3. `mecha shot <addon> -o out.png --frame <GlobalFrameName> --crop frame`: then look at the image. Use it for anything visual.
4. `mecha lua '<code>' <addon>`: ask the running client. Values and prints come back; `@file.lua` runs a file. An error in the
   code, also in a timer or an event that it sets up, is printed and gives exit code 1.
5. `mecha tree <addon> --frame <name>`: position, size, anchors and visibility, when something is missing or misplaced.

An addon can also be a link: `mecha check https://github.com/<owner>/<repository>` downloads the newest release, or the source for a link
to a branch or pull request, and uses it. That is useful to compare with another addon, or to check a pull request.

Repeat what matters under conditions that break addons: `--scenario combat`, `raid-boss`, `mythic-plus`, `pvp-arena`
(`mecha scenarios` lists all). They turn on combat lockdown and secret values as the game would there.

For an addon that also runs in WoW Forever (1.60.1, interface 16001, `Camelot` in a .toc), repeat it with `--client forever`, which
every command takes. Retail is the default. Much less of Forever was compared with the real client.

Exit codes: 0 ok, 1 tests failed or the addon has errors, 2 wrong usage, 3 the engine, the addon or a test file did not load,
4 no tests found. Judge by the exit code, not by the text. `shot` also exits 1 when the addon has errors; the image is still written.

## Reading results

- `errors` / `luaErrors` belong to the addon. `noise` is Blizzard's code or the simulator; do not fix the addon for it.
- `unmodelledCalls` are calls of your code to functions that Mecha does not simulate: they give a default answer, such as 0 or false.
  `unmodelledApi` are such functions that your code mentions. Neither is an addon bug, but a test that depends on one proves nothing: say so.
- `unknownApi` lists what your code mentions and 12.2 does not have, such as `UnitBuff`, `GetMouseFocus` or `os`. It is nil, as in the
  game. That is fine behind a check like `if GetMouseFocus then`, and an error elsewhere.
- "script ran too long" means one call ran too many Lua instructions. It does not depend on how busy the computer is, so running it
  again will not help: look for an endless or very long loop. The game limits time instead, and the simulator's number is an estimate.
- `blocked` and `forbidden` are real taint problems most of the time. The file and line are the addon's call.

## Writing tests

    local addonName, ns = ...            -- the addon's name and private table, as in its own files

    test("shows the panel", function()
        ns.Open()
        assertTrue(MyPanel:IsShown())
    end)

    test("does not touch secure frames in combat", function()
        Mecha.EnterCombat()
        assertNotBlocked(function() ns.Refresh() end)
    end)

    async_test("closes after five seconds", function(done)
        ns.Open()
        C_Timer.After(6, function() done(function() assertFalse(MyPanel:IsShown()) end) end)
    end)

- Each file gets a fresh client, logged in, with the addon loaded. Files whose names start with `_` are skipped, for helpers.
- Tests run as the addon's own tainted code, so protected calls and secret values behave as they do for the addon.
- Time is simulated. Async tests may take 10 simulated seconds. In a normal test, `Mecha.AdvanceTime(seconds)` runs timers,
  and `Mecha.FinishAnimations()` lets a window that fades or slides in get there.
- A test also fails when the addon raises an error in an event or script handler while it runs (`--allow-lua-errors` turns that off).
  A blocked action alone does not fail a test: use `assertNotBlocked`.
- Assertions: `assertEquals(expected, actual)`, `assertNotEquals`, `assertTrue`, `assertFalse`, `assertNil`, `assertNotNil`,
  `assertError(fn)`, `assertContains`, `assertMatches`, `assertCount`; for security `assertBlocked(fn)`, `assertForbidden(fn)`,
  `assertNotBlocked(fn)`, `assertTainted(table, key)`, `assertNotTainted`, `assertSecret(value)`, `assertNotSecret`, `assertNoErrors(fn)`.
- `Mecha` has `ApplyScenario(name)`, `Reset()`, `EnterCombat()`, `LeaveCombat()`, `StartEncounter()`, `Secret(value)`, `Click(frame)`,
  `Hover(frame)`, `WaitForEvent(event)`, `CaptureErrors(fn)`, `RunTainted(addon, fn)` and more; see `lua/src/` in the Mecha folder.
- `Mecha.SetEnemies(5)` puts creatures around the player, `AddUnit{ name = "...", classification = "elite" }` one of your choice, and
  `StartCast(unit, spellID, seconds)` lets one cast. As in the game, they have nameplates in combat, as the target, or with
  `SetCVar("nameplateShowAll", 1)`. A click or hover on a nameplate works with `Mecha.Click` and `Mecha.Hover`.
- `Mecha.Drag(frame, target)` drags with the left button and lets go over another frame, or over `WorldFrame` for the world;
  `Mecha.Drag(frame, 100, -50)` moves the mouse by that much instead, to the right and up, for a window that is moved or resized.
  Over an edit box, the drag selects text.
- `Mecha.Click(frame, "RightButton")` clicks with another button, `"SHIFT-LeftButton"` with keys held down (`CTRL-` and `ALT-` as well).
  A click on an edit box gives it the focus, for `Mecha.Type`.
- `Mecha.ClickLink(frame, "item:6948", "LeftButton")` clicks a link in a text of the frame or its children, given by its data, the start
  of it or the text it shows; without it, the first link. `Mecha.HoverLink(frame, link)` puts the mouse on it, `Mecha.Unhover()` takes it away.
- `Mecha.Scroll(frame, -2)` turns the mouse wheel over a frame two steps down; without a number, one step up.
- `Mecha.Click(dropdown)` opens its menu, and `Mecha.ChooseFromMenu("Two")` clicks the entry of the open menu that has this text.
  `Mecha.ChooseFromMenu("Sort by", "Name")` goes through a submenu. It works for menus of `MenuUtil.CreateContextMenu` as well.
- `Mecha.PressKey("SHIFT-T")` presses a key like a player: the binding of your addon runs, or an action button casts its spell.
  `"BUTTON4"` and `"MOUSEWHEELUP"` run the binding of a mouse button and of the wheel.
  `Mecha.Type("/reload\n")` types into the edit box that has the focus. `Mecha.SetClipboard(text)` and `Mecha.PressKey("CTRL-V")` paste,
  `Mecha.GetClipboard()` gives what `"CTRL-C"` copied; the clipboard of the computer stays as it is.
  `Mecha.Cast(spell)` casts a spell of the player by ID or name, with the events, cast bar, cooldown, charges and cost of the game (it
  gives the player the power for it first, a key press does not), and
  `Mecha.SetCooldown(spellID, seconds)` starts a cooldown without a cast; 0 ends it.

## With a window open

Plain `mecha` and `mecha <addon>` open the app for a person. Without a terminal they only print the help and exit with 2, so
use the commands above.

When a person has Mecha open, `mecha lua` and `mecha tree` without an addon path act on that window, and it reloads by
itself when you save. `--headless` keeps you out of it. Do not close it. To start your own, run
`mecha dev <addon> --no-panel --no-sound` (the person at the computer sees and hears it otherwise) in the background and stop it
with Ctrl+C or `mecha lua 'Quit()' --window <pid>`.

`mecha lua` runs as secure code, like Blizzard's own, so it may do what an addon may not. To see what the addon can do, use
`--as <addon>`, which runs it with that addon's taint.

## Limits

Mecha never writes to the addon folder or the real WTF folder, and its SavedVariables start empty; `--wtf <folder>` imports real ones.
The simulator is not the game. Report what you checked here as "checked in the simulator". `docs/FIDELITY.md` in the Mecha folder
says what was compared with the real client, and what is assumed.
