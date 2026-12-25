# The player's power

What casts do to the player's power on 12.2, and what the power does by itself. The other clients keep a supplied power as it is. Refused casts: [spell-cast-times.md](spell-cast-times.md); price and usability: [spell-recovery.md](spell-recovery.md).

## What it must do

- [x] A cast that succeeds takes its costs: the least price and as much of the optional part as the player has. A cost in runes takes that many ready runes, a cost in health leaves at least 1.
- [x] It gives what the spell generates: the effects of type 30 (`ENERGIZE`) of the client's table SpellEffect, or, when a script of the server does it, the amount in the resolved description ("Generates 1 Holy Power.", "Awards 2 combo points."). INFERRED: for one target hit. An amount "over 6 sec" is an aura's and is not given.
- [x] Powers recharge and fade with the rates of the client's table PowerType (12.2.0.71601): energy 10 and focus 5 per second, rage and runic power −1.25 out of combat, holy power and combo points −0.1 after 10 seconds without a change, soul shards towards 3, and so on. INFERRED: haste counts for the powers that recharge; mana, which has no rate in the table, regains 0.8 % of its maximum per second.
- [x] `GetPowerRegen` and `GetPowerRegenForPowerType` return these rates, unless a host supplied others.
- [x] `UNIT_POWER_FREQUENT` and `UNIT_POWER_UPDATE` follow each change with the unit and the token of the power. INFERRED: while a power flows, the first comes at most ten times a second and the second every two seconds and when it is full.
- [x] `IsUsableAction` returns false, true for a spell that the player cannot pay for. When this changes for slots of the action bars, `SPELL_UPDATE_USABLE`, `ACTIONBAR_UPDATE_USABLE` and `ACTION_USABLE_CHANGED` follow, the last with a list of `{ slot, usable, noMana }` (`ActionBarSharedDocumentation.lua`, `ActionUsableState`).
- [x] `A_Admin.GiveSpellCost(spellID)` gives the player what is missing to cast a spell.

## Known gaps

Auto attacks give no rage. Talents and buffs that change what a spell costs or generates count only as far as the resolved description knows them. Channels with a cost per second take only the first price.

## Tests asserting this spec

`tests/player_power.rs`; unit tests in `src/lua_api/globals/real/player_power.rs`.
