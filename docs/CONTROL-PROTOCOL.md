# Control protocol

The control window has no logic of its own. A backend written in Node owns the addon session, the game window and the files; a
front end shows what the backend says and asks it for things. The front end is the page in `panel/`: plain HTML, CSS and
JavaScript without a build step. `mac/` and `windows/` are small apps around it. Where they are not built, the backend serves the page to a browser. Open `panel/index.html?demo` through any local web server to work on it with made-up content.

## Transport

One JSON object per line, UTF-8, over the backend's stdin and stdout. There are three ways to get connected:

- The front end starts `node cli/mecha.mjs control` and talks to it. `--verbose` adds a log on stderr; nothing but messages is
  written to stdout.
- `mecha dev` starts the front end with the argument `--attached`. Then the front end's own stdin and stdout are the connection:
  it reads messages from stdin and writes commands to stdout, and must print nothing else.
- Without an app (`cli/src/webpanel.mjs`; on Windows when `windows/` is not built, or with `MECHA_PANEL=web`), the backend listens on a free port of 127.0.0.1.
  `GET /events` is an event stream with one message per event, `POST /command` takes one command. Both need the token from the
  address that the window was opened with, and requests from other sites are refused.

When the front end closes its side or dies, the backend asks the game to quit, waits until SavedVariables are saved, and exits.
If the backend itself is killed, a small guard process does the same. `mecha dev` differs in one point: when an attached front end
dies without `quit`, the game window stays open until Ctrl+C in the terminal.

## Commands

    {"id": 7, "command": "setCombat", "args": {"on": true}}

Each gets exactly one `reply` with the same `id`, when the work is done. Any `state` that follows from it has been sent before.
Commands for the game run one after another, so they may be sent without waiting.

    {"type": "reply", "id": 7, "ok": true, "result": null}
    {"type": "reply", "id": 7, "ok": false, "error": "The game window is not open."}

`error` is written for the user.

