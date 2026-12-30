# Secret values, capabilities and taint (12.2 and Forever)

How the engine decides what a secret value may do, where each rule comes from, and what it does not model.
"Documented" means Blizzard's generated API documentation or a warcraft.wiki.gg page states it.
"Measured" means a real 12.2.0.71601 client answered it. That outranks the documentation.
"Inferred" means nobody states it, and only the game can confirm it.

`tools/MechaProbe` asks the client; its answers are in `tests/conformance/client/`. Compare the engine with them:
`MECHA_ENGINE=<wow-sim> node tests/conformance/run-client-probe.mjs [--only secrets,consumers,taint]`.

## Where it lives

| Part | Place |
|---|---|
| Secret payload, capability mask, operators, table security | `vendor/rilua/src/table_security.rs`, `vm/execute*` |
| Rules for API functions and widget methods | `engine/src/lua_api/secret_boundary.rs`, `secret_boundary/policy.rs` |
| Error text and usage line | `engine/src/lua_api/secret_boundary/usage.rs` |
| `secretwrapwithcaps`, `hasallsecretcaps`, `hasanysecretcaps` | `engine/src/lua_api/globals/security/secret_capabilities.rs` |

The rules come from the API manifest (`api/*.json`, or `WOW_SIM_API_MANIFEST`). At startup every documented native
function gets a tag. The VM looks at the tag only when an argument is a secret, or when the documentation says that a
result can be secret without one. There are no rules per method in Rust, except two lists in `policy.rs`: methods whose
own code reads the wrapper, and objects that store secrets. Everything here needs the `secret-rules` feature, which
`retail-12-2-0` and `client-wowforever` turn on.
`WOW_SIM_TRACE_SECRET_BOUNDARY=1` prints documented functions that could not be tagged.

## WoW Forever

For Forever (1.60.1) the rules are documented or inferred, nothing is measured. Its documentation has the same secret
annotations, so the engine applies the rules below to it, also those marked "measured", which were measured on 12.2.
Differences:

- No capabilities (documented: the interface code names neither `SecretCapability` nor `secretwrapwithcaps`). No
  `secretwrapwithcaps`, `hasallsecretcaps` or `hasanysecretcaps`; an argument is judged by `SecretArguments` alone.
- `SecretWhenCurveSecret` (inferred from the name): a secret curve makes the result secret. The rule for secret arguments
  already does that. Secret points inside a public curve are not modelled.
- Argument types are not checked at the boundary: the errors were measured on 12.2 only.
- `FormatNumber` of a formatter is `AllowedWhenUntainted`. A `DurationTextBinding` formats a secret time natively, as the
  client's binding does (inferred).
- `C_UnitAuras` getters by index and slot refuse addon code while auras are secret (`RequiresUnitAuraAccess`; the error text
  is inferred).

## Values

| Operation on a secret | Addon code | Secure code |
|---|---|---|
| store, pass, `..`, `string.join`, `string.format`, `tostring` | allowed, result secret (measured) | same |
| arithmetic, `==`, `<`, `#`, index, call, table key, `rawequal` | error (measured) | works; result of arithmetic is secret |
| boolean test | error for a secret boolean, true for other types, false for nil | works |
| `type()` | real type | real type |
| `table.concat` of a secret element | error (measured) | works, result secret |
| `string.*`, `math.*`, `bit.*`, `select` that convert it | error (measured for one function of each kind) | works, result secret |
| `tonumber` | nil for text, also for `"12"` (measured); error for a number (inferred) | works, result secret |
| `unpack`, `next`, `pairs`, `rawget`, `table.*` | a secret table: error (inferred); secrets inside a public table: allowed | works |
| `string.format("%d", ...)` with secret text, also `"12"` | public `"0"`, as for public text (measured; for `SetFormattedText` inferred) | same |
| `string.format` with another argument that does not fit | secret `<invalid format string>` (wiki) | error |

