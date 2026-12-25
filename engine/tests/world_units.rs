//! The creatures and enemy players that `A_Admin.AddWorldUnit` puts around the player: tokens,
//! events, threat, casts, damage and auras.
#![cfg(feature = "retail-12-2-0")]

use wow_ui_sim::lua_api::WowLuaEnv;

const PRELUDE: &str = r#"
    A_Admin.SetManualClock(0)
    A_Admin.SetWorldUnitCasts(false)
    local log = {}
    local function note(_, event, ...)
        local line = { event }
        for i = 1, select('#', ...) do
            local value = select(i, ...)
            line[i + 1] = type(value) == "table" and "{}" or tostring(value)
        end
        log[#log + 1] = table.concat(line, " ")
    end
    local function listen(...)
        local frame = CreateFrame("Frame")
        for _, event in ipairs({ ... }) do frame:RegisterEvent(event) end
        frame:SetScript("OnEvent", note)
        return frame
    end
    -- The events since the last call, one per line.
    local function events()
        local text = table.concat(log, "\n")
        log = {}
        return text
    end
    local function same(actual, expected, what)
        if actual ~= expected then
            error(("%s: expected\n%s\ngot\n%s"):format(what or "value", tostring(expected), tostring(actual)), 2)
        end
    end
    local function add(def)
        def.name = def.name or "Training Creature"
        return A_Admin.AddWorldUnit(def)
    end
    local function addon(f, ...)
        debug.setobjecttaint(f, "TestAddon")
        return pcall(f, ...)
    end
"#;

fn run(script: &str) {
    let env = WowLuaEnv::new().expect("create Lua environment");
    env.set_logged_in(true);
    env.eval::<()>(&format!("{PRELUDE}{script}"))
        .expect("units of the world");
}

#[test]
fn a_unit_answers_the_same_by_every_token_it_has() {
    run(r#"
        local guid = add({ npc = 7, token = "boss1", level = 82, class = 8, health = 300, healthMax = 400,
            classification = "elite", creatureType = "Mechanical" })
        add({ name = "Another", class = 4 })
        A_Admin.TargetWorldUnit(guid)
        A_Admin.SetInCombat(true)
        local queries = {
            UnitExists = true, UnitName = "Training Creature", UnitGUID = guid, UnitHealth = 300, UnitHealthMax = 400,
            UnitLevel = 82, UnitEffectiveLevel = 82, UnitClassification = "elite", UnitCreatureType = "Mechanical",
            UnitIsPlayer = false, UnitIsDeadOrGhost = false, UnitAffectingCombat = true, UnitPowerMax = 250000,
            UnitIsConnected = true, UnitIsVisible = true, UnitPlayerControlled = false,
        }
        for _, unit in ipairs({ "boss1", "nameplate1", "target", "NamePlate1" }) do
            for name, expected in pairs(queries) do same(_G[name](unit), expected, name .. " " .. unit) end
            same(select(2, UnitClass(unit)), "MAGE", "UnitClass " .. unit)
            same(UnitReaction(unit, "player"), 2, "UnitReaction " .. unit)
            same(UnitCanAttack("player", unit), true, "UnitCanAttack " .. unit)
            same(UnitIsFriend("player", unit), false, "UnitIsFriend " .. unit)
            same(UnitIsUnit(unit, "target"), true, "UnitIsUnit " .. unit)
            same(UnitIsUnit(unit .. "target", "player"), true, "the target of " .. unit)
        end
        same(UnitName("nameplate2"), "Another")
        same(UnitIsUnit("nameplate2", "target"), false, "another unit is the target")
        same(UnitTokenFromGUID(guid), "target", "UnitTokenFromGUID")
        for _, unit in ipairs({ "boss2", "nameplate3", "nameplate0", "nameplate41", "nameplate", "arena1" }) do
            same(UnitExists(unit), false, unit)
            same(UnitGUID(unit), nil, unit)
        end
    "#);
}

#[test]
fn events_come_once_for_each_token() {
    run(r#"
        local guid = add({ token = "boss1", health = 300, healthMax = 400 })
        local other = add({ health = 50, healthMax = 100 })
        A_Admin.SetInCombat(true)
        A_Admin.TargetWorldUnit(guid)
        listen("UNIT_HEALTH", "UNIT_MAXHEALTH", "UNIT_AURA")
        A_Admin.SetWorldUnitHealth(guid, 200)
        same(events(), "UNIT_HEALTH target\nUNIT_HEALTH boss1\nUNIT_HEALTH nameplate1", "the boss")
        A_Admin.SetWorldUnitHealth("nameplate2", 60, 120)
        same(events(), "UNIT_HEALTH nameplate2\nUNIT_MAXHEALTH nameplate2", "the other one")
        same(UnitHealth("nameplate2") .. "/" .. UnitHealthMax("nameplate2"), "60/120")
        A_Admin.AddWorldUnitAura(other, { spell = 589, duration = 16 })
        same(events(), "UNIT_AURA nameplate2 {}", "an aura")

        local one = CreateFrame("Frame")
        one:RegisterUnitEvent("UNIT_HEALTH", "nameplate2")
        local seen = {}
        one:SetScript("OnEvent", function(_, _, unit) seen[#seen + 1] = unit end)
        A_Admin.SetWorldUnitHealth(guid, 100)
        A_Admin.SetWorldUnitHealth(other, 40)
        same(table.concat(seen, " "), "nameplate2", "RegisterUnitEvent for one nameplate")
    "#);
}

#[test]
fn enemies_attack_one_member_of_the_group() {
    run(r#"
        add({}); add({ hostile = false })
        SetCVar("nameplateShowFriendlyNpcs", "1")
        same(UnitThreatSituation("player", "nameplate1"), nil, "before the fight")
        listen("UNIT_THREAT_SITUATION_UPDATE", "UNIT_THREAT_LIST_UPDATE", "UNIT_TARGET")
        A_Admin.SetInCombat(true)
        same(events(), "UNIT_TARGET nameplate1\nUNIT_THREAT_LIST_UPDATE nameplate1\nUNIT_THREAT_SITUATION_UPDATE player")
        same(UnitThreatSituation("player", "nameplate1"), 3, "UnitThreatSituation")
        same(UnitThreatSituation("player"), 3, "UnitThreatSituation without a mob")
        same((UnitDetailedThreatSituation("player", "nameplate1")), true, "tanking")
        same(UnitThreatSituation("player", "nameplate2"), nil, "a friendly unit")
        same(UnitIsUnit("nameplate1target", "player"), true, "the target of the enemy")
        same(UnitExists("nameplate2target"), false, "the target of the friendly unit")
        A_Admin.SetInCombat(false)
        assert(events():find("UNIT_THREAT_SITUATION_UPDATE player", 1, true), "the threat ends")
        same(UnitThreatSituation("player"), nil, "after the fight")
    "#);
}

#[test]
fn a_cast_shows_on_every_token_and_ends_by_itself() {
    run(r#"
        local guid = add({})
        A_Admin.SetInCombat(true)
        A_Admin.TargetWorldUnit(guid)
        A_Admin.AdvanceTime(1)
        listen("UNIT_SPELLCAST_START", "UNIT_SPELLCAST_STOP", "UNIT_SPELLCAST_SUCCEEDED", "UNIT_SPELLCAST_INTERRUPTED",
            "UNIT_SPELLCAST_CHANNEL_START", "UNIT_SPELLCAST_CHANNEL_STOP")
        A_Admin.StartWorldUnitCast("nameplate1", 133, 2.5, false, false)
        local name, text, icon, start, finish, trade, cast, locked, spell, bar, delay = UnitCastingInfo("nameplate1")
        same(name, "Fireball"); same(text, "Fireball"); same(spell, 133); same(delay, 0)
        same(icon, C_Spell.GetSpellTexture(133), "the icon is a file ID")
        same(type(icon), "number", "type of the icon")
        same(finish - start, 2500, "length"); same(start, GetTime() * 1000, "start")
        same(trade, false); same(locked, true, "notInterruptible")
        same(events(), ("UNIT_SPELLCAST_START target %s 133 %d\nUNIT_SPELLCAST_START nameplate1 %s 133 %d")
            :format(cast, bar, cast, bar), "start")
        same(select(7, UnitCastingInfo("target")), cast, "cast of the target")
        same(UnitChannelInfo("target"), nil, "no channel")
        same(UnitCastingDuration("nameplate1"):GetTotalDuration(), 2.5, "duration object")
        A_Admin.AdvanceTime(2.4)
        same(events(), "", "during the cast")
        A_Admin.AdvanceTime(0.2)
        same(UnitCastingInfo("nameplate1"), nil, "after the cast")
        local ids = ("%s 133 %d"):format(cast, bar)
        same(events(), ("UNIT_SPELLCAST_STOP target %s\nUNIT_SPELLCAST_STOP nameplate1 %s\n"
            .. "UNIT_SPELLCAST_SUCCEEDED target %s\nUNIT_SPELLCAST_SUCCEEDED nameplate1 %s"):format(ids, ids, ids, ids), "end")
    "#);
}

#[test]
fn an_interrupted_cast_names_the_interrupter() {
    run(r#"
        add({})
        A_Admin.SetInCombat(true)
        listen("UNIT_SPELLCAST_STOP", "UNIT_SPELLCAST_SUCCEEDED", "UNIT_SPELLCAST_INTERRUPTED",
            "UNIT_SPELLCAST_CHANNEL_START", "UNIT_SPELLCAST_CHANNEL_STOP")
        A_Admin.StartWorldUnitCast("nameplate1", 133, 3)
        local cast, _, _, bar = select(7, UnitCastingInfo("nameplate1"))
        A_Admin.StopWorldUnitCast("nameplate1", UnitGUID("player"))
        same(events(), ("UNIT_SPELLCAST_INTERRUPTED nameplate1 %s 133 %s %d\nUNIT_SPELLCAST_STOP nameplate1 %s 133 %d")
            :format(cast, UnitGUID("player"), bar, cast, bar))

        A_Admin.StartWorldUnitCast("nameplate1", 5740, 4, true)
        local name, _, _, start, finish, _, locked, spell, empowered, stages, channel = UnitChannelInfo("nameplate1")
        same(name, "Rain of Fire"); same(finish - start, 4000); same(locked, false); same(spell, 5740)
        same(empowered, false); same(stages, 0)
        same(UnitCastingInfo("nameplate1"), nil, "a channel is no cast")
        assert(events():find("^UNIT_SPELLCAST_CHANNEL_START nameplate1 "))
        A_Admin.StopWorldUnitCast("nameplate1")
        assert(events():find("^UNIT_SPELLCAST_CHANNEL_STOP nameplate1 %S+ 5740 nil " .. channel .. "$"), "end of the channel")
        same(select(2, pcall(A_Admin.StartWorldUnitCast, "nameplate9", 133, 3)):match("no unit.*"),
            'no unit of the world is "nameplate9"')
    "#);
}

#[test]
fn enemies_cast_by_themselves_in_combat() {
    run(r#"
        A_Admin.SetWorldUnitCasts(true)
        add({}); add({})
        listen("UNIT_SPELLCAST_START", "UNIT_SPELLCAST_CHANNEL_START", "UNIT_SPELLCAST_SUCCEEDED", "UNIT_SPELLCAST_CHANNEL_STOP")
        A_Admin.AdvanceTime(5)
        same(events(), "", "out of combat")
        A_Admin.SetInCombat(true)
        for _ = 1, 300 do A_Admin.AdvanceTime(0.1) end
        local starts = select(2, events():gsub("_START nameplate[12] ", ""))
        assert(starts >= 3, "casts in 30 seconds: " .. starts)
        A_Admin.SetWorldUnitCasts(false)
        for _ = 1, 60 do A_Admin.AdvanceTime(0.1) end
        events()
        for _ = 1, 200 do A_Admin.AdvanceTime(0.1) end
        same(events(), "", "after they were told to stop")
    "#);
}

#[test]
fn a_dead_enemy_loses_its_cast_and_nameplate_and_comes_back() {
    run(r#"
        local guid = add({ health = 10, healthMax = 1000 })
        A_Admin.TargetWorldUnit(guid)
        A_Admin.SetInCombat(true)
        A_Admin.AdvanceTime(0.1)
        A_Admin.StartWorldUnitCast(guid, 133, 60)
        listen("UNIT_SPELLCAST_SUCCEEDED", "UNIT_SPELLCAST_STOP", "NAME_PLATE_UNIT_ADDED", "NAME_PLATE_UNIT_REMOVED")
        A_Admin.SetRotDamage(4)
        local seconds = 0
        while not UnitIsDead("target") and seconds < 30 do
            A_Admin.AdvanceTime(0.1)
            seconds = seconds + 0.1
        end
        same(UnitIsDead("target"), true, "the enemy dies")
        A_Admin.AdvanceTime(0.1)
        same(UnitExists("nameplate1"), false, "nameplate of the dead")
        local text = events()
        assert(text:find("UNIT_SPELLCAST_STOP nameplate1 .*NAME_PLATE_UNIT_REMOVED nameplate1$"), text)
        assert(not text:find("SUCCEEDED"), text)
        A_Admin.SetRotDamage(0)
        for _ = 1, 105 do A_Admin.AdvanceTime(0.1) end
        same(events(), "NAME_PLATE_UNIT_ADDED nameplate1", "it returns")
        same(UnitHealth("target"), 1000, "with full health")

        A_Admin.SetWorldUnitHealth("target", 0)
        for _ = 1, 150 do A_Admin.AdvanceTime(0.1) end
        same(UnitIsDead("target"), true, "a unit that a test kills stays dead")
    "#);
}

#[test]
fn a_boss_does_not_die_of_the_steady_damage() {
    run(r#"
        add({ token = "boss1", health = 30, healthMax = 1000 })
        A_Admin.SetInCombat(true)
        A_Admin.SetRotDamage(4)
        local least = 1000
        for _ = 1, 600 do
            A_Admin.AdvanceTime(0.1)
            least = math.min(least, UnitHealth("boss1"))
        end
        assert(least > 0, "the boss died")
        assert(UnitHealth("boss1") > 100, "the boss did not recover")
    "#);
}

#[test]
fn removing_the_target_clears_it() {
    run(r#"
        local guid = add({ token = "boss1" })
        A_Admin.SetInCombat(true)
        A_Admin.TargetWorldUnit(guid)
        FocusUnit("target")
        listen("PLAYER_TARGET_CHANGED", "PLAYER_FOCUS_CHANGED", "NAME_PLATE_UNIT_REMOVED")
        A_Admin.RemoveWorldUnit("boss1")
        same(events(), "NAME_PLATE_UNIT_REMOVED nameplate1\nPLAYER_TARGET_CHANGED\nPLAYER_FOCUS_CHANGED")
        for _, unit in ipairs({ "target", "focus", "boss1", "nameplate1" }) do same(UnitExists(unit), false, unit) end
        same(#A_Admin.GetWorldUnits(), 0, "units left")
    "#);
}

#[test]
fn targeting_goes_through_the_living_enemies() {
    run(r#"
        add({ name = "A" }); add({ name = "Dead", health = 0 }); add({ name = "B" }); add({ name = "Friend", hostile = false })
        local seen = {}
        for i = 1, 4 do
            TargetNearestEnemy()
            seen[i] = UnitName("target")
        end
        same(table.concat(seen, " "), "A B A B")
        ClearTarget()
        TargetUnit("B")
        same(UnitName("target"), "B", "by name")
    "#);
}

#[test]
fn auras_are_the_same_by_every_token_and_run_again() {
    run(r#"
        local guid = add({ token = "boss1" })
        A_Admin.SetInCombat(true)
        A_Admin.TargetWorldUnit(guid)
        A_Admin.AddWorldUnitAura(guid, { spell = 589, duration = 16 })
        A_Admin.AddWorldUnitAura(guid, { spell = 11426, duration = 60, helpful = true, dispel = "Magic" })
        for _, unit in ipairs({ "boss1", "nameplate1", "target" }) do
            local debuff = C_UnitAuras.GetAuraDataByIndex(unit, 1, "HARMFUL")
            same(debuff.name .. " " .. debuff.auraInstanceID, "Shadow Word: Pain 1", unit)
            same(debuff.isFromPlayerOrPlayerPet, true, unit)
            same(#C_UnitAuras.GetUnitAuras(unit, "HARMFUL|PLAYER"), 1, unit)
            local buff = C_UnitAuras.GetAuraDataByIndex(unit, 1, "HELPFUL")
            same(buff.dispelName .. " " .. tostring(buff.isStealable), "Magic true", unit)
            same(C_UnitAuras.GetAuraDataByAuraInstanceID(unit, 2).name, buff.name, unit)
            same(C_UnitAuras.GetAuraDataByIndex(unit, 2, "HARMFUL"), nil, unit)
        end
        local ends = C_UnitAuras.GetAuraDataByIndex("target", 1, "HARMFUL").expirationTime
        listen("UNIT_AURA")
        for _ = 1, 161 do A_Admin.AdvanceTime(0.1) end
        local again = C_UnitAuras.GetAuraDataByIndex("target", 1, "HARMFUL").expirationTime
        assert(again >= ends + 16, "the debuff was not cast again")
        same(events(), "UNIT_AURA target {}\nUNIT_AURA boss1 {}\nUNIT_AURA nameplate1 {}")
    "#);
}

/// Follows the client's answers for `nameplate1` in tests/conformance/client.
#[test]
fn addon_code_gets_secrets_of_a_nameplate_unit() {
    run(r#"
        add({ health = 300, healthMax = 400 })
        A_Admin.SetInCombat(true)
        local function is_secret(name)
            local ok, secret = addon(function() return issecretvalue((_G[name]("nameplate1"))) end)
            assert(ok, secret)
            return secret
        end
        for _, name in ipairs({ "UnitHealth", "UnitHealthMax", "UnitPower", "UnitPowerMax", "UnitGetTotalAbsorbs" }) do
            same(is_secret(name), true, name)
        end
        for _, name in ipairs({ "UnitLevel", "UnitClassification", "UnitIsDeadOrGhost", "UnitName", "UnitGUID" }) do
            same(is_secret(name), false, name)
        end
        local ok, message = addon(function() return C_UnitAuras.GetAuraDataByIndex("nameplate1", 1, "HARMFUL") end)
        same(ok, false, "auras in combat")
        assert(message:find("GetAuraDataByIndex(): Auras cannot be accessed when secret while tainted by 'TestAddon'", 1, true), message)
    "#);
}

#[test]
fn definitions_are_checked() {
    run(r#"
        local function message(...) return select(2, pcall(...)) end
        assert(message(A_Admin.AddWorldUnit):find("a table is required", 1, true))
        assert(message(A_Admin.AddWorldUnit, {}):find("the unit needs a name", 1, true))
        add({ guid = "Creature-0-0-0-0-1-0000000001" })
        assert(message(add, { guid = "Creature-0-0-0-0-1-0000000001" }):find("this GUID is there already", 1, true))
        assert(message(A_Admin.RemoveWorldUnit, "boss5"):find('no unit of the world is "boss5"', 1, true))
        for _, token in ipairs({ "boss6", "arena6", "boss0", "boss", "target" }) do
            assert(message(add, { token = token }):find("a token is boss1 to boss5 or arena1 to arena5", 1, true), token)
        end
        for i = 1, GetNumBossTokens() do
            add({ token = "boss" .. i })
            same(UnitExists("boss" .. i), true, "boss" .. i)
        end
        A_Admin.ClearWorldUnits()
        same(#A_Admin.GetWorldUnits(), 0)
    "#);
}

#[test]
fn a_unit_with_an_arena_token_is_an_opponent_of_the_match() {
    run(r#"
        local log, frame = {}, CreateFrame("Frame")
        frame:RegisterEvent("ARENA_OPPONENT_UPDATE")
        frame:RegisterEvent("ARENA_PREP_OPPONENT_SPECIALIZATIONS")
        frame:SetScript("OnEvent", function(_, event, unit, reason)
            if unit then
                log[#log + 1] = ("%s %s %s"):format(unit, reason, tostring(UnitExists(unit)))
                return
            end
            -- Blizzard's arena frames compare each of these specs with a number.
            for i = 1, GetNumArenaOpponentSpecs() do
                if type(GetArenaOpponentSpec(i)) ~= "number" then log[#log + 1] = "no spec " .. i end
            end
        end)
        for i = 1, 3 do
            add({ player = true, class = 8, spec = 62, level = 70 + i, token = "arena" .. i })
        end
        same(GetNumArenaOpponents(), 3); same(GetNumArenaOpponentSpecs(), 3)
        same(GetArenaOpponentSpec(3), 62); same(GetArenaOpponentSpec(4), nil)
        same(UnitLevel("arena2"), 72)
        A_Admin.RemoveWorldUnit("arena1")
        same(UnitExists("arena1"), false); same(GetArenaOpponentSpec(1), 0)
        same(GetNumArenaOpponentSpecs(), 3, "the others keep their tokens")
        A_Admin.ClearWorldUnits()
        same(GetNumArenaOpponents(), 0); same(GetArenaOpponentSpec(1), nil)
        same(table.concat(log, ", "), "arena1 seen true, arena2 seen true, arena3 seen true, "
            .. "arena1 cleared false, arena3 cleared false, arena2 cleared false")
    "#);
}

#[test]
fn a_guid_gives_the_name_and_class_of_the_creature_and_of_a_group_member() {
    run(r#"
        A_Admin.SetPartySize(2)
        local guid, member = add({ class = 8 }), UnitGUID("party1")
        local name, realm = UnitNameFromGUID(guid)
        same(name, "Training Creature"); same(realm, "", "the realm of a creature")
        same(select(2, UnitClassFromGUID(guid)), "MAGE")
        same((UnitNameFromGUID(member)), UnitName("party1"))
        same(select(2, UnitClassFromGUID(member)), (select(2, UnitClass("party1"))))
    "#);
}
