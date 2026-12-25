//! Functions of 12.2 whose answers come from the state of the simulator: the kind of a unit,
//! dispel types, skill lines, the camera, races and the time played.
#![cfg(feature = "retail-12-2-0")]

use crate::common::test_addon::check;
use wow_ui_sim::lua_api::WowLuaEnv;
use wow_ui_sim::startup::apply_delay_with_tick;

fn environment() -> WowLuaEnv {
    WowLuaEnv::new().expect("create Lua environment")
}

/// The numbers and colours of <https://warcraft.wiki.gg/wiki/API_UnitSelectionColor>.
#[test]
fn a_unit_is_marked_by_what_it_is_to_the_player() {
    check(
        &environment(),
        r#"
        local function mark(unit, extended)
            local r, g, b, a = UnitSelectionColor(unit, extended)
            local hex = ("%02X%02X%02X"):format(r * 255 + 0.5, g * 255 + 0.5, b * 255 + 0.5)
            assert(a == 1)
            return UnitSelectionType(unit, extended) .. " " .. hex
        end
        A_Admin.SetPartySize(2)
        expect("4 0000FF", mark("player"))
        expect("4 0000FF", mark("party1"))
        expect("6 AAAAFF", mark("party1", true))
        expect("4 0000FF", mark("boss3"))
        expect("5 6060FF", mark("boss3", true))

        A_Admin.SetTarget("Friend", 60, 1, false)
        expect("4 0000FF", mark("target"))
        expect("5 6060FF", mark("target", true))
        A_Admin.SetTarget("Boss", 63, 1, true)
        expect("0 FF0000", mark("target"))
        A_Admin.SetTargetHealth(0, 100)
        expect("0 FF0000", mark("target"))
        expect("9 808080", mark("target", true))
        "#,
    );
}

#[test]
fn a_creature_can_belong_to_other_players() {
    check(
        &environment(),
        r#"
        local events = {}
        local frame = CreateFrame("Frame")
        frame:RegisterEvent("UNIT_FACTION")
        frame:SetScript("OnEvent", function(_, _, unit) table.insert(events, unit) end)
        assert(not pcall(A_Admin.SetUnitTapDenied, "target", true))
        A_Admin.SetTarget("Boar", 60, 1, true)
        assert(UnitIsTapDenied("target") == false)
        A_Admin.SetUnitTapDenied("target", true)
        A_Admin.SetUnitTapDenied("target", true)
        assert(UnitIsTapDenied("target") == true)
        assert(UnitIsTapDenied("player") == false and UnitIsTapDenied("focus") == false)
        A_Admin.SetUnitTapDenied("target", false)
        assert(UnitIsTapDenied("target") == false)
        expect("target,target", table.concat(events, ","))

        A_Admin.SetUnitTapDenied("target", true)
        A_Admin.SetTarget("Another boar", 60, 1, true)
        assert(UnitIsTapDenied("target") == false)
        "#,
    );
}

#[test]
fn a_creature_can_be_a_battle_pet() {
    check(
        &environment(),
        r#"
        local function pet(unit)
            return join(UnitIsBattlePet(unit), UnitIsWildBattlePet(unit), UnitIsBattlePetCompanion(unit), UnitBattlePetLevel(unit))
        end
        A_Admin.SetTarget("Rat", 7, 1, true)
        expect("false false false nil", pet("target"))
        A_Admin.SetTargetType("normal", "Wild Pet")
        expect("true true false 7", pet("target"))
        A_Admin.SetTargetType("normal", "Non-combat Pet")
        expect("true false true 7", pet("target"))
        expect("false false false nil", pet("player"))
        "#,
    );
}

/// `SpellDispelType.db2`: Shadow Word: Pain, Agony, Rupture and Earth Shock.
#[test]
fn spells_have_a_dispel_type() {
    check(
        &environment(),
        r#"
        local wanted = { [589] = 1, [980] = 2, [1943] = 11 }
        for spell, kind in pairs(wanted) do
            expect(tostring(kind), C_Spell.GetSpellDispelType(spell))
        end
        assert(C_Spell.GetSpellDispelType(8042) == nil)
        expect("Magic Magic", join(C_Spell.GetSpellDispelTypeInfo(1)))
        expect("Bleed Bleed", join(C_Spell.GetSpellDispelTypeInfo(11)))
        expect("- NONE - ", join(C_Spell.GetSpellDispelTypeInfo(0)))
        "#,
    );
}