The library functions raise when they convert the value: `attempt to perform numeric conversion on a secret number value
(execution tainted by 'MyAddon')`, or `string conversion on a secret string value`. `secretwrap(nil)` is a secret.

A secret used as a key by secure code makes the table secret: addons cannot access it, and secure reads from it give
secrets. `settablesecurity` options 0 to 2 are enforced.

## Capabilities

- `secretwrapwithcaps(caps, ...)` gives each value the capabilities its type can carry. An existing secret is returned
  unchanged. Number: Scalar, Index, Format, Color, Asset. String: Format, Asset. Boolean: Toggle. (Documented.)
- The presence of a secret is public: `secret == nil` is a public false for text and numbers (wiki) and tables (inferred).
- `secretwrap` gives none (measured).
- API results get the documented `SecretCaps`. Values derived by Lua operators or string functions get none (inferred).
- The channels of a colour that a colour curve gives for a secret, as in `UnitHealthPercent(unit, true, curve)`, have the
  Color capability alone (measured), so they can colour a texture or a bar. The documentation names only Scalar and Format.
- `hasallsecretcaps` and `hasanysecretcaps` accept secrets from addon code and return public booleans (measured), although
  the documentation marks them `AllowedWhenUntainted`.

## Arguments and results of API functions

Checked before the call, so a rejected call changes nothing:

| Documentation | Rule |
|---|---|
| `AllowedWhenUntainted` | addon code may not pass a secret, except to a `ConditionalSecret` argument |
| `AllowedWhenTainted` | addon code may, if the secret has all required capabilities |
| `NotAllowed`, `NeverSecret` argument | nobody may |
| `SecretArgumentsRequiredCaps`, `SecretRequiredCaps` | not required of secure code |
| `SecretArgumentsAddAspect` | the widget gets the aspect; `ClearText` and `SetToDefaults` remove it |

- A secret inside a documented structure, list or color counts like a secret argument, and one in an extra position follows
  the rule of the function (both inferred). Functions whose first argument may be anything (`issecretvalue(UnitName(unit))`)
  accept extra secrets. `NeverSecretContents` tables may hold none.
- A secret argument makes the results secret for every caller (the wiki states it for "constant secret accessors").
- `SecretReturns`, `SecretReturnsForAspect` and `SecretWhenAnchoringSecret` give secrets to addon code only.
- A structure without documented fields, such as `TooltipData`, gets secret fields when an argument was secret, except
  `type` and `dataInstanceID` (inferred). A tooltip line with secret text is added, and its `GetText` is secret
  until `ClearLines` (inferred).
- A duration object is no secret itself. With secret times its getters give secrets with the documented capabilities
  (inferred). Addon code gets such an object where the function with the same times as numbers returns secrets: for casts,
  channels, cooldowns, charges, loss of control and totems (documented for `UnitCastingDuration`, inferred for the others).
  `C_UnitAuras.GetAuraDuration` needs access to the aura instead. A duration without a time stays public, also in combat
  and also for a secret spell (measured for a cooldown and for charges).
- After a secret value, range or timer the texture of a linear StatusBar has a secret size, place and texture coordinates,
  and so has what is anchored to it. The bar itself has not, and neither has a radial bar (inferred).
- `OnSizeChanged` passes a secret size as a secret (inferred).
- `SetTexture` needs the Asset capability from addon code. `C_Spell.GetSpellTexture` gives it also for a secret spell;
  `C_Spell.GetSpellInfo(secret).iconID` has none (documented).
- `OnValueChanged` receives a secret after a secret `SetValue` (measured).
- FontString (measured): after `SetText(secret)` a public `SetText` still leaves the text secret. `ClearText` makes it public
  again, but the size stays secret. A frame anchored to it has a secret position and size. `SetToDefaults` clears all of
  it (inferred).

