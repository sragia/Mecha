# Secure call errors

- [x] VERIFIED (W22, Retail 70688 and Forever 70707): `securecallfunction(fn, ...)` and `securecall(fn, ...)` catch callback errors synchronously. Successful results pass through without a status boolean. Preserve nil positions and the registered primitives' taint and name-lookup behavior.
- [x] VERIFIED (Wowless `addon/Wowless/test.lua` and `asynctests.lua`, Retail 12.2): the error goes to the configured error handler, which gets the message alone, and the caller goes on. An error that the handler raises itself does not reach the handler again.
- [x] INFERRED (`HandleLuaError` in `Blizzard_ScriptErrors.lua`): the handler runs on top of the functions that failed, so that `debugstack` and `debuglocals` find them there.
- [ ] UNKNOWN: exact failure return count. The simulator returns one nil from `securecallfunction` and nothing from `securecall`.

`tests/securecall_rust_names.rs` checks named and direct calls, failure recovery and multiple results. `tests/script_error_reports.rs` checks the reports, `tests/debug_functions.rs` the text of the stack. The upstream callback in `asynctests.lua:299` must reach its timer registration after calling `securecallfunction(error, marker, 0)`.
