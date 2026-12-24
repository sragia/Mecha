//! Functions that the 12.2 client has and Blizzard's documentation does not mention.
#![cfg(feature = "retail-12-2-0")]

use wow_ui_sim::lua_api::WowLuaEnv;

fn run(script: &str) {
    let env = WowLuaEnv::new().expect("create Lua environment");
    env.eval::<()>(script).expect("client behaviour");
}

#[test]
fn a_function_without_a_model_reports_its_use() {
    run(r##"
        assert(A_Admin.GetUnmodelledCalls().AcknowledgeSurvey == nil)
        assert(select("#", AcknowledgeSurvey()) == 0)
        assert(A_Admin.GetUnmodelledCalls().AcknowledgeSurvey.count == 1)
    "##);
}

/// Addons loop up to `GetNumThings()` and pass `IsThing()` on to setters.
#[test]
fn a_function_without_a_model_answers_with_the_type_its_name_promises() {
    run(r#"
        assert(GetNumCompanions("CRITTER") == 0)
        assert(IsBNLogin() == false)
        assert(A_Admin.GetUnmodelledCalls().IsBNLogin.count == 1)
    "#);
}

#[test]
fn removemulti_returns_what_it_removes() {
    run(r##"
        local list = { "a", "b", "c", "d", "e" }
        local first, second = table.removemulti(list, 2, 2)
        assert(first == "b" and second == "c" and table.concat(list) == "ade")
        assert(table.removemulti(list) == "e" and table.concat(list) == "ad")
        assert(select("#", table.removemulti(list, 1, 0)) == 0 and #list == 2)
        assert(not pcall(table.removemulti, list, 2, 2) and #list == 2)
        assert(select("#", table.removemulti({}, 4, 4)) == 0)
    "##);
}

#[test]
fn a_macro_shows_the_spell_of_its_present_conditions() {
    run(r##"
        local fireball, frostbolt = 133, 116
        local function shows(body, spell)
            local index = CreateMacro("Probe", "INV_MISC_QUESTIONMARK", body)
            local shown = GetMacroSpell(index)
            DeleteMacro(index)
            assert(shown == spell, ("%s: %s"):format(body, tostring(shown)))
        end
        shows("/cast Fireball", fireball)
        shows("#showtooltip Frostbolt\n/cast Fireball", frostbolt)
        shows("#showtooltip\n/cast [combat] Frostbolt; Fireball", fireball)
        shows("/castsequence reset=target Frostbolt, Fireball", frostbolt)
        shows("/say Fireball", nil)
        A_Admin.SetInCombat(true)
        shows("/cast [combat] Frostbolt; Fireball", frostbolt)
    "##);
}
