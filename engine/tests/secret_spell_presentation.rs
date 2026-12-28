//! P3 numeric selectors: original meter consumers, not replacement providers.
#![cfg(all(
    feature = "retail-12-0-5",
    any(feature = "profile-retail", feature = "client-ptr")
))]

#[path = "tooltip_full_env_helpers.rs"]
mod tooltip_full_env_helpers;

use rilua::{LuaApi, LuaApiMut};
use wow_ui_sim::lua_api::WowLuaEnv;

fn read_blizzard_source(relative: &str) -> String {
    let ui = wow_ui_sim::client_profile::blizzard_ui_addons_dir_under(std::path::Path::new(env!(
        "WOW_UI_SIM_TEST_SOURCE_ROOT"
    )));
    let path = ui.join(relative);
    std::fs::read_to_string(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
}

// VERIFIED — Blizzard_SharedXML.toc:26 loads TimeUtil.lua, the SecondsFormatter owner.
fn fixture() -> WowLuaEnv {
    let env = WowLuaEnv::new().unwrap();
    crate::common::load_color_globals(&env);
    let time_util = read_blizzard_source("Blizzard_SharedXML/TimeUtil.lua");
    env.exec(&time_util)
        .expect("original SharedXML SecondsFormatter provider");
    let original = read_blizzard_source("Blizzard_DamageMeter/DamageMeterEntry.lua");
    env.exec(&original)
        .expect("unchanged DamageMeterEntry source");
    let contribution = read_blizzard_source("Blizzard_Contribution/Blizzard_Contribution.lua");
    let setup = contribution
        .split_once("function ContributionRewardMixin:Setup")
        .unwrap()
        .1;
    let setup = setup.split_once("\nlocal function GetExtents").unwrap().0;
    env.exec(&format!(
        "ContributionRewardMixin = {{}}; function ContributionRewardMixin:Setup{setup}"
    ))
    .expect("unchanged original contribution reward setup");
    env.exec("RewardRow = CreateFrame('Frame'); RewardRow.Icon = RewardRow:CreateTexture(); RewardRow.RewardName = RewardRow:CreateFontString(); RewardRow.PadLock = CreateFrame('Frame', nil, RewardRow)").unwrap();
    install_secrets(&env);
    env
}

fn install_secrets(env: &WowLuaEnv) {
    let loader = env.loader_env();
    let mut lua = loader.rilua_mut();
    for (name, number) in [
        ("Selector", 19750.0),
        ("Missing", 900002.0),
        ("Fraction", 19750.5),
        ("Negative", -1.0),
        ("Infinite", f64::INFINITY),
        ("Nan", f64::NAN),
        ("Overflow", 4294967296.0),
    ] {
        let value = rilua::table_security::wrap_host_secret_number(lua.state_mut(), number);
        lua.state_mut().push(value);
        lua.set_global_val(name, value).unwrap();
        lua.state_mut().pop();
    }
    let flag = rilua::table_security::wrap_host_secret_bool(lua.state_mut(), true);
    lua.state_mut().push(flag);
    lua.set_global_val("SecretBool", flag).unwrap();
    lua.state_mut().pop();
    let value = rilua::table_security::wrap_host_secret_string(lua.state_mut(), "19750");
    lua.state_mut().push(value);
    lua.set_global_val("SecretString", value).unwrap();
    lua.state_mut().pop();
}

fn invoke(env: &WowLuaEnv, code: &str, tainted: bool) {
    env.exec(&format!(
        r#"
        -- A value computed from a secret is secret; only secure code can compare it.
        local function check(value, expected, secret, what)
            assert(issecretvalue(value) == secret, what or 'secrecy')
            if secret and not issecure() then
                assert(not pcall(secretunwrap, value), 'opaque for addon code')
            else
                assert(value == expected, what or 'value')
            end
        end
        local function probe()
            local before = debug.getstacktaint()
            assert(before == {expected})
            {code}
            assert(issecretvalue(Selector))
            if {tainted} then
                assert(not canaccessvalue(Selector))
                assert(not pcall(secretunwrap, Selector))
                assert(not pcall(function() return Selector + 1 end))
            end
            assert(debug.getstacktaint() == before, 'caller taint preserved')
        end
        if {tainted} then debug.setobjecttaint(probe, 'PresentationProbe') end
        probe()
    "#,
        expected = if tainted {
            "'PresentationProbe'"
        } else {
            "nil"
        }
    ))
    .expect(code);
    for (name, expected) in [
        ("Selector", 19750.0),
        ("Fraction", 19750.5),
        ("Missing", 900002.0),
    ] {
        let value: rilua::Val = env.eval(&format!("return {name}")).unwrap();
        let lua = env.lua();
        assert_eq!(
            rilua::table_security::unwrap_secret(lua.state(), value).unwrap(),
            rilua::Val::Num(expected),
            "query preserves original {name} wrapper payload"
        );
    }
}

#[test]
fn original_meter_icon_numeric_secret_selector() {
    let env = fixture();
    let texture_arity = if cfg!(feature = "retail-12-1-0") {
        3
    } else {
        2
    };
    for tainted in [false, true] {
        for selector in ["19750", "Selector"] {
            invoke(
                &env,
                &format!(
                    r#"
                local row = {{spellID = {selector}}}
                local icon, original, override = DamageMeterSpellEntryMixin.GetIconTexture(row)
                local secret = issecretvalue({selector})
                check(icon, 135907, secret, 'selected Flash of Light icon')
                check(original, 135907, secret)
                assert(override == nil)
                assert(select('#', DamageMeterSpellEntryMixin.GetIconTexture(row)) == {texture_arity})
                assert(issecretvalue(row.spellID) == issecretvalue({selector}), 'row secrecy unchanged')
            "#
                ),
                tainted,
            );
        }
    }
}

#[test]
fn original_meter_name_numeric_secret_selector() {
    let env = fixture();
    for tainted in [false, true] {
        for selector in ["19750", "Selector"] {
            invoke(
                &env,
                &format!(
                    r#"
                local row = {{spellID = {selector}}}
                check(DamageMeterSpellEntryMixin.GetNameText(row), 'Flash of Light', issecretvalue({selector}), 'selected name')
                assert(select('#', DamageMeterSpellEntryMixin.GetNameText(row)) == 1)
                assert(issecretvalue(row.spellID) == issecretvalue({selector}), 'row secrecy unchanged')
            "#
                ),
                tainted,
            );
        }
    }
}

#[test]
fn original_reward_info_numeric_secret_selector_preserves_identity_secrecy() {
    let env = fixture();
    // The plain selector first: a widget keeps the aspect that a secret gave it.
    for selector in ["19750", "Selector"] {
        for tainted in [false, true] {
            invoke(
                &env,
                &format!(
                    r#"
                local secret = issecretvalue({selector})
                local ok, err = pcall(ContributionRewardMixin.Setup, RewardRow, {selector}, true)
                if secret and {tainted} then
                    -- Unlike `GetSpellTexture`, `SpellInfo.iconID` has no Asset capability.
                    assert(not ok and err:find('without Asset capability', 1, true), err)
                    RewardRow.Icon:SetTexture((C_Spell.GetSpellTexture({selector})))
                    RewardRow.RewardName:SetText(C_Spell.GetSpellName({selector}))
                else
                    assert(ok, err)
                end
                -- Getters of a secret texture or text: secret for addon code only.
                check(RewardRow.Icon:GetTexture(), 135907, secret and {tainted})
                check(RewardRow.RewardName:GetText(), 'Flash of Light', secret and {tainted})
                assert(select('#', C_Spell.GetSpellInfo({selector})) == 1)
                local info = C_Spell.GetSpellInfo({selector})
                assert(not issecretvalue(info), 'the table stays readable')
                check(info.name, 'Flash of Light', secret)
                check(info.iconID, 135907, secret)
                check(info.originalIconID, 135907, secret)
                check(info.spellID, 19750, secret)
                if secret and {tainted} then assert(not canaccessvalue(info.spellID)) end
            "#
                ),
                tainted,
            );
        }
    }
}

#[test]
fn presentation_miss_and_invalid_numeric_secret_controls() {
    let env = fixture();
    for tainted in [false, true] {
        invoke(
            &env,
            r#"
            assert(select('#', C_Spell.GetSpellInfo(Missing)) == 0)
            assert(select('#', C_Spell.GetSpellTexture(Missing)) == 0)
            assert(select('#', C_Spell.GetSpellName(Missing)) == 0)
            assert(C_Spell.GetSpellName(Missing) == nil)
            assert(select('#', C_Spell.GetSpellTexture(900002)) == 0)
            assert(select('#', C_Spell.GetSpellName(900002)) == 0)
            assert(C_Spell.GetSpellTexture(19750.5) == 135907)
            check((C_Spell.GetSpellTexture(Fraction)), 135907, true, 'retain texture numeric truncation')
            assert(C_Spell.GetSpellInfo(19750.5).spellID == 19750)
            local fractionalInfo = C_Spell.GetSpellInfo(Fraction)
            check(fractionalInfo.name, 'Flash of Light', true)
            check(fractionalInfo.spellID, 19750, true, 'resolved identity, not original fractional payload')
            assert(not pcall(C_Spell.GetSpellName, Fraction), 'typed name rejects fractional selector')
<<<<<<< ce63f9166c312ce47db5a1c9aeb37959fedffe5d
            -- A secret numeric string resolves like the plain string "19750".
            assert(C_Spell.GetSpellInfo("19750").spellID == 19750)
            check(C_Spell.GetSpellInfo(SecretString).spellID, 19750, true)
            assert(not pcall(C_Spell.GetSpellName, SecretString) and issecretvalue(SecretString))
            for _, value in ipairs({Negative, Infinite, Nan, Overflow, SecretBool}) do
                assert(select('#', C_Spell.GetSpellInfo(value)) == 1)
                assert(C_Spell.GetSpellInfo(value) == nil)
=======
            for _, value in ipairs({Negative, Infinite, Nan, Overflow, SecretString, SecretBool}) do
                assert(select('#', C_Spell.GetSpellInfo(value)) == 0)
>>>>>>> 93e99daa8cfe8803d7dfdef9794b9b8b6307e151
                assert(select('#', C_Spell.GetSpellTexture(value)) == 0)
                assert(not pcall(C_Spell.GetSpellName, value), 'invalid typed name selector')
                assert(issecretvalue(value), 'invalid wrapper unchanged')
            end
            assert(select('#', C_Spell.GetSpellTexture({})) == 0)
            assert(not pcall(C_Spell.GetSpellName, {}))
        "#,
            tainted,
        );
    }
}

#[test]
fn original_contribution_tooltip_numeric_secret_description() {
    // A client each, so that slots written by tainted code do not taint the secure run.
    for tainted in [false, true] {
        contribution_tooltip_numeric_secret_description(tainted);
    }
}

fn contribution_tooltip_numeric_secret_description(tainted: bool) {
    let env = tooltip_full_env_helpers::setup_full_env();
    let original = read_blizzard_source("Blizzard_Contribution/Blizzard_Contribution.lua");
    env.exec(&original)
        .expect("unchanged original Contribution source");
    install_secrets(&env);
    env.exec(
        r#"
        RewardRow = CreateFrame('Frame', nil, UIParent)
        RewardRow:SetSize(32,32); RewardRow:SetPoint('CENTER')
        RewardRow.Icon = RewardRow:CreateTexture(); RewardRow.Icon:SetSize(24,24)
        RewardRow.Icon:SetPoint('CENTER')
        RewardRow.RewardName = RewardRow:CreateFontString(nil, nil, 'GameFontNormal')
        RewardRow.PadLock = CreateFrame('Frame', nil, RewardRow)
        ContributionBuffTooltip = CreateFrame('Frame', nil, UIParent)
        ContributionBuffTooltip:SetSize(200,100)
        ContributionBuffTooltip.Icon = ContributionBuffTooltip:CreateTexture()
        ContributionBuffTooltip.Icon:SetSize(24,24)
        ContributionBuffTooltip.Icon:SetPoint('TOPLEFT')
        for _, key in ipairs({'Name','Description','Footer'}) do
            local text = ContributionBuffTooltip:CreateFontString(nil, nil, 'GameFontNormal')
            text:SetSize(180,20); text:SetPoint('TOPLEFT')
            ContributionBuffTooltip[key] = text
        end
        ExpectedDescription = C_Spell.GetSpellDescription(19750)
        assert(string.find(ExpectedDescription, 'Quickly heal a friendly target', 1, true) == 1)
    "#,
    )
    .unwrap();
    // The plain selector first: a widget keeps the aspect that a secret gave it.
    for selector in ["19750", "Selector"] {
        invoke(
            &env,
<<<<<<< ce63f9166c312ce47db5a1c9aeb37959fedffe5d
            &format!(
                r#"
                local secret = issecretvalue({selector})
                if secret and {tainted} then
                    -- `SpellInfo.iconID` has no Asset capability.
                    RewardRow.rewardID = {selector}
                    ContributionBuffTooltip:Hide()
                    local ok, err = pcall(ContributionRewardMixin.OnEnter, RewardRow)
                    assert(not ok and err:find('without Asset capability', 1, true), err)
                    assert(not ContributionBuffTooltip:IsShown())
                    ContributionBuffTooltip.Name:SetText(C_Spell.GetSpellName({selector}))
                    ContributionBuffTooltip.Description:SetText(C_Spell.GetSpellDescription({selector}))
                else
                    ContributionRewardMixin.Setup(RewardRow, {selector}, true)
                    ContributionRewardMixin.OnEnter(RewardRow)
                    assert(ContributionBuffTooltip:IsShown())
                end
                check(ContributionBuffTooltip.Name:GetText(), 'Flash of Light', secret and {tainted})
                check(ContributionBuffTooltip.Description:GetText(), ExpectedDescription, secret and {tainted})
                assert(select('#', C_Spell.GetSpellDescription({selector})) == 1)
                check(C_Spell.GetSpellDescription({selector}), ExpectedDescription, secret)
            "#
            ),
            tainted,
        );
    }
    invoke(
        &env,
        r#"
            assert(select('#', C_Spell.GetSpellDescription(Missing)) == 1)
            check(C_Spell.GetSpellDescription(Missing), '', true)
=======
            r#"
            assert(select('#', C_Spell.GetSpellDescription(Missing)) == 0)
>>>>>>> 93e99daa8cfe8803d7dfdef9794b9b8b6307e151
            for _, invalid in ipairs({Fraction,Negative,Overflow,Nan,Infinite,SecretString,SecretBool}) do
                assert(not pcall(C_Spell.GetSpellDescription, invalid))
            end
        "#,
        tainted,
    );
}
