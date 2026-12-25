//! Costs, gains and regeneration of the player's power on 12.2: `docs/specs/player-power.md`.
#![cfg(feature = "retail-12-2-0")]

use wow_ui_sim::lua_api::WowLuaEnv;

/// The example character is a Protection paladin; without talents Crusader Strike stays.
fn env() -> WowLuaEnv {
    let env = WowLuaEnv::new().unwrap();
    env.exec(
        r#"
        A_Admin.SetManualClock(100)
        A_Admin.ResetTalents()
        HOLY = Enum.PowerType.HolyPower
        A_Admin.SetTarget("Boss", 63, 1, true)
        order = {}
        local frame = CreateFrame("Frame")
        for _, event in ipairs({ "UNIT_POWER_FREQUENT", "UNIT_POWER_UPDATE" }) do
            frame:RegisterUnitEvent(event, "player")
        end
        frame:RegisterEvent("ACTION_USABLE_CHANGED")
        frame:SetScript("OnEvent", function(_, event, unit, token)
            order[#order + 1] = event == "ACTION_USABLE_CHANGED" and event or event .. " " .. token
            changes = event == "ACTION_USABLE_CHANGED" and unit or changes
        end)
        function heard()
            local text = table.concat(order, ", ")
            order = {}
            return text
        end
        "#,
    )
    .unwrap();
    wait(&env, 0.01);
    env.exec("heard()").unwrap();
    env
}

fn wait(env: &WowLuaEnv, seconds: f64) {
    env.exec(&format!("A_Admin.AdvanceTime({seconds})"))
        .unwrap();
}

/// Judgment generates one Holy Power, which only its description says.
#[test]
fn a_cast_takes_its_cost_and_gives_what_it_generates() {
    let env = env();
    env.exec(
        r#"
        assert(UnitPower("player", HOLY) == 0)
        CastSpellByID(275779)
        assert(UnitPower("player", HOLY) == 1, UnitPower("player", HOLY))
        local events = heard()
        assert(events:find("UNIT_POWER_FREQUENT HOLY_POWER") and events:find("UNIT_POWER_UPDATE HOLY_POWER"), events)
        A_Admin.ClearSpellCooldowns()
        A_Admin.SetPlayerPower(5, 5, HOLY)
        CastSpellByID(85673)
        assert(UnitPower("player", HOLY) == 2, UnitPower("player", HOLY))
        "#,
    )
    .unwrap();
}

#[test]
fn a_spell_without_its_power_is_refused_and_its_button_told() {
    let env = env();
    env.exec(
        r#"
        slot = nil
        for index = 1, 120 do
            local kind, id = GetActionInfo(index)
            if kind == "spell" and id == 53600 then slot = index end
        end
        assert(slot, "Shield of the Righteous is on the bar")
        local IsUsableAction = C_ActionBar.IsUsableAction
        local usable, noMana = IsUsableAction(slot)
        assert(not usable and noMana)
        CastSpellByID(53600)
        assert(UnitPower("player", HOLY) == 0)
        A_Admin.GiveSpellCost(53600)
        assert(UnitPower("player", HOLY) == 3)
        assert(IsUsableAction(slot))
        "#,
    )
    .unwrap();
    wait(&env, 0.01);
    env.exec(
        r#"
        assert(heard():find("ACTION_USABLE_CHANGED"))
        local told
        for _, change in ipairs(changes) do
            if change.slot == slot then told = change end
        end
        assert(told and told.usable and not told.noMana)
        "#,
    )
    .unwrap();
}

#[test]
fn holy_power_fades_out_of_combat_and_stays_in_combat() {
    let env = env();
    env.exec("A_Admin.SetPlayerPower(2, 5, HOLY)").unwrap();
    let points = |seconds: f64| -> i32 {
        wait(&env, seconds);
        env.eval("return UnitPower('player', HOLY)").unwrap()
    };
    // Ten seconds without a change, then a point every ten seconds.
    points(0.1);
    assert_eq!(points(9.5), 2);
    points(1.0);
    assert_eq!(points(10.0), 1);
    assert_eq!(points(10.0), 0);

    env.exec("A_Admin.SetPlayerPower(2, 5, HOLY); A_Admin.SetInCombat(true)")
        .unwrap();
    points(0.1);
    points(30.0);
    assert_eq!(points(30.0), 2);
}

#[test]
fn energy_recharges_and_is_announced() {
    let env = env();
    env.exec(
        r#"
        ENERGY = Enum.PowerType.Energy
        A_Admin.SetPlayerPower(40, 100, ENERGY)
        "#,
    )
    .unwrap();
    wait(&env, 0.01);
    env.exec("heard()").unwrap();
    wait(&env, 1.0);
    env.exec(
        r#"
        local rate = GetPowerRegenForPowerType(ENERGY)
        assert(rate >= 10, rate)
        local energy = UnitPower("player", ENERGY)
        assert(energy >= 50 and energy <= 41 + rate, energy)
        assert(heard():find("UNIT_POWER_FREQUENT ENERGY"))
        "#,
    )
    .unwrap();
    wait(&env, 10.0);
    env.exec("assert(UnitPower('player', ENERGY) == 100)")
        .unwrap();
}

/// The interface reads the amounts of the start by itself.
#[test]
fn a_full_power_sends_no_events() {
    let env = env();
    wait(&env, 5.0);
    env.exec("local events = heard() assert(events == '', events)")
        .unwrap();
}