| Command | Arguments | Effect and result |
| --- | --- | --- |
| `open` | `paths` | Opens addon folders with the choices remembered for them, in place of the open session. When they are open already, only makes sure that the game runs. The folder of a workspace opens that workspace. A .zip file or a link is downloaded first, see `download`. |
| `openWorkspace` | `id` | Opens its addons with the choices made in it. `{missing}` names those whose folder is gone. |
| `saveWorkspace` | `name`, `paths`, `ownSettings?` | Saves addons under a name, with the choices of the open session, and opens them; `{id, missing}`. A workspace that has the name already gets these addons. |
| `renameWorkspace` | `id`, `name` | |
| `deleteWorkspace` | `id` | Deletes it with the settings that it keeps for itself, not the addons. |
| `close` | | Ends the session and saves. |
| `quit` | | Ends everything. `bye` follows when it is done. |
| `chooseFolder` | | `{path}`, or null in it when nothing was chosen. Shows the system's folder dialog; the apps show their own. |
| `chooseBackground` | | Shows the system's dialog for a picture and puts it behind the UI. The apps show their own dialog and then uses `setBackground`. |
| `findAddons` | `folders?` | `{addons: [{name, paths, parts, clients, download}]}`: what is in the AddOns folders of the installed game, what was opened before, what was downloaded, and what is in `folders`. An addon with several folders is one entry, as in the game's own list: `paths` has all of them, `parts` the names of those besides the addon itself. Links are followed. `download` is null, or `{id, link, from, version, isFixed, fetchedAt}`; with `isFixed` there is never a newer version. |
| `download` | `link` | Fetches the addons that a link to GitHub, a link to a .zip file or the path of one means, or their newest version, and opens nothing: `{id, version, was, paths, missing, edited}`. `was` is the version from before or null, `missing` lists libraries as `{path, why}`, and `edited` names files that somebody changed: then nothing was updated. |
| `removeDownload` | `id` | Deletes the downloaded copy. Refused while one of its addons is loaded. |
| `forgetRecent` | `paths` | |
| `reload` | | Loads changed files and rebuilds the UI. Fails, and changes nothing, when a file does not compile. |
| `restart` | | Starts the game again, or opens it when it is closed. |
| `showOptions` | | Brings the options window to the front, as the gear in the game window does. |
| `showGame` | | Brings the game window to the front, also a minimised one. The apps first give the game its place at the front, because the system only allows that to the app in front. |
| `closeGame` | | Closes the game window and keeps the session. |
| `setAutoReload` | `on` | |
| `setClient` | `client`: `retail` or `forever` | Closes the game and opens the same addons with the same choices in the game of the other client. Refused, and nothing closes, when that is not set up. |
| `setScenario` | `name` or null | |
| `setCombat` | `on` | |
| `setLive` | any of `players` 1 to 40 (the whole group; more than 5 make a raid), `enemies` 0 to 20 (creatures around the player; a boss and arena opponents do not count), `rotDamage` 0 to 4 (damage that the group takes, and in combat the enemies too), `xp` 0 to 1 or null for the maximum level, `moving`, `mounted`, `flying`, `falling`, `swimming` | Changes the simulated world at once. |
| `setCharacter` | any of `class`, `spec`, `race` | A specialization of the same class changes at once. |
| `setDisplay` | `size` `{width, height}` or null, `uiScale` or null | A UI scale changes at once. |
| `setSound` | any of `muted`, `volume` 0 to 1 | See below. |
| `setBackground` | `kind`, `file?` | see Background; remembered |
| `clearProblems` | | |
| `openFile` | `file`, `line`, `editor` | Shows a file in the given or the chosen editor. |
| `readLines` | `file`, `line` | `{from, lines}`: the line and two around it, `from` is the number of the first. Only for files of the open addons. |
| `setEditor` | `editor` | An `id` from `hello.editors`. |
| `resetSavedVariables` | | Deletes what the simulator saved for the addon and restarts. |
| `findWtf` | | `{folders}` of the installed game. |
| `listWtf` | `dir` | `{entries: [{account, realm, character, files}]}` that have settings of the open addons. |
| `importSavedVariables` | `dir`, `account`, `realm`, `character` | Copies one entry in place of what is saved, and restarts. The WTF folder is only read. |
| `runLua` | `code`, `as` (an addon's name, or null) | `{ok, values, prints, error, blocked}`. With `as` it runs with that addon's taint, else as secure code. |
| `runSlash` | `text` | Types a slash command into the chat. Result as for `runLua`. |
| `clearConsole` | | |
| `listEvents` | | `{events: [{name, payload}]}`, the events of 12.2. |
| `fireEvent` | `name`, `args` (Lua values as text) | Result as for `runLua`. |
| `listFrames` | `filter`, `visible`, `addon` | `{frames, total}`; at most 4000. Each has `name`, `type`, `width`, `height`, `x`, `y`, `visible`, `strata`, `level`, `addon`, `details`. |
| `screenshot` | `output`, a .png file | `{output, width, height}` |

A choice that only counts from the start of the game (class, race, window size) is listed in `needsRestart`, and the backend
restarts the game about a second later by itself.

## Messages

A front end must ignore fields and message types that it does not know.

- `hello`, once: `protocol` (1), `client`, `platform`, `home` and `editors`.
- `state`, in full whenever something in it changed, at most every 40 ms: `session` (null when none is open), `clients`, `workspaces`, `recents`,
  `editor`, `sound` and `background`.
- `problems`, in full: `problems` and `dropped`, the number of further ones that were not kept.
- `console`: one `entry` for the transcript, with `at`, `source` (`input`, `output`, `result`, `error`, `print`), `text` and `as`.
- `download`: how far a download is, with its `link`, a `text` for the user and `share`, 0 to 1 or null. The reply says when it is done.
- `front`, only on Windows: the front end should bring its window to the front. The page ignores it, the app does it.
- `reply`, see above, and `bye`: the front end should close.

Times are milliseconds since 1970. `cli/test/fixtures/protocol.ndjson` has one of each; the Node tests compare it with what the
backend sends.

`session.phase` is `starting`, `running`, `reloading`, `closing`, `closed`, `crashed` or `failed`; `message` says why for the last
two. After a crash the game opens again when a file is saved. `held` means that the last change was not loaded because a file does
not compile; those problems have an `id` that starts with `held:`.

A problem has `kind` (`syntax`, `luaError`, `loadFailure`, `blocked`, `forbidden`, `missingDependency`, `toc`, `unmodelledCall`,
`unmodelledApi`, `unknownApi`), `severity` (`error`, `warning`, `note`) and `side`: `addon` for what the addon has to fix, `simulator`
for Blizzard's code and for what Mecha does not simulate.

`live` and `combat` last for the session, on top of the scenario. They are not remembered.

## Clients

`clients` lists the games that Mecha simulates: `{name, label, missing}`, where `missing` names what has to be set up first with
`mecha setup --client <name>`. `session.client` is the one that runs. It is remembered for the addons, or in the workspace, with the
other choices. Each client has an engine, saved settings and a specialization of its own, so changing it starts the game again.
`hello.client` is the version of the client that the backend was started for.

## Addons and workspaces

`session.addons` has all loaded addons. Those with the role `dependency` were not chosen: a `.toc` requires them, and they lie next to
the addon or in an AddOns folder of the installed game.

What an addon saves follows it, as in the game: opened with others, it starts with the settings that it saved last. So the settings
of an addon are the same in every combination. A workspace with `ownSettings` has a copy of its own instead, which starts with the
settings at that moment. `session.workspace` is the `id` of the open workspace, or null.

## Background

`background` is `{kind, file}`: what the game window shows behind the UI, remembered for all addons. `kind` is `default` (Mecha's
picture, `assets/backgrounds/default.jpg`), `black` or `image`; `file` is the last picture that was chosen, a PNG or JPEG, or null.
`setBackground {kind, file}` changes it at once and is refused when the game cannot read the picture. The engine gets the picture through `MECHA_BACKGROUND` at the start and
`A_Admin.SetWorldBackground(path)` later. Both also take `black`. Without a background, as in tests and
`mecha shot` without `--background`, the engine draws its own dark tiles.

## Sound

`sound` is `{muted, volume, live}`. It is Mecha's own volume, on top of the game's `Sound_` settings, so addons see no difference,
and it is remembered for all addons. `live` says whether the running game can change it at once; a front end should offer a switch
for the running game only then. Otherwise the choice counts from the next start, through `WOW_SIM_NO_SOUND`.

The backend passes it to the engine over the engine's control channel as `{"SetSound": {"muted": true, "volume": 0.8}}`. Both
fields are optional, and the answer is the state: `{"Output": "{\"muted\":true,\"volume\":0.8}"}`. An engine that started with
`WOW_SIM_NO_SOUND=1` starts muted and opens the audio device when it is unmuted. An engine without the request answers with an
error, and `live` stays false.

## The menu in the game window

The gear in the corner of the game window opens a menu with the same settings as the options window. Both build them from
`panel/settings.js`, which says for each setting which command changes it, so a new entry there appears in both places.

The engine draws the menu but does not know what the settings mean. The backend passes them over the control channel whenever they
change: `{"SetMenu": {"menu": {"groups": [{"title", "items": [...]}], "actions": [{"id", "label", "problem"}], "problem": null}}}`.
An item has `id`, `label`, `kind` and `value`; `choice` has `options`, a list of `[value, label]`, and `switch` is on or off. Items
with `half` stand side by side. `problem` says why the last change did not work, and `open` opens or closes the menu.

For each choice the engine prints `@@MECHA {"t":"menu","id":"players","value":20}` and shows the new value at once. The backend makes
the change and sends the menu again, with the old value if it did not work. `@@MECHA {"t":"menu","open":true}` tells that the menu
was opened or closed, so that a window that replaces another one can open it again. An engine that never got a menu prints
`@@MECHA {"t":"options"}` when the gear is clicked, and the backend brings the options window to the front.
