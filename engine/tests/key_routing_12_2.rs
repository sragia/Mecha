//! Who gets a key in 12.2: the focused edit box, the frames that listen to the keyboard, the
//! key bindings. INFERRED from the UI of 12.2, see `lua_api::key_dispatch`.
#![cfg(feature = "retail-12-2-0")]

use crate::common::test_addon::check;
use wow_ui_sim::lua_api::WowLuaEnv;

/// A key without a default binding.
const KEY: &str = "F24";

/// The frames `Upper` and `Lower` listen to the keyboard. What a key script of theirs returns
/// is in `answer`. `KeyButton` is bound to the key. `TakeLog()` tells what happened.
const FRAMES: &str = r#"
    local log = {}
    function Log(...)
        local parts = { ... }
        for index = 1, select('#', ...) do parts[index] = tostring(parts[index]) end
        table.insert(log, table.concat(parts, " "))
    end
    function TakeLog()
        local text = table.concat(log, ", ")
        log = {}
        return text
    end
    for name, level in pairs({ Lower = 10, Upper = 20 }) do
        local frame = CreateFrame("Frame", name, UIParent)
        frame:SetFrameLevel(level)
        frame:SetScript("OnKeyDown", function(self, key)
            Log(name, key)
            return self.answer
        end)
        frame:SetScript("OnKeyUp", function(_, key) Log(name, "up", key) end)
    end
    CreateFrame("Button", "KeyButton", UIParent)
    KeyButton:SetScript("OnClick", function() Log("click") end)
    assert(SetBindingClick("F24", "KeyButton"))
"#;

fn environment() -> WowLuaEnv {
    let env = WowLuaEnv::new().expect("create Lua environment");
    check(&env, FRAMES);
    env
}

/// Nobody but the bindings listens to the keyboard.
fn environment_without_listeners() -> WowLuaEnv {
    let env = environment();
    check(&env, "Upper:Hide() Lower:Hide()");
    env
}

fn press(env: &WowLuaEnv, key: &str) {
    env.send_key_press(key, None).expect("press the key");
}

#[track_caller]
fn expect_log(env: &WowLuaEnv, wanted: &str) {
    let log: String = env.eval("return TakeLog()").expect("read the log");
    assert_eq!(log, wanted);
}

#[test]
fn the_result_of_a_key_script_says_whether_the_key_goes_on() {
    let env = environment();
    for (change, wanted) in [
        ("", "Upper F24, Upper up F24"),
        ("Upper.answer = true", "Upper F24, Lower F24, Lower up F24"),
        ("Lower.answer = true", "Upper F24, Lower F24, click"),
        (
            "Upper:SetPropagateKeyboardInput(true) Upper.answer = false",
            "Upper F24, Upper up F24",
        ),
        ("Upper.answer = nil", "Upper F24, Lower F24, click"),
    ] {
        check(&env, change);
        press(&env, KEY);
        expect_log(&env, wanted);
    }
}

#[test]
fn a_frame_without_a_key_script_does_not_stop_a_key() {
    let env = environment();
    check(
        &env,
        r#"
        local silent = CreateFrame("Frame", nil, UIParent)
        silent:SetFrameLevel(99)
        silent:EnableKeyboard(true)
        "#,
    );
    press(&env, KEY);
    expect_log(&env, "Upper F24, Upper up F24");
}

#[test]
fn a_frame_that_hides_does_not_hear_the_release() {
    let env = environment();
    check(
        &env,
        r#"
        Upper:SetScript("OnKeyDown", function(self, key)
            Log("Upper", key)
            self:Hide()
        end)
        "#,
    );
    press(&env, KEY);
    expect_log(&env, "Upper F24");
    press(&env, KEY);
    expect_log(&env, "Lower F24, Lower up F24");
}

