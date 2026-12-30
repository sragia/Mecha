//! Secret times and values stay secret in what shows them: the texture of a bar and the duration
//! objects that addon code gets.
#![cfg(feature = "retail-12-2-0")]

use wow_ui_sim::lua_api::WowLuaEnv;

const PRELUDE: &str = r#"
    A_Admin.SetManualClock(0)
    local SCALAR = Enum.SecretCapability.Scalar
    local function same(actual, expected, what)
        if actual ~= expected then
            error(("%s: expected %s, got %s"):format(what or "value", tostring(expected), tostring(actual)), 2)
        end
    end
    -- As addon code: whether all results are secret, or none.
    local function secret(f, ...)
        local args = { ... }
        local function addon()
            local results = { pcall(f, unpack(args)) }
            if not results[1] then error(results[2], 0) end
            local first = issecretvalue(results[2])
            for i = 2, #results do
                if issecretvalue(results[i]) ~= first then return "mixed" end
            end
            return first
        end
        debug.setobjecttaint(addon, "TestAddon")
        return addon()
    end
    local function as_addon(f)
        debug.setobjecttaint(f, "TestAddon")
        return f()
    end
    local function new_bar()
        local bar = CreateFrame("StatusBar", nil, UIParent)
        bar:SetPoint("CENTER"); bar:SetSize(100, 10)
        bar:SetStatusBarTexture("Interface\\Buttons\\WHITE8X8")
        bar:SetMinMaxValues(0, 10); bar:SetValue(5)
        return bar, bar:GetStatusBarTexture()
    end
    local GEOMETRY = { "GetWidth", "GetHeight", "GetSize", "GetLeft", "GetRight", "GetRect", "GetCenter" }
    local function geometry(region, expected, what)
        for _, method in ipairs(GEOMETRY) do
            same(secret(region[method], region), expected, what .. ": " .. method)
        end
    end
"#;

fn run(script: &str) {
    let env = WowLuaEnv::new().expect("create Lua environment");
    env.set_logged_in(true);
    env.eval::<()>(&format!("{PRELUDE}{script}"))
        .expect("secret bars and durations");
}

#[test]
fn the_texture_of_a_bar_with_a_secret_value_has_a_secret_size_and_place() {
    run(r#"
        local bar, fill = new_bar()
        local spark = bar:CreateTexture()
        spark:SetSize(4, 10); spark:SetPoint("CENTER", fill, "RIGHT")
        geometry(fill, false, "before"); same(secret(fill.GetTexCoord, fill), false, "coordinates before")
        as_addon(function() bar:SetValue(secretwrapwithcaps(SCALAR, 2)) end)
        geometry(fill, true, "the fill"); same(secret(fill.GetTexCoord, fill), true, "coordinates")
        for _, method in ipairs({ "GetLeft", "GetRect", "GetCenter" }) do
            same(secret(spark[method], spark), true, "what is anchored to the fill: " .. method)
        end
        geometry(bar, false, "the bar itself")
        same(bar:IsAnchoringSecret(), false); same(fill:IsAnchoringSecret(), true)
        A_Admin.AdvanceTime(1 / 60)
        same(math.floor(fill:GetWidth() + 0.5), 20, "Blizzard's code reads it")
    "#);
}

#[test]
fn a_change_of_the_secret_size_reaches_scripts_as_a_secret() {
    run(r#"
        local bar, fill = new_bar()
        local cover, seen = CreateFrame("Frame", nil, bar), {}
        cover:SetAllPoints(fill)
        cover:SetScript("OnSizeChanged", function(_, width) seen[#seen + 1] = issecretvalue(width) end)
        A_Admin.AdvanceTime(0.1)
        bar:SetValue(6); A_Admin.AdvanceTime(0.1)
        as_addon(function() bar:SetValue(secretwrapwithcaps(SCALAR, 2)) end)
        A_Admin.AdvanceTime(0.1)
        same(seen[1], false, "a public value"); same(seen[#seen], true, "a secret value")
    "#);
}

#[test]
fn a_secret_range_counts_like_a_secret_value() {
    run(r#"
        local bar, fill = new_bar()
        as_addon(function() bar:SetMinMaxValues(0, secretwrapwithcaps(SCALAR, 20)) end)
        geometry(fill, true, "the fill")
    "#);
}

#[test]
fn a_radial_bar_keeps_the_size_of_its_texture() {
    run(r#"
        local bar, fill = new_bar()
        bar:SetRenderMode(Enum.StatusBarRenderMode.Radial)
        as_addon(function() bar:SetValue(secretwrapwithcaps(SCALAR, 2)) end)
        geometry(fill, false, "the fill")
    "#);
}

#[test]
fn addon_code_can_give_a_secret_duration_to_a_bar_and_a_cooldown() {
    run(r#"
        local bar, fill = new_bar()
        local cooldown = CreateFrame("Cooldown", nil, UIParent)
        local hidden, plain = C_DurationUtil.CreateDuration(), C_DurationUtil.CreateDuration()
        hidden:SetTimeFromStart(secretwrap(GetTime()), secretwrap(4)); plain:SetTimeFromStart(GetTime(), 4)
        as_addon(function()
            bar:SetTimerDuration(hidden)
            cooldown:SetCooldownFromDurationObject(hidden)
        end)
        geometry(fill, true, "the fill")
        same(secret(bar.GetValue, bar), true, "GetValue")
        same(secret(cooldown.GetCooldownDuration, cooldown), true, "GetCooldownDuration")
        as_addon(function() bar:SetTimerDuration(plain) end)
        geometry(fill, false, "with a plain duration")
    "#);
}

#[test]
fn a_duration_of_a_restricted_cast_hides_its_times_from_addon_code() {
    run(r#"
        A_Admin.SetWorldUnitCasts(false)
        A_Admin.AddWorldUnit({ name = "Training Creature" })
        A_Admin.SetInCombat(true)
        local function look(name, ...)
            local query, args = _G[name], { ... }
            local duration = as_addon(function() return query(unpack(args)) end)
            assert(duration, name .. " returned nothing")
            same(issecretvalue(duration), false, name .. ": the object")
            same(duration:HasSecretValues(), true, name .. ": HasSecretValues")
            for _, method in ipairs({ "GetRemainingDuration", "GetTotalDuration", "GetStartTime", "IsActive" }) do
                same(secret(duration[method], duration), true, name .. ": " .. method)
            end
            same(query(...):HasSecretValues(), false, name .. " for Blizzard's code")
        end
        A_Admin.StartWorldUnitCast("nameplate1", 133, 3)
        look("UnitCastingDuration", "nameplate1")
        A_Admin.StartWorldUnitCast("nameplate1", 5740, 3, true)
        look("UnitChannelDuration", "nameplate1")
    "#);
}

#[test]
fn a_duration_of_a_restricted_cooldown_hides_its_times_from_addon_code() {
    run(r#"
        local function hidden(spell)
            return as_addon(function() return C_Spell.GetSpellCooldownDuration(spell):HasSecretValues() end)
        end
        -- A duration without a time hides nothing (measured), so give the spell a cooldown. It
        -- needs a start after 0 to count.
        A_Admin.AdvanceTime(1)
        A_Admin.SetSpellCooldown(8690, 30)
        same(hidden(8690), false, "out of combat")
        A_Admin.SetInCombat(true)
        same(hidden(8690), true, "in combat")
        same(hidden(61304), false, "the global cooldown")
        same(C_Spell.GetSpellCooldownDuration(8690):HasSecretValues(), false, "for Blizzard's code")
    "#);
}
