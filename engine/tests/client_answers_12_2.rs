//! What the functions of the 12.2 client answer when there is nothing to answer about:
//! units that do not exist, data that the simulator lacks, fields that its models lack.
#![cfg(feature = "retail-12-2-0")]

use wow_ui_sim::lua_api::WowLuaEnv;

/// `addon(f, ...)` runs `f` as addon code; `unmodelled(name)` tells whether a call was recorded.
const PRELUDE: &str = r#"
    local function addon(f, ...)
        debug.setobjecttaint(f, "TestAddon")
        return f(...)
    end
    local function unmodelled(name)
        return A_Admin.GetUnmodelledCalls()[name] ~= nil
    end
"#;

fn environment() -> WowLuaEnv {
    WowLuaEnv::new().expect("create Lua environment")
}

fn check(env: &WowLuaEnv, script: &str) {
    env.eval::<()>(&format!("{PRELUDE}{script}"))
        .expect("client behaviour");
}

fn load(env: &WowLuaEnv, files: &[(&str, &str)]) {
    let addon = tempfile::tempdir().unwrap();
    let toc = addon.path().join("Answers.toc");
    let mut list = "## Title: Answers\n".to_owned();
    for (name, content) in files {
        std::fs::write(addon.path().join(name), content).unwrap();
        // The client finds the bindings by the name of the file.
        if *name != "Bindings.xml" {
            list.push_str(&format!("{name}\n"));
        }
    }
    std::fs::write(&toc, list).unwrap();
    let result = wow_ui_sim::loader::load_addon(&env.loader_env(), &toc).expect("load the addon");
    assert!(result.warnings.is_empty(), "{:?}", result.warnings);
}

#[test]
fn a_unit_that_does_not_exist_has_no_name_and_no_relations() {
    check(
        &environment(),
        r#"
        for _, unit in ipairs({ "nosuchunit", "party4", "arena1", "boss1" }) do
            assert(not UnitExists(unit), unit)
            assert(select('#', UnitName(unit)) == 2 and UnitName(unit) == nil, unit)
            assert(UnitClass(unit) == nil and UnitGUID(unit) == nil, unit)
            for _, relation in ipairs({ UnitIsFriend, UnitIsEnemy, UnitCanAttack, UnitCanAssist }) do
                assert(not relation("player", unit) and not relation(unit, "player"), unit)
            end
            assert(UnitReaction("player", unit) == nil, unit)
        end
        "#,
    );
}

#[test]
fn a_relation_looks_at_both_units() {
    check(
        &environment(),
        r#"
        assert(UnitIsFriend("player", "player") and not UnitCanAttack("player", "player"))
        if UnitExists("target") then
            assert(UnitIsFriend("target", "player") == UnitIsFriend("player", "target"))
            assert(UnitCanAttack("target", "player") == UnitCanAttack("player", "target"))
            assert(UnitIsFriend("target", "target") and not UnitIsEnemy("target", "target"))
        end
        "#,
    );
}

#[test]
fn the_name_of_the_player_stands_for_the_player() {
    check(
        &environment(),
        r#"
        local name = UnitName("player")
        assert(UnitExists(name) and UnitIsUnit(name, "player"))
        assert(UnitGUID(name) == UnitGUID("player") and UnitGUID(name:lower()) == UnitGUID("player"))
        assert(not UnitExists(name .. "x"))
        "#,
    );
}

#[test]
fn an_addon_adds_its_header_and_commands_to_the_key_bindings() {
    let env = environment();
    load(
        &env,
        &[
            ("Answers.lua", "BINDING_HEADER_ANSWERS = 'Answers'"),
            (
                "Bindings.xml",
                r#"<Bindings>
                    <Binding name="ANSWERS_OPEN" header="ANSWERS" category="ADDONS">AnswersOpen()</Binding>
                    <Binding name="ANSWERS_CLOSE" category="ADDONS">AnswersClose()</Binding>
                </Bindings>"#,
            ),
        ],
    );
    check(
        &env,
        r#"
        local rows = {}
        for index = 1, GetNumBindings() do
            local action, category = GetBinding(index)
            if category == "ADDONS" then table.insert(rows, action) end
        end
        assert(table.concat(rows, " ") == "HEADER_ANSWERS ANSWERS_OPEN ANSWERS_CLOSE", table.concat(rows, " "))
        "#,
    );
}

#[test]
fn models_of_xml_have_the_methods_of_their_type() {
    let env = environment();
    load(
        &env,
        &[(
            "Answers.xml",
            r#"<Ui><DressUpModel name="AnswersModel" parent="UIParent"/></Ui>"#,
        )],
    );
    check(
        &env,
        r#"
        assert(AnswersModel:GetObjectType() == "DressUpModel")
        AnswersModel:SetAutoDress(true)
        AnswersModel:Undress()
        "#,
    );
}

#[test]
fn escape_asks_for_a_spectated_match_without_an_error() {
    check(
        &environment(),
        "assert(C_SpectatingUI.IsSpectating() == false)",
    );
}

#[test]
fn missing_results_have_the_documented_default_and_are_recorded() {
    check(
        &environment(),
        r#"
        local info
        for index = 1, C_QuestLog.GetNumQuestLogEntries() do
            info = C_QuestLog.GetInfo(index)
            if not info.isHeader then break end
        end
        assert(info.isInternalOnly == false and info.useMinimalHeader == false)
        assert(info.questClassification ~= Enum.QuestClassification.Important)
        local found
        for name in pairs(A_Admin.GetUnmodelledCalls()) do
            found = found or name:match("^C_QuestLog.GetInfo: (.*)$")
        end
        assert(found and found:find("isInternalOnly", 1, true), found or "not recorded")
        "#,
    );
}

