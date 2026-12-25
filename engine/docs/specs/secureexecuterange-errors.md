# secureexecuterange errors

The client reports the Lua errors of `secureexecuterange` callbacks as warnings (VERIFIED for Retail, Forever and Mists, clean-room request 97). Vendor callback registries dispatch most internal events through it.

- [ ] A failing entry does not call the error handler. Its error and the stack after the unwind are queued (limit 100) and arrive as `LUA_WARNING`, text `<err>\n|cffffd200Stack:|r\n<stack>`.
- [ ] On 12.2 they wait in the script error queue (limit 200) and arrive as `SCRIPT_ERROR`. INFERRED: with the type `Lua`, the same text, and an empty stack and empty locals, because "warnings have no separate callstack data" (`Blizzard_ScriptErrorsFrame.lua`).
- [ ] The log of the simulator (stderr, console) shows the first one of its kind as `Lua error:`, with the functions that failed. The client has nothing for this.
- [ ] The entries after a failing one still run. The vendored rilua goes through the pairs that the table had at the start; in the client the traversal is live, as with `next`.
- [ ] Each entry runs with the caller's taint plus the taint of its table slot.
- [ ] Wrong arguments raise `Usage: secureexecuterange(table, callback)` (INFERRED outside Mists).
- [ ] `lua-errors` lists these messages with `"warning": true` and exits with a failure.

## Taint of entries

A tainted caller reached the callback before this change. The new behaviour: an entry that tainted code wrote taints its one call. Addons write into these vendor lists: `CallbackRegistry.lua:181,204,213`, `Blizzard_SettingsRegistrar.lua:17`, `Blizzard_MapCanvas.lua` (data providers, pins), `EditModeManager.lua` (registered system frames), `ScrollingMessageFrame.lua:173`, `ChatFrameUtil.lua:811` (slash commands), `EventUtil.lua:62`, `SecureTypes.lua:74,197`. UNVERIFIED: whether one of these calls reaches protected code.

## Known gap

rilua has no taint tags on stack values, so tags of the arguments (key, value, function, extra arguments) do not taint a call.


Tests: `tests/security_api.rs`, `tests/callback_warnings.rs`, `tests/script_error_reports.rs`; rilua `stdlib::taint`.