#[test]
fn a_held_key_repeats_only_in_an_edit_box() {
    let env = environment();
    let hold = |key: &str| {
        env.send_key_down(key, None).expect("press the key");
        for _ in 0..2 {
            env.send_key_repeat(key, None).expect("repeat the key");
        }
        env.send_key_up(key);
    };
    hold(KEY);
    expect_log(&env, "Upper F24, Upper up F24");
    check(
        &env,
        r#"
        local box = CreateFrame("EditBox", "Box", UIParent)
        box:SetScript("OnKeyDown", function(_, key) Log("Box", key) end)
        box:SetScript("OnKeyUp", function(_, key) Log("Box up", key) end)
        box:SetFocus()
        "#,
    );
    hold("A");
    expect_log(&env, "Box A, Box up A");
    check(&env, "expect('aaa', Box:GetText())");
}

#[test]
fn a_modifier_is_a_key_with_an_event() {
    let env = environment();
    check(
        &env,
        r#"
        local frame = CreateFrame("Frame")
        frame:RegisterEvent("MODIFIER_STATE_CHANGED")
        frame:SetScript("OnEvent", function(_, _, key, down) Log(key, down, IsShiftKeyDown()) end)
        "#,
    );
    press(&env, "SHIFT-F24");
    expect_log(
        &env,
        "LSHIFT 1 true, Upper LSHIFT, Upper F24, Upper up F24, LSHIFT 0 false, Upper up LSHIFT",
    );
}

#[test]
fn a_key_without_a_binding_for_its_modifiers_runs_the_one_without_them() {
    let env = environment_without_listeners();
    check(
        &env,
        r#"
        KeyButton:SetScript("OnClick", function() Log("click", IsShiftKeyDown()) end)
        CreateFrame("Button", "ControlButton", UIParent)
        ControlButton:SetScript("OnClick", function() Log("control click") end)
        SetOverrideBindingClick(ControlButton, false, "CTRL-F24", "ControlButton")
        "#,
    );
    press(&env, "SHIFT-F24");
    expect_log(&env, "click true");
    press(&env, "CTRL-F24");
    expect_log(&env, "control click");
    check(&env, "ClearOverrideBindings(ControlButton)");
    press(&env, "CTRL-F24");
    expect_log(&env, "click false");
}

#[test]
fn a_binding_of_a_context_works_while_the_context_is_active() {
    let env = environment_without_listeners();
    check(
        &env,
        r#"
        CreateFrame("Button", "HousingButton", UIParent)
        HousingButton:SetScript("OnClick", function() Log("housing") end)
        local context = Enum.BindingContext.HousingEditor
        assert(SetBinding("F24", "CLICK HousingButton:LeftButton", context))
        expect("CLICK KeyButton:LeftButton", GetBindingAction("F24"))
        expect("CLICK HousingButton:LeftButton", GetBindingAction("F24", false, context))
        "#,
    );
    press(&env, KEY);
    expect_log(&env, "click");
    check(&env, "C_KeyBindings.ActivateBindingContext(1)");
    press(&env, KEY);
    expect_log(&env, "housing");
    check(&env, "C_KeyBindings.DeactivateBindingContext(1)");
    press(&env, KEY);
    expect_log(&env, "click");
}

/// A hidden button works, a disabled one does not. `RegisterForClicks` counts for keys too.
#[test]
fn a_bound_key_clicks_like_the_mouse() {
    let env = environment_without_listeners();
    check(
        &env,
        r#"
        for _, script in ipairs({ "PreClick", "OnClick", "PostClick" }) do
            KeyButton:SetScript(script, function(_, button, down) Log(script, button, down) end)
        end
        KeyButton:Hide()
        "#,
    );
    let click = |down| {
        let scripts = ["PreClick", "OnClick", "PostClick"];
        scripts
            .map(|script| format!("{script} LeftButton {down}"))
            .join(", ")
    };
    press(&env, KEY);
    expect_log(&env, &click(false));
    check(&env, "KeyButton:RegisterForClicks('AnyDown')");
    press(&env, KEY);
    expect_log(&env, &click(true));
    check(&env, "KeyButton:RegisterForClicks('AnyDown', 'AnyUp')");
    press(&env, KEY);
    expect_log(&env, &format!("{}, {}", click(true), click(false)));
    check(&env, "KeyButton:Disable()");
    press(&env, KEY);
    expect_log(&env, "");
}

