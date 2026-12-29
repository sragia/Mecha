# Mecha

Runs World of Warcraft addons outside the game, against Blizzard's own interface code for 12.2.0. For addon authors it is a
window that reloads when you save. For coding agents and CI it is a set of one-shot commands with JSON output and honest exit
codes, and no window.

It simulates the client's API, taint, secret values and protected functions. It is close to the game, not identical: check
anything important in the game too. [docs/FIDELITY.md](docs/FIDELITY.md) says what was compared with the real client and what is
assumed, [docs/WHATS-LEFT.md](docs/WHATS-LEFT.md) lists what is missing.

## Built on wow-ui-sim

Mecha would not exist without [wow-ui-sim](https://github.com/Osso/wow-ui-sim) by [Osso](https://github.com/Osso) and
[its contributors](https://github.com/Osso/wow-ui-sim/graphs/contributors). It is the simulator inside Mecha: it loads Blizzard's
own interface code, has the client's Lua API with thousands of functions and the game systems behind them, lays out the frames,
draws them with the game's art and fonts, and handles mouse and keyboard. More than 31,000 commits went into it, and most of the
code in [engine/](engine) is theirs.

Mecha adds the rules of the 12.2.0 client, checked against the PTR, and what is around the simulator: the `mecha` commands, the
control window, reloading on save, workspaces and links to addons. What is new in wow-ui-sim is merged here regularly.

Use wow-ui-sim itself for other versions of the game, such as Classic Era, Mists or WoW Forever, or for its ready-made GitHub Action
and Docker image. Its people are in the `#wow-ui-sim` channel of the [wowless Discord](https://discord.gg/rTwWcfJXuz). If Mecha helps
you, give [their repository](https://github.com/Osso/wow-ui-sim) a star.

## Setup

You need [Node.js](https://nodejs.org) 22 or newer, git, and Rust to build the engine.

    cd engine && cargo build --release --bin wow-sim --features retail-12-2-0,tools && cd ..
    node cli/mecha.mjs setup

`setup` downloads Blizzard's interface code (44 MB, once) and says what is still missing and how to fix
it. A WoW installation is optional; with one, game art is shown. To type `mecha` instead of `node cli/mecha.mjs`, run
`npm link` in this folder.

On macOS 26, build the app with Xcode 26 or newer:

    mac/build.sh

It becomes `mac/build/Mecha.app`. Run the script again after you move this folder.

On Windows, build the app too:

    cd windows && cargo build --release && cd ..

It becomes `windows\target\release\Mecha.exe`. Pin it, or make a shortcut to it; it has to stay in this folder. The engine needs
ICU from vcpkg there, see "ICU for Windows" in [build.yml](.github/workflows/build.yml).

WoW Forever (1.60.1) has an engine of its own. Build it once, then add `--client forever` to any command, or choose the client at the top of Mecha's window:

    cd engine && cargo build --release --bin wow-sim --bin wow-cli --no-default-features --features sound,gui,casc,tools,client-wowforever --target-dir target/forever && cd ..
    mecha setup --client forever

Without Rust: on GitHub, open **Actions**, **Build**, choose the system under **Run workflow**, and download the result from the page
of that run. It is a folder with everything in it except Node.js; start `mecha` there. The Linux version needs a system as new as
Ubuntu 24.04 or Debian 13. It has the Retail engine only.

## Start

    mecha                  open Mecha; in an addon's folder, or a repository with one in it, with that addon
    mecha MyAddon Other    open Mecha with these addons, loaded together
    mecha "Raid night"     open a workspace
    mecha <link>           download an addon from GitHub, or its newest version, and open it

The game's UI fills one window and reloads when you save a file. A second window has everything else: scenarios, problems with
file and line, a console for Lua and slash commands, character, screen, sound, SavedVariables and screenshots. The gear in the
corner of the game window opens a menu with the same settings. The terminal stays free, and typing `mecha` again brings the windows
to the front. You can also open Mecha.app from the Finder, or drop addon folders on it. Closing the control window closes the game
and saves; closing only the game window keeps the session.

Click the name of the addon to open others. The list has the addons installed in the game and those you opened before; tick the ones
to load together. What a `.toc` requires is loaded too when it lies next to the addon or is installed. **Save as workspace** keeps the
ticked addons under a name, with the place, character and screen that you choose while it is open.

To try an addon that you came across, paste its link from GitHub into the search field of that list. A link to a repository gives the
newest release, or the source when there is none; a link to a branch, a pull request or a commit gives that source. Libraries that a
`.pkgmeta` file names are fetched too, as for a release. Links work for commands as well: `mecha check https://github.com/...`. From
CurseForge, Wago or WoWInterface, download the `.zip` file and drop it on the window, or give its path. Mecha keeps the addons in a
folder of its own and never changes your AddOns folder. **Update** there fetches a newer version, unless you changed files in it.

What an addon saves follows it, as in the game: its settings are the same whatever is loaded with it. A workspace with *separate
saved settings* keeps a copy of its own, for example for a clean start or for the settings of somebody who reported a bug.

On Windows `Mecha.exe` is the same app; drop folders on its window or its icon. Without it Edge shows the window, and the terminal
stays in use while Mecha is open. On a Mac without
the app, `mecha` asks in the terminal which addon to open, and then shows the game window with a few controls of its own.

These forms need a terminal. Started by a script, they open nothing, print the help and exit with 2. A folder that is named like a
command needs a `./` in front.

## Commands

These are for scripts and coding agents.

    mecha dev MyAddon                      open the windows and keep a log in the terminal; --no-panel, --no-sound
    mecha test MyAddon                     run MyAddon/tests/*.lua, headless
    mecha check MyAddon                    load it and report errors, blocked actions, outdated .toc, missing API
    mecha shot MyAddon -o ui.png           save an image; --frame <name> --crop frame for one frame
    mecha tree MyAddon --frame <name>      print frames with size, position and anchors
    mecha lua 'return UnitName("player")'  run Lua in the open dev window, or headless without one
    mecha scenarios                        list situations: raid-boss, mythic-plus, combat, dead, ...
    mecha help                             all options

All take `--client forever` for WoW Forever; without it they simulate Retail. Most take `--scenario <name>`, `--class`, `--spec` and `--dep <path or name>`. `test`, `check`, `shot`, `lua`, `scenarios` and `setup`
take `--json`. A path is a folder with a `.toc`, a folder with several addons, a `.zip` file or a link to a repository on GitHub.

Exit codes: 0 ok, 1 tests failed or the addon has errors, 2 wrong usage, 3 the engine or the UI did not load, 4 no tests found.

`mecha dev` checks changed files first: when one does not compile, it prints the line and keeps the last working UI. Mecha loads
a private copy of the addon and keeps its own SavedVariables, so it never writes to your addon folder or your WTF folder.

Defaults can go into a `mecha.config.json` in the folder you work in, or a parent:

    { "addons": ["MyAddon"], "dependencies": ["../LibFoo"], "scenario": "raid-boss", "class": "PALADIN", "size": "1920x1080" }

## With coding agents

Run `npm link` in this folder once, so that `mecha` works everywhere. Then paste this into your agent, in the addon's repository:

```text
Set up this repository so that coding agents check their work with Mecha, which runs WoW addons outside the game.

1. Run `mecha help`. Then read AGENTS.md in Mecha's folder: it is `mecha/AGENTS.md` inside the folder that `npm root -g` prints.
   If either is missing, ask me where Mecha is.
2. Find the addon: the folder with the .toc file. Run `mecha check <addon> --json` and tell me what it reports. Do not fix anything yet.
3. Add a short "Testing with Mecha" section to this repository's AGENTS.md, or to CLAUDE.md if only that exists. Create AGENTS.md
   if there is neither, and a CLAUDE.md with the line `@AGENTS.md` if you are Claude Code. Keep what is already there. It should say:
   - Before working on the addon, read Mecha's AGENTS.md, and how to find it as in step 1. Do not copy it or write down a path of
     this computer.
   - After every change run `mecha check <addon> --json` and `mecha test <addon> --json`, with the real addon path filled in, and
     judge by the exit code (4 from `test` means that there are no tests yet).
   - For visual changes take a picture with `mecha shot` and look at it. For code that runs in combat, repeat the check with
     `--scenario combat`.
   - Add a test in `<addon>/tests/` for new behaviour and fixed bugs.
   - Report results as "checked in the simulator", not as checked in the game.
4. If there are no tests, write one small test that shows that the addon loads, and run it. If the addon is packaged with a
   .pkgmeta file, add the tests folder to its `ignore` list.
5. Show me what you changed. Do not commit.
```

From then on, every session in that repository knows how to use Mecha. The full instructions stay in [AGENTS.md](AGENTS.md) here, so
they are up to date when you update Mecha.

## Windows

GitHub runs Mecha's tests, checks and screenshots on Windows too. What differs there:

- The engine is `engine\target\release\wow-sim.exe`.
- Blizzard's code, saved state, workspaces and addons from links go to `%LOCALAPPDATA%\mecha` (macOS: `~/Library/Caches/mecha`, and
  workspaces and addons to `~/Library/Application Support/mecha`; Linux: `~/.cache/mecha` and `~/.local/share/mecha`).
- WoW is looked for in the usual folders of each drive. Set `WOW_INSTALL_PATH` if it is elsewhere.
- `Mecha.exe` shows the control window with WebView2, which is part of Windows 11. Its log is `backend.log` in the folder above.
- Mecha talks to its window over a local port with a token instead of a socket file. It needs no admin rights.

## Settings

| Variable | Meaning |
| --- | --- |
| `MECHA_ENGINE` | use this engine binary |
| `MECHA_CACHE_DIR` | folder for Blizzard's code, sessions and SavedVariables, and for the next one unless it is set |
| `MECHA_DATA_DIR` | folder for workspaces and for addons from links |
| `WOW_INSTALL_PATH` | the World of Warcraft folder |
| `MECHA_EDITOR` | command that opens a file, such as `code -g {file}:{line}` |
| `MECHA_PANEL` | use this control window app |

## Licence

The engine in `engine/` is a fork of [wow-ui-sim](https://github.com/Osso/wow-ui-sim) merged up to commit 6afb4353 (25 December 2026)
and is licensed under the GPL-3.0. Its Lua machine in `vendor/rilua/` comes from [Osso's fork](https://github.com/Osso/rilua) of
[rilua](https://github.com/wowemulation-dev/rilua) 0.1.21, licensed under MIT or Apache-2.0. Blizzard's interface code is not part of
this repository; `setup` downloads it to your computer, and it remains Blizzard's.
