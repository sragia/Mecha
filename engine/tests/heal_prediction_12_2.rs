//! `UnitHealPredictionCalculator` of the 12.2 client: limits, overflow and secret values.
#![cfg(feature = "retail-12-2-0")]

use wow_ui_sim::lua_api::WowLuaEnv;

fn run(script: &str) {
    let env = WowLuaEnv::new().expect("create Lua environment");
    env.eval::<()>(script).expect("heal prediction");
}

#[test]
fn every_limit_reports_what_does_not_fit() {
    run(r##"
        local c = CreateUnitHealPredictionCalculator()
        -- Limits without overhealing; the default overflow of 12.2 is 1.05 (conformance covers it).
        c:SetIncomingHealOverflowPercent(1)
        c:SetPredictedValues({ health = 60, healthMax = 100, totalIncomingHeals = 65, totalIncomingHealsFromHealer = 20,
            totalDamageAbsorbs = 70, totalHealAbsorbs = 10, totalModifiedMaxHealthPercent = 0.25 })
        local function check(name, ...)
            local got = { c[name](c) }
            assert(#got == select("#", ...), name)
            for i, value in ipairs(got) do
                local want = select(i, ...)
                -- 12.2 computes the percentages in float32.
                local same = value == want
                    or type(want) == "number" and math.abs(value - want) < 1e-6
                assert(same, ("%s: result %d is %s, not %s"):format(name, i, tostring(value), tostring(want)))
            end
        end
        -- Ten points of healing go into the heal absorbs; 40 health are missing.
        check("GetIncomingHeals", 40, 20, 20, true, 15)
        check("GetHealAbsorbs", 0, false, 0)
        check("GetDamageAbsorbs", 0, true, 70)
        c:SetDamageAbsorbClampMode(Enum.UnitDamageAbsorbClampMode.MissingHealthWithoutIncomingHeals)
        check("GetDamageAbsorbs", 40, true, 30)
        c:SetDamageAbsorbClampMode(Enum.UnitDamageAbsorbClampMode.MaximumHealth)
        check("GetDamageAbsorbs", 70, false, 0)
        c:SetHealAbsorbMode(Enum.UnitHealAbsorbMode.Total)
        check("GetIncomingHeals", 40, 20, 20, true, 25)
        check("GetHealAbsorbs", 10, false, 0)

        c:SetToDefaults()
        assert(c:GetHealAbsorbMode() == 0 and c:GetCurrentHealth() == 0)
        c:SetPredictedValues({ health = 60, healthMax = 100, totalDamageAbsorbs = 70, totalModifiedMaxHealthPercent = 0.25 })
        c:SetMaximumHealthMode(Enum.UnitMaximumHealthMode.WithAbsorbs)
        check("GetMaximumHealth", 170)
        c:SetMaximumHealthMode(Enum.UnitMaximumHealthMode.ExpandToFitAbsorbs)
        check("GetMaximumHealth", 130)
        check("GetEffectiveHealth", 130)
        check("GetEffectiveHealthPercent", 1.3)
        check("GetTotalModifiedMaxHealthPercent", 0.25)
    "##);
}

#[test]
fn a_calculator_with_unit_values_is_secret_for_addons() {
    run(r#"
        local Caps = Enum.SecretCapability
        local number = bit.bor(Caps.Scalar, Caps.Format)
        local c = CreateUnitHealPredictionCalculator()
        assert(not c:HasSecretValues())
        UnitGetDetailedHealPrediction("player", nil, c)
        assert(c:HasSecretValues() and c:GetCurrentHealth() == UnitHealth("player"))
        local function addon()
            local health = c:GetCurrentHealth()
            assert(hasallsecretcaps(health, number) and not hasanysecretcaps(health, Caps.Color))
            local amount, clamped, overflow = c:GetDamageAbsorbs()
            assert(hasallsecretcaps(amount, number) and hasallsecretcaps(overflow, number))
            assert(hasallsecretcaps(clamped, Caps.Toggle))
            CreateFrame("Frame"):SetAlphaFromBoolean(clamped, 1, 0)
            local values = c:GetPredictedValues()
            assert(not issecretvalue(values) and hasallsecretcaps(values.healthMax, number))
            assert(not issecretvalue(c:GetMaximumHealthMode()))
            assert(not pcall(function() return health > 0 end))
            c:Reset()
            assert(c:HasSecretValues() and issecretvalue(c:GetCurrentHealth()))
            c:SetToDefaults()
            assert(not c:HasSecretValues() and c:GetCurrentHealth() == 0)
        end
        debug.setobjecttaint(addon, "TestAddon")
        addon()
    "#);
}

#[test]
fn only_secure_code_may_store_secret_values() {
    run(r#"
        local c = CreateUnitHealPredictionCalculator()
        local values = { health = secretwrap(6), healthMax = 10 }
        local function addon() c:SetPredictedValues(values) end
        debug.setobjecttaint(addon, "TestAddon")
        local ok, message = pcall(addon)
        assert(not ok and message:find("only allowed during untainted execution", 1, true), message)
        assert(not c:HasSecretValues() and c:GetMaximumHealth() == 0)
        c:SetPredictedValues(values)
        assert(c:HasSecretValues() and c:GetMissingHealth() == 4)
        c:SetPredictedValues({ health = 6, healthMax = 10 })
        assert(c:HasSecretValues())
    "#);
}