#[test]
fn a_bound_key_checks_a_check_button() {
    let env = environment_without_listeners();
    check(
        &env,
        r#"
        CreateFrame("CheckButton", "Check", UIParent)
        assert(SetBindingClick("F24", "Check"))
        "#,
    );
    press(&env, KEY);
    check(&env, "assert(Check:GetChecked() == true)");
    press(&env, KEY);
    check(&env, "assert(Check:GetChecked() == false)");
}

#[test]
fn a_focused_edit_box_keeps_every_key_but_arrows_in_alt_arrow_mode() {
    let env = environment();
    check(
        &env,
        r#"
        local box = CreateFrame("EditBox", "Box", UIParent)
        box:SetAltArrowKeyMode(true)
        box:SetText("abc")
        box:SetCursorPosition(3)
        box:SetFocus()
        "#,
    );
    press(&env, KEY);
    expect_log(&env, "");
    press(&env, "LEFT");
    expect_log(&env, "Upper LEFT, Upper up LEFT");
    check(&env, "expect('3', Box:GetCursorPosition())");
    press(&env, "ALT-LEFT");
    expect_log(&env, "");
    check(&env, "expect('2', Box:GetCursorPosition())");
}

/// `ScrollingEditBoxMixin` inserts the new line itself, as its box has the script.
#[test]
fn enter_starts_a_line_in_a_multi_line_box_without_the_script() {
    let env = environment();
    check(
        &env,
        r#"
        local box = CreateFrame("EditBox", "Box", UIParent)
        box:SetMultiLine(true)
        box:SetFocus()
        "#,
    );
    for key in ["A", "ENTER", "B"] {
        press(&env, key);
    }
    check(
        &env,
        r#"
        expect("a\nb", Box:GetText())
        Box:SetScript("OnEnterPressed", function() Log("enter") end)
        "#,
    );
    press(&env, "ENTER");
    expect_log(&env, "enter");
    check(
        &env,
        "expect('a\\nb', Box:GetText()) Box:SetScript('OnEnterPressed', nil) Box:SetMultiLine(false)",
    );
    press(&env, "ENTER");
    check(&env, "expect('a\\nb', Box:GetText())");
}

/// Tests of addons press keys: the client handles the key, not the addon.
#[test]
fn a_key_that_addon_code_presses_is_the_clients() {
    let env = environment_without_listeners();
    check(
        &env,
        r#"
        KeyButton:SetScript("OnClick", function(_, button) Log(button, issecure(), IsAltKeyDown()) end)
        addon(function()
            assert(not issecure())
            A_Admin.PressKey("ALT-F24")
            assert(IsAltKeyDown())
            A_Admin.ReleaseKey("F24")
            assert(not IsAltKeyDown() and not issecure())
        end)
        expect("LeftButton true true", TakeLog())
        "#,
    );
}

#[test]
fn addon_code_types_into_the_edit_box() {
    check(
        &environment(),
        r#"
        local box = CreateFrame("EditBox", nil, UIParent)
        box:SetScript("OnTextChanged", function(self, userInput) Log(self:GetText(), userInput) end)
        box:SetFocus()
        A_Admin.SetManualClock(0)
        A_Admin.AdvanceTime(0.1)
        TakeLog()
        addon(function()
            for _, key in ipairs({ "H", "I" }) do
                A_Admin.PressKey(key)
                A_Admin.ReleaseKey(key)
            end
        end)
        expect("h true, hi true", TakeLog())
        "#,
    );
}