Error text (measured): `MyAddon.lua:9: bad argument #1 to 'SetValue' (Usage: self:SetValue(value [, interpolation]). Secret
value does not have an allowed capability for tainted execution on this argument.)`. Without any permission it ends in `Secret
values are only allowed during untainted execution for this argument.` `SetTexture` has a text of its own. As in Lua, the name
is `'?'` and the position is missing when `pcall` calls the function directly.

## Data that is secret at the moment

`engine/src/c_api/secrecy.rs` answers the documented `SecretWhen*` and `SecretIn*` predicates from the restriction state
(`C_RestrictedActions`). `C_Secrets` reports the answers, and the boundary applies them to the results of every documented
function with such a predicate, for addon code only. `C_UnitAuras` and `C_TooltipInfo` check aura access themselves.

- The Map restriction alone makes no auras, cooldowns or stats secret; Combat, Encounter and ChallengeMode do (measured).
- Cooldowns: Combat, Encounter, ChallengeMode or PvPMatch. The global cooldown (61304) never (measured).
- Identity (name, GUID, class, group role): on a restricted map, units outside the group that are not the player's. Names of
  players stay public in PvP.
- Unit stats: with auras and cooldowns, by the same condition (measured). Totem slots: likewise (inferred); `GetTotemInfo` gives secrets then also for an empty slot, for which
  `C_Secrets.ShouldTotemSlotBeSecret` still says false (measured).
- `UnitStagger`: secret for every unit but the player and its own units, also outside of combat (measured).
  `UnitGetIncomingHeals`: public for a creature (measured) and for a missing unit, secret for the units of players (measured
  for the player, inferred for the others), although its documentation says `SecretReturns`.
- Power: never combo points, runes, soul shards, holy power, chi, arcane charges and essence (measured). The other types are
  secret if the unit has them; a type that the class lacks is a public 0 with maximum 0. The alternate types are always secret.
  Which class has which type is measured for a Monk and a Warrior only, without their specializations. No flag per spell is known.
- Event payloads follow the predicates of the events (`engine/src/lua_api/secret_events.rs`). Unit tokens in them stay public:
  measured for casts, inferred for the rest.
- The restriction changes after `PLAYER_REGEN_DISABLED`, `ENCOUNTER_START` and `ENCOUNTER_END` have run (measured).
- Maximum health and power: every unit but the player and its own units, also party members (measured). Loss of control: always.
- Threat state: never, also at a boss (measured).
- Comparisons with compound tokens: on a restricted map.
- All results of `UnitClass` are secret together, although the documentation marks only the first as `ConditionalSecret`
  (measured in the game).

### Raids (assumed)

No raid was measured. The rules below follow the experience of a player of the live game, not a client file:

| Situation | Restrictions | Taken from |
|---|---|---|
| Raid encounter (`raid-boss`) | Combat, Encounter, Map, Chat | the measured boss of a Mythic+, without ChallengeMode |
| Raid instance, no encounter (`raid`) | Map; with trash also Combat | the measured ordinary dungeon |
| Raid group in the open world | none; in combat Combat | a party there |

In a raid instance without combat, auras, cooldowns and stats are public then. Names, GUIDs and classes of units outside the
group are secret, and so are comparisons with compound tokens such as `raid4target`. With trash in combat everything is
secret that Combat makes secret.

## Taint

- `securecall` and `securecallfunction` restore the caller's taint afterwards; they do not hide it from the callee.
- A coroutine starts with the taint of its creator. `table.insert` taints the slot. A `secureexecuterange` step has the
  taint of its pair. `issecurevariable` follows `__index` tables.
- What Blizzard's Lua writes into a table while an addon calls it is tainted (measured with `CallbackRegistryMixin`). The
  rule covers chunks named `@Interface...`; the simulator's own Lua stands in for native code and keeps clean records.
