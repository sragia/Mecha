//! Behaviour measured in the real client 12.2.0.71601 with tools/MechaProbe, or on
//! screenshots of it. The answers are in ../tests/conformance/client/.
#![cfg(feature = "retail-12-2-0")]

use wow_ui_sim::lua_api::WowLuaEnv;

fn environment() -> WowLuaEnv {
    WowLuaEnv::new().expect("create Lua environment")
}

fn run(env: &WowLuaEnv, script: &str) {
    env.eval::<()>(script).expect("client behaviour");
}

/// Records what the restriction state is while each event runs.
const RECORDER: &str = r#"
    local seen = {}
    local frame = CreateFrame("Frame")
    for _, event in ipairs({ "PLAYER_REGEN_DISABLED", "PLAYER_REGEN_ENABLED", "ENCOUNTER_START", "ENCOUNTER_END",
        "ADDON_RESTRICTION_STATE_CHANGED" }) do frame:RegisterEvent(event) end
    frame:SetScript("OnEvent", function(_, event, kind, state)
        local name = event
        if event == "ADDON_RESTRICTION_STATE_CHANGED" then name = kind .. "->" .. state end
        table.insert(seen, ("%s combat=%d encounter=%d map=%s lockdown=%s"):format(name,
            C_RestrictedActions.GetAddOnRestrictionState(0), C_RestrictedActions.GetAddOnRestrictionState(1),
            tostring(C_RestrictedActions.IsAddOnRestrictionActive(4)), tostring(InCombatLockdown())))
    end)
    local function expect(...)
        local wanted = { ... }
        for index = 1, math.max(#wanted, #seen) do
            assert(wanted[index] == seen[index], ("%d: %s, not %s"):format(index, tostring(seen[index]), tostring(wanted[index])))
        end
        wipe(seen)
    end
"#;

#[test]
fn combat_restricts_after_the_last_event_that_can_still_act() {
    let env = environment();
    run(
        &env,
        &format!(
            r#"{RECORDER}
            A_Admin.SetInCombat(true)
            expect("PLAYER_REGEN_DISABLED combat=0 encounter=0 map=false lockdown=false",
                "0->1 combat=1 encounter=0 map=false lockdown=false")
            assert(InCombatLockdown() and C_RestrictedActions.GetAddOnRestrictionState(0) == 2)
            A_Admin.SetInCombat(false)
            expect("0->0 combat=0 encounter=0 map=false lockdown=false",
                "PLAYER_REGEN_ENABLED combat=0 encounter=0 map=false lockdown=false")"#
        ),
    );
}

#[test]
fn encounter_events_run_before_their_restriction_changes() {
    let env = environment();
    run(
        &env,
        &format!(
            r#"{RECORDER}
            A_Admin.SetRestrictionContext(false, 0, 0, 1, 0, false)
            wipe(seen)
            FireEvent("ENCOUNTER_START", 1, "Boss", 205, 5)
            expect("ENCOUNTER_START combat=0 encounter=0 map=true lockdown=false",
                "1->1 combat=0 encounter=1 map=true lockdown=false")
            FireEvent("ENCOUNTER_END", 1, "Boss", 205, 5, 0)
            expect("ENCOUNTER_END combat=0 encounter=2 map=true lockdown=false",
                "1->0 combat=0 encounter=0 map=true lockdown=false")"#
        ),
    );
}

#[test]
fn a_keystone_run_restricts_after_its_event() {
    let env = environment();
    run(
        &env,
        r#"
        local seen = {}
        local frame = CreateFrame("Frame")
        frame:RegisterEvent("CHALLENGE_MODE_START")
        frame:RegisterEvent("ADDON_RESTRICTION_STATE_CHANGED")
        frame:SetScript("OnEvent", function(_, event, kind, state)
            table.insert(seen, ("%s %s %s %d"):format(event, tostring(kind), tostring(state),
                C_RestrictedActions.GetAddOnRestrictionState(2)))
        end)
        A_Admin.SetChallengeModeMapInfo(7, { name = "Dungeon", id = 7, timeLimit = 1800, backgroundTexture = 0, mapID = 9 })
        A_Admin.StartChallengeRun({ mapChallengeModeID = 7, eventMapID = 9, level = 10, affixIDs = {},
            wasActiveKeystoneCharged = true, numDeaths = 0, timeLost = 0 })
        assert(seen[1] == "CHALLENGE_MODE_START 9 nil 0", seen[1])
        assert(seen[2] == "ADDON_RESTRICTION_STATE_CHANGED 2 1 1", seen[2])
        assert(C_RestrictedActions.GetAddOnRestrictionState(2) == 2)"#,
    );
}

/// Real players in the group, idle in a dungeon: who they are is public, their amounts are not.
#[test]
fn amounts_of_group_members_are_secret_and_their_identity_is_not() {
    let env = environment();
    run(
        &env,
        r#"
        A_Admin.SetPartySize(4)
        A_Admin.SetRestrictionContext(false, 0, 0, 1, 0, false)
        local function addon()
            assert(not issecretvalue(UnitName("party1")) and not issecretvalue(UnitGUID("party1")))
            assert(issecretvalue(UnitHealthMax("party1")) and issecretvalue(UnitPowerMax("party1")))
            assert(not issecretvalue(UnitHealthMax("player")))
            assert(C_Secrets.ShouldUnitSpellCastingBeSecret("party1"))
        end
        debug.setobjecttaint(addon, "GroupAddon")
        addon()"#,
    );
}

#[test]
fn unit_stats_are_secret_with_auras_and_not_for_the_map_alone() {
    let env = environment();
    run(
        &env,
        r#"
        A_Admin.SetRestrictionContext(false, 0, 0, 1, 0, false)
        assert(not C_Secrets.ShouldUnitStatsBeSecret() and not C_Secrets.ShouldAurasBeSecret())
        A_Admin.SetInCombat(true)
        assert(C_Secrets.ShouldUnitStatsBeSecret() and C_Secrets.ShouldAurasBeSecret())
    "#,
    );
}

#[test]
fn a_power_type_the_class_lacks_is_a_public_zero() {
    let env = environment();
    run(
        &env,
        r#"
        A_Admin.SetPlayerClass(10)
        local function ask(power)
            local result = { UnitPower("player", power), UnitPowerMax("player", power) }
            return issecretvalue(result[1]), not issecretvalue(result[1]) and result[1], result[2]
        end
        debug.setobjecttaint(ask, "TestAddon")
        for _, power in ipairs({ "Rage", "Focus", "Fury", "Pain", "LunarPower", "RunicPower", "RuneBlood", "HolyPower" }) do
            local secret, amount, maximum = ask(Enum.PowerType[power])
            assert(not secret and amount == 0 and maximum == 0, power)
        end
        assert((ask(Enum.PowerType.Energy)), "Energy")
        assert((ask(Enum.PowerType.Alternate)), "Alternate")
        assert(C_Secrets.GetPowerTypeSecrecy(Enum.PowerType.RuneBlood) == 2)
    "#,
    );
}

#[test]
fn casts_of_other_units_hide_the_spell_but_not_the_unit() {
    let env = environment();
    run(
        &env,
        r#"
        local got
        local frame = CreateFrame("Frame")
        frame:RegisterEvent("UNIT_SPELLCAST_START")
        frame:SetScript("OnEvent", function(_, _, ...) got = { ... } end)
        FireEvent("UNIT_SPELLCAST_START", "nameplate1", "Cast-1", 100, "CastBar-1")
        assert(got[1] == "nameplate1" and issecretvalue(got[2]) and issecretvalue(got[3]) and got[4] == "CastBar-1")
        FireEvent("UNIT_SPELLCAST_START", "player", "Cast-1", 100, "CastBar-1")
        assert(got[2] == "Cast-1" and got[3] == 100)
    "#,
    );
}

#[test]
fn an_addon_reaches_a_forbidden_attribute_delegate_but_no_other_method() {
    let env = environment();
    run(
        &env,
        r#"
        local delegate, got = CreateFrame("Frame"), nil
        delegate:SetScript("OnAttributeChanged", function(_, name, value) got = name .. value end)
        delegate:SetForbidden()
        local function addon()
            delegate:SetAttribute("request", "value")
            return delegate:GetAttribute("request"), (pcall(delegate.Hide, delegate))
        end
        debug.setobjecttaint(addon, "TestAddon")
        local value, hidden = addon()
        assert(got == "requestvalue" and value == "value" and not hidden)
    "#,
    );
}

#[test]
fn a_font_string_has_one_color() {
    let env = environment();
    run(
        &env,
        r#"
        local text = UIParent:CreateFontString()
        text:SetTextColor(0.25, 0.25, 0.25)
        text:SetVertexColor(1, 0.5, 0)
        local r, g, b = text:GetTextColor()
        assert(r == 1 and g == 0.5 and b == 0)
        assert(select(2, text:GetVertexColor()) == 0.5)
    "#,
    );
}

#[test]
fn string_width_is_that_of_the_widest_line() {
    let env = environment();
    run(
        &env,
        r#"
        local text = UIParent:CreateFontString()
        text:SetFont("Fonts\\FRIZQT__.TTF", 12, "")
        text:SetText("Reporter")
        local width = text:GetStringWidth()
        text:SetText("Issue\nReporter")
        assert(math.abs(text:GetStringWidth() - width) < 0.01, text:GetStringWidth())
    "#,
    );
}

/// The usual way of an addon to show a secret cooldown. The binding is native, so neither its
/// updates nor its text depend on who configured it.
#[test]
fn addon_binding_shows_a_secret_duration() {
    let env = environment();
    run(
        &env,
        r#"
        Duration = C_DurationUtil.CreateDuration()
        Duration:SetTimeSpan(secretwrap(GetTime(), GetTime() + 10))
        Label = UIParent:CreateFontString(nil, "OVERLAY", "GameFontNormal")
        local function addon()
            local rule = C_StringUtil.CreateNumericRuleFormatter()
            rule:SetBreakpoints({ { threshold = 0, format = "%.0f" } })
            for _, formatter in ipairs({ C_StringUtil.CreateSecondsFormatter(), rule }) do
                local binding = C_DurationUtil.CreateDurationTextBinding()
                binding:SetFontString(Label)
                binding:SetFormatter(formatter)
                binding:SetDuration(Duration)
                local ok, text = pcall(binding.GetFormattedText, binding)
                assert(ok, text)
                assert(issecretvalue(text) and not pcall(secretunwrap, text))
                local updated, problem = pcall(binding.UpdateFontString, binding)
                assert(updated, problem)
                assert(issecretvalue(Label:GetText()))
            end
        end
        debug.setobjecttaint(addon, "BindingAddon")
        addon()"#,
    );
}

/// tests/render/reference/user-report-2026-12-24/setup-client.png: a dropdown that chose TOOLTIP
/// itself lies below the dialog that opened after it was given a new parent.
#[test]
fn a_chosen_strata_lasts_until_the_next_parent() {
    let env = environment();
    run(
        &env,
        r#"
        local dialog = CreateFrame("Frame", nil, UIParent)
        dialog:SetFrameStrata("DIALOG")
        local function dropdown()
            local frame = CreateFrame("Frame", nil, UIParent)
            local child = CreateFrame("Frame", nil, frame)
            frame:SetFrameStrata("TOOLTIP")
            assert(not frame:HasFixedFrameStrata())
            assert(frame:GetFrameStrata() == "TOOLTIP" and child:GetFrameStrata() == "TOOLTIP")
            return frame, child
        end
        local frame, child = dropdown()
        frame:SetParent(dialog)
        assert(frame:GetFrameStrata() == "DIALOG" and child:GetFrameStrata() == "DIALOG")
        frame, child = dropdown()
        frame:SetFixedFrameStrata(true)
        frame:SetParent(dialog)
        assert(frame:GetFrameStrata() == "TOOLTIP" and child:GetFrameStrata() == "TOOLTIP")"#,
    );
}

/// Measured, probe5 (`layers.*`). The XML half is INFERRED: the attributes set the same flags,
/// whatever their order.
#[test]
fn xml_fixes_the_strata_of_its_own_definition() {
    let env = environment();
    let ui = wow_ui_sim::xml::parse_xml(
        r#"<Ui>
            <Frame name="FixedStrataTemplate" virtual="true" fixedFrameStrata="true" frameStrata="LOW"/>
            <Frame name="FixedStrataFrame" parent="UIParent" inherits="FixedStrataTemplate"/>
            <Frame name="FixedOverride" parent="UIParent" inherits="FixedStrataTemplate" frameStrata="HIGH"/>
        </Ui>"#,
    )
    .unwrap();
    for element in &ui.elements {
        if let wow_ui_sim::xml::XmlElement::Frame(frame) = element {
            wow_ui_sim::loader::create_frame_from_xml(
                &env.loader_env(),
                frame,
                "Frame",
                None,
                None,
                None,
                &mut wow_ui_sim::loader::LoadTiming::default(),
            )
            .unwrap();
        }
    }
    run(
        &env,
        r#"
        for name, strata in pairs({ FixedStrataFrame = "LOW", FixedOverride = "HIGH" }) do
            local frame = _G[name]
            assert(frame:HasFixedFrameStrata() and frame:GetFrameStrata() == strata, name)
            frame:SetFrameStrata("TOOLTIP")
            assert(frame:GetFrameStrata() == strata, name)
        end
        local tooltip = CreateFrame("GameTooltip", nil, UIParent)
        tooltip:SetFrameStrata("FULLSCREEN")
        assert(tooltip:GetFrameStrata() == "FULLSCREEN")"#,
    );
}

/// Measured, probe5 (`layers.set-fixed-level`).
#[test]
fn a_fixed_level_ignores_new_levels() {
    let env = environment();
    run(
        &env,
        r#"
        local frame = CreateFrame("Frame", nil, UIParent)
        frame:SetFrameLevel(8)
        frame:SetFixedFrameLevel(true)
        frame:SetFrameLevel(1)
        assert(frame:GetFrameLevel() == 8)
        frame:SetFixedFrameLevel(false)
        frame:SetFrameLevel(1)
        assert(frame:GetFrameLevel() == 1)
        frame:SetUsingParentLevel(false)
        frame:SetFrameLevel(2)
        assert(frame:GetFrameLevel() == 2 and not frame:HasFixedFrameLevel())"#,
    );
}

/// The pet tab (PaperDollFrameConstants.lua) sets its crop once and new portraits later.
#[test]
fn a_new_portrait_keeps_the_crop() {
    let env = environment();
    run(
        &env,
        r#"
        local texture = UIParent:CreateTexture()
        SetPortraitTexture(texture, "player")
        assert(select(1, texture:GetTexCoord()) == 0 and select(8, texture:GetTexCoord()) == 1)
        texture:SetTexCoord(0.25, 0.75, 0.25, 0.75)
        SetPortraitTexture(texture, "player", true)
        assert(select(1, texture:GetTexCoord()) == 0.25 and select(8, texture:GetTexCoord()) == 0.75)"#,
    );
}