#[test]
fn only_an_alternate_power_has_a_color() {
    check(
        &environment(),
        r#"
        local _, token, r, g, b = addon(function() return UnitPowerType("player") end)
        assert(type(token) == "string" and r == nil and g == nil and b == nil)
        assert(not unmodelled("UnitPowerType: rgbX, rgbY, rgbZ"))
        "#,
    );
}

#[test]
fn nothing_is_an_empty_answer_where_the_documentation_has_no_nil() {
    check(
        &environment(),
        r#"
        local charges = addon(function() return C_ActionBar.GetActionCharges(120) end)
        assert(charges.maxCharges == 0 and charges.currentCharges == 0 and charges.isActive == false)
        assert(addon(function() return C_Spell.GetTargetSpellID() end) == 0)
        assert(not unmodelled("C_ActionBar.GetActionCharges: chargeInfo"))
        assert(not unmodelled("C_Spell.GetTargetSpellID: spellID"))
        "#,
    );
}

#[test]
fn a_function_without_data_answers_with_its_default() {
    check(
        &environment(),
        r#"
        assert(C_PlayerInfo.ShouldDisplaySurname() == false)
        assert(unmodelled("C_PlayerInfo.ShouldDisplaySurname"))
        assert(C_QuestLog.GetQuestDifficultyLevel(1) == 0)
        assert(C_TransmogOutfitInfo.IsTransmogEnabled() and C_LFGInfo.IsLFREnabled())
        "#,
    );
}

#[test]
fn addon_code_can_read_the_damage_meter_in_combat() {
    check(
        &environment(),
        r#"
        A_Admin.SetInCombat(true)
        local session = addon(function() return C_DamageMeter.GetCombatSessionFromType(0, 0) end)
        assert(type(session) == "table" and #session.combatSources == 0)
        assert(issecretvalue(session.totalAmount))
        "#,
    );
}

#[test]
fn dungeon_scores_have_the_colors_of_the_season() {
    check(
        &environment(),
        r#"
        local function expect(hex, color)
            local text = ("%02x%02x%02x"):format(color.r * 255 + 0.5, color.g * 255 + 0.5, color.b * 255 + 0.5)
            assert(text == hex, text .. ", not " .. hex)
        end
        expect("ff8000", C_ChallengeMode.GetDungeonScoreRarityColor(2300))
        expect("ffffff", C_ChallengeMode.GetDungeonScoreRarityColor(100))
        expect("a335ee", C_ChallengeMode.GetKeystoneLevelRarityColor(12))
        expect("0070dd", C_ChallengeMode.GetSpecificDungeonOverallScoreRarityColor(200))
        "#,
    );
}

#[test]
fn files_are_numbers_where_the_documentation_says_so() {
    check(
        &environment(),
        r#"
        local slots = 0
        for slot = 1, 120 do
            if C_ActionBar.HasAction(slot) then
                local texture = C_ActionBar.GetActionTexture(slot)
                if texture then
                    slots = slots + 1
                    assert(type(texture) == "number", slot .. ": " .. tostring(texture))
                end
            end
        end
        assert(slots > 0)
        "#,
    );
}

#[test]
fn talent_configurations_without_a_specialization_are_those_of_the_active_one() {
    check(
        &environment(),
        r#"
        local spec = C_SpecializationInfo.GetSpecializationInfo(C_SpecializationInfo.GetSpecialization())
        local all, own = C_ClassTalents.GetConfigIDsBySpecID(nil), C_ClassTalents.GetConfigIDsBySpecID(spec)
        assert(#own > 0 and table.concat(all, ",") == table.concat(own, ","))
        "#,
    );
}

#[test]
fn an_event_that_the_client_no_longer_has_cannot_be_registered() {
    check(
        &environment(),
        r#"
        local frame = CreateFrame("Frame")
        for _, event in ipairs({ "UNIT_HEALTH_FREQUENT", "TRADE_SKILL_UPDATE", "GLYPH_ADDED", "NO_SUCH_EVENT" }) do
            local ok, message = pcall(frame.RegisterEvent, frame, event)
            local expected = 'Attempt to register unknown event "' .. event .. '"'
            assert(not ok and message:find(expected, 1, true), message)
            assert(not C_EventUtils.IsEventValid(event), event)
        end
        assert(frame:RegisterEvent("UNIT_HEALTH") and C_EventUtils.IsEventValid("UNIT_HEALTH"))
        "#,
    );
}

#[test]
fn an_event_for_callbacks_only_can_be_unregistered() {
    check(
        &environment(),
        r#"
        local frame = CreateFrame("Frame")
        assert(not pcall(frame.RegisterEvent, frame, "MINIMAP_PING"))
        assert(not C_EventUtils.IsEventValid("MINIMAP_PING"))
        assert(frame:UnregisterEvent("MINIMAP_PING") == false)
        assert(not pcall(frame.UnregisterEvent, frame, "NO_SUCH_EVENT"))
        "#,
    );
}

#[test]
fn positions_are_hidden_in_dungeons_raids_battlegrounds_and_arenas() {
    let env = environment();
    check(
        &env,
        r#"
        assert(type(UnitPosition("player")) == "number")
        assert(GetTitleName(100000) == nil)
        "#,
    );
    for kind in ["party", "raid", "pvp", "arena", "scenario"] {
        {
            let mut state = env.state().borrow_mut();
            state.world.in_instance = true;
            state.world.instance_type = kind.to_owned();
            state.world.instance_id = 2552;
        }
        let (x, map): (Option<f64>, f64) = env
            .eval("local x, _, _, map = UnitPosition('player') return x, map")
            .unwrap();
        assert_eq!(x.is_none(), kind != "scenario", "{kind}");
        assert!(kind == "scenario" || map == 2552.0, "{kind}");
    }
}