#[test]
fn skill_lines_are_listed_below_their_headers() {
    check(
        &environment(),
        r#"
        A_Admin.SetSkillLines({
            { skillID = 900, name = "Skills", isHeader = true },
            { skillID = 901, name = "Fishing", rank = 5, maxRank = 300, parentSkillLineID = 900 },
        })
        local count = C_SkillInfo.GetNumSkillLines()
        local info = C_SkillInfo.GetSkillLineInfo(2)
        expect("Fishing 5 300 false", join(info.name, info.rank, info.maxRank, info.isHeader))
        C_SkillInfo.CollapseSkillHeader(1)
        expect(tostring(count - 1), C_SkillInfo.GetNumSkillLines())
        assert(C_SkillInfo.GetSkillLineInfo(1).isCollapsed)
        C_SkillInfo.ExpandSkillHeader(1)
        expect(tostring(count), C_SkillInfo.GetNumSkillLines())
        assert(C_SkillInfo.GetSkillLineInfo(count + 1) == nil)
        "#,
    );
}

/// The camera moves with `cameraZoomSpeed`, 20 yards a second, up to 28.5 yards.
#[test]
fn the_camera_moves_to_its_new_distance() {
    let env = environment();
    env.state().borrow_mut().start_session_clock(false);
    let distance = || -> f64 { env.eval("return GetCameraZoom()").expect("distance") };
    let wait = |milliseconds| apply_delay_with_tick(&env, Some(milliseconds));
    let near = |got: f64, wanted: f64| {
        assert!((got - wanted).abs() < 0.6, "{got}, not {wanted}");
    };
    near(distance(), 5.55);
    check(&env, "CameraZoomOut(10)");
    near(distance(), 5.55);
    wait(250);
    near(distance(), 10.55);
    wait(1_000);
    near(distance(), 15.55);
    check(&env, "CameraZoomOut(50)");
    wait(2_000);
    near(distance(), 28.5);
    check(&env, "CameraZoomIn(50)");
    wait(2_000);
    near(distance(), 0.0);
}

#[test]
fn a_race_has_the_number_of_the_client() {
    check(
        &environment(),
        r#"
        for id, wanted in pairs({
            [5] = "Undead Scourge",
            [9] = "Goblin Goblin",
            [10] = "Blood Elf BloodElf",
            [22] = "Worgen Worgen",
            [36] = "Mag'har Orc MagharOrc",
            [84] = "Earthen EarthenDwarf",
        }) do
            local info = C_CreatureInfo.GetRaceInfo(id)
            expect(wanted, join(info.raceName, info.clientFileString))
            expect(tostring(id), info.raceID)
        end
        assert(C_CreatureInfo.GetRaceInfo(9999) == nil)
        for index = 0, 14 do
            A_Admin.SetPlayerRace(index)
            local name, file, id = UnitRace("player")
            local info = C_CreatureInfo.GetRaceInfo(id)
            expect(join(name, file), join(info.raceName, info.clientFileString))
        end
        "#,
    );
}

#[test]
fn the_server_answers_later_how_long_the_character_was_played() {
    let env = environment();
    check(
        &env,
        r#"
        local frame = CreateFrame("Frame")
        frame:RegisterEvent("TIME_PLAYED_MSG")
        frame:SetScript("OnEvent", function(_, _, total, level) Played = join(total, level) end)
        A_Admin.SetTimePlayed(7200, 60)
        RequestTimePlayed()
        assert(Played == nil)
        "#,
    );
    env.process_timers().expect("run timers");
    check(&env, "expect('7200 60', Played)");
}

#[test]
fn a_group_of_the_dungeon_finder_has_its_restrictions() {
    let env = environment();
    check(&env, "assert(HasLFGRestrictions() == false)");
    env.state().borrow_mut().is_party_lfg = true;
    check(
        &env,
        "assert(IsPartyLFG() == true and HasLFGRestrictions() == true)",
    );
}
