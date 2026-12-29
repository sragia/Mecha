# Mecha architecture

Mecha runs WoW addons outside the game: headless for agents and CI, or in a window with hot reload.
Target client: **12.2.0** (interface 120200, build 71601, product `wowxptr`).

## Layers

| Path | Role |
|---|---|
| `engine/` | Fork of Osso/wow-ui-sim (GPL-3.0), merged up to the commit in `engine/UPSTREAM`, with our changes. Rust: Lua VM bindings, FrameXML loader, layout, wgpu renderer, CASC art. |
| `vendor/rilua/` | Fork of rilua 0.1.21, the engine's Lua 5.1 VM (taint and secret values live here). |
| `api/<version>.json` | API manifest generated from Blizzard's own `Blizzard_APIDocumentationGenerated`. |
| `cli/` | `mecha` command (Node 22, no dependencies): run, watch, test, screenshot, inspect. |
| `panel/` | The control window: one page for macOS and Windows. Shows what the backend in `cli/` says: [CONTROL-PROTOCOL.md](CONTROL-PROTOCOL.md). |
| `mac/` | The macOS app that shows `panel/`. |
| `windows/` | The Windows app that shows `panel/`, with WebView2. |
| `lua/` | Scenario library and test helpers that run inside the simulated client. |
| `tests/` | Mecha's own tests: `run-conformance.mjs` checks the client's rules, `run-render.mjs` what it draws, `run-windows.mjs` opens and clicks through Blizzard's windows. |

12.2 is a new epoch, `retail-12-2-0`, on the engine's Retail profile (not its PTR profile, which models far less).

## Contracts

**UI source.** `WOW_SIM_BLIZZARD_UI_PATH=<dir>`: `<dir>` holds `Interface/AddOns` and `version.txt`. When set, the
engine loads Blizzard UI from there and skips cache provenance checks. Default location:
`<cache>/ui/<version>.<build>` (Gethe/wow-ui-source `ptr2`).

**API manifest.** `WOW_SIM_API_MANIFEST=<file>`: read at Lua environment creation. Shape:

```
{ "version": "12.2.0.71601", "interface": 120200,
  "enums":     { "<Enum name>": { "<field>": <number> } },
  "constants": { "<group>": { "<name>": <value> } },
  "events":    { "<LITERAL_NAME>": { "system": "...", "synchronous": bool, "payload": [ {name,type,nilable} ] } },
  "functions": { "<C_Ns.Name | GlobalName>": <fn> },
  "methods":   { "<ScriptObject, e.g. SimpleTextureBaseAPI>": { "<Method>": <fn> } },
  "widgets":   { "<Widget type>": { "objectType"?, "virtual"?, "inherits": [type], "methods": [name], "scripts": [name] } } }
<fn> = { "args": [<arg>], "returns": [<arg>], plus every secret/protection annotation in the docs, verbatim:
         SecretArguments, SecretArgumentsRequiredCaps, SecretArgumentsAddAspect, SecretReturns..., HasRestrictions, ... }
<arg> = { "name", "type", "nilable", "default"?, plus per-argument annotations verbatim (SecretRequiredCaps, NeverSecret, ConditionalSecret, SecretCaps, ...) }
```

`widgets` comes from an observed client (`tools/gen-api-manifest.mjs --observed`), not from the documentation. It decides which
methods and script handlers a widget has: `frame.SetText` is nil on a plain Frame, as in the game. A method that the client has
and the engine does not implement returns its documented default and is reported as unmodelled.

**Platforms.** macOS and Windows are both targets. `<cache>` is `MECHA_CACHE_DIR`, else `%LOCALAPPDATA%\mecha` (Windows),
`~/Library/Caches/mecha` (macOS), `$XDG_CACHE_HOME` or `~/.cache/mecha` (Linux).

**Control channel** (hot reload, live inspection). Unix: socket `/tmp/wow-lua-<pid>.sock`. Windows, or anywhere with
`WOW_SIM_LUA_SERVER=tcp`: loopback TCP, with `<temp dir>/wow-lua-<pid>.json` holding `{pid, port, token}`; the client
sends the token as its first line. The JSON line protocol is the same on both.
Requests besides running Lua, screenshots and mouse input: `{"SetSound": {"muted": bool, "volume": 0..1}}` (both optional)
answers `{"muted", "volume"}`; `"GetFrameStats"` answers the measured `fps`, `frameMs` (cost of a frame: the sum of `tickMs`,
`drawMs` and `prepareMs`), `ticksPerSecond` and `mainThreadBusyPercent`, sampled each second. The window only redraws on change,
so a low `fps` alone does not mean that it is slow. Lua's `GetFramerate` stays 60, so runs are repeatable. Answers are JSON
text inside `{"Output": "..."}`. Mouse coordinates are canvas units: 768 from top to bottom. `{"MouseMove": {"x", "y"}}`,
`{"MouseClick": {"x", "y"}}`, `{"MouseButton": {"x", "y", "button": "LeftButton", "RightButton", "MiddleButton", "Button4" or "Button5", "down": bool}}` and
`{"MouseWheel": {"x", "y", "delta"}}` (notches, positive away from the user) go through the window's own mouse code, so a drag is
a press, moves and a release. They work in a window that is not on the screen.

`A_Admin.SetPlayerXP(current, max)` sets the player's experience and fires `PLAYER_XP_UPDATE`.
`A_Admin.PressKey(key[, text])` and `A_Admin.ReleaseKey(key)` press keys like the window does: the focused edit box, then the
frames that listen to the keyboard, then the key bindings. `key` may carry modifiers, such as `SHIFT-1`.
`A_Admin.SetUnitTapDenied(unit, denied)` and `A_Admin.SetSkillLines(rows)` set what `UnitIsTapDenied` and `C_SkillInfo` answer.

**A fresh client per test file.** `run-tests --copies` loads the client once and gives each test file a copy of that process
(`engine/src/client_copy.rs`): `fork` on Linux and macOS, `RtlCloneUserProcess` on Windows, which is not documented. Copies share
the memory that they do not change. Only the thread that made the copy exists in it, so nothing before that point may leave work to
another thread. `MECHA_COPIES=0` starts a client for each file instead, which also happens where copying fails; both must report the
same.

**Fidelity rule.** Never fake silently. Behaviour the engine does not model must be reported as unmodelled, so a
passing test means something. Blizzard Lua is never patched to hide an engine gap.