- A constant is the exception: `t.on = true`, `= nil`, `= 1` or `= "text"` in Blizzard's Lua leaves the slot secure, also when an
  addon called it, because the taint of a table slot comes from the value and a constant has none (public research, Elune).
  Plater turns options of Blizzard's nameplates on and off through `TextureLoadingGroupMixin.AddTexture` that way.
- A slot belongs to the code that last assigned it: an assignment on a stack without taint makes it secure again, also with
  `nil` or `rawset`. A value read from a tainted slot taints the reader, so what it writes afterwards is tainted, also a copy
  (both inferred; the measured cases are in the line above).
- `next`, `pairs`, `ipairs`, `unpack`, `rawget`, `table.concat`, `table.remove` and other native functions that read a tainted
  slot taint their caller as well (inferred: Blizzard's `SecureTypes.lua` calls them through `securecallfunction` for that reason).
- A field that an addon emptied stays tainted until the table is built anew. Bartender4 and others clean a table of Blizzard's
  that way: they assign `nil` to new keys until `issecurevariable` answers true.
- An upvalue keeps the taint of the code that last assigned it through a closure.
- Execution stays tainted after an addon function returns to secure Lua (inferred). `wow-sim` turns this on. A
  `WowLuaEnv` made by a Rust test does not; it can call `keep_taint_after_addon_calls()`.
- `debuglocals` prints `<secret>` for a secret local (inferred).
- `A_Admin.RunSecure(fn, ...)` is a tool function. It runs `fn` without any taint and does not exist in the game.

## Known gaps

- Threat values and `SecretWhenEncounterEvent` do not follow the restriction state: the documentation leaves their rules open
  (`ENCOUNTER_TIMELINE_EVENT_ADDED` stays plain). Spectators and commentators have no exemption, because they do not exist here.
- The children of a frame with a secret alpha or scale have a public effective alpha or scale. Nobody states what the game does.
- Blizzard's locked-down frames, such as `AuthChallengeFrame`, answer the getters of an addon, although `IsForbidden` is true. Frames
  after `SetForbidden` refuse.
- Secure code gets plain values from getters whose secrecy follows from an aspect. If it hands such a value to an addon,
  the addon receives a plain value where the game would pass a secret.
- Locals carry no taint. Reading a local that holds a tainted value does not taint the reader.
- A local that secure code assigns directly keeps the upvalue taint an addon closure gave it earlier.
- `pcall` ends taint like `securecall`; the game may let it continue.

## Check in the game first

Not answered by the client files yet. MechaProbe asks all of these (`open.*`), and more in its groups `unit-secrets`, `spell-flags`,
`group`, `forbidden`, `accessor`, `secret-table` and `taint.slash`: log in with it and type `/mechaprobe`.

1. `/run print(pcall(tonumber, secretwrap(5)))` The same with a number: an error, or a secret number? The engine raises.
2. `/run print(pcall(function() CreateFrame("Frame"):SetScale(1, secretwrap(2)) end))` Is a secret in an extra position
   an error? The engine raises.
3. `/run print(pcall(function() return next(secretwrap({})) end))` The text for a secret table. The engine says `attempt to
   iterate a secret table value`.
4. `/run print(issecretvalue(C_Spell.GetSpellChargeDuration(secretwrap(121253)):GetStartTime()))` Are the times of a
   duration object from a secret spell secret? The engine says yes.
5. `/dump C_TooltipInfo.GetSpellByID(secretwrap(19750))` Which fields are secret? The engine: all but `type` and
   `dataInstanceID`.
6. `/run local a = secretwrap({}) print(pcall(function() return a == a end), pcall(function() return a == nil end))` The
   engine raises for the first and answers false for the second.
7. `/run GameTooltip:SetOwner(UIParent, "ANCHOR_CURSOR") print(pcall(GameTooltip.AddLine, GameTooltip, secretwrap("a")))
   print(issecretvalue(GameTooltip:GetLeftLine(1):GetText()))` The engine: accepted, secret.
