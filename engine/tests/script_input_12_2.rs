//! Scripts of 12.2 that switch on the input that they listen to: `autoEnableInput` of UI.xsd,
//! Blizzard_NamePlateAuras.lua ("Registering OnEnter re-enables clicks, so this has to be set
//! in lua"), and Lua code of the client that sets a script without enabling its input.
#![cfg(feature = "retail-12-2-0")]

use crate::common::test_addon::{check, load_xml};
use wow_ui_sim::lua_api::WowLuaEnv;

/// `input(frame)` lists the input that a frame takes.
const INPUT: &str = r#"
    function input(frame)
        local kinds = {}
        if frame:IsMouseClickEnabled() then table.insert(kinds, "clicks") end
        if frame:IsMouseMotionEnabled() then table.insert(kinds, "motion") end
        if frame:IsMouseWheelEnabled() then table.insert(kinds, "wheel") end
        if frame:IsKeyboardEnabled() then table.insert(kinds, "keyboard") end
        return table.concat(kinds, " ")
    end
"#;

fn environment() -> WowLuaEnv {
    let env = WowLuaEnv::new().expect("create Lua environment");
    check(&env, INPUT);
    env
}

#[test]
fn a_script_of_an_xml_frame_switches_on_its_input() {
    let env = environment();
    let cases = [
        ("", "<OnShow>local x</OnShow>", ""),
        ("", "<OnEnter>local x</OnEnter>", "clicks motion"),
        ("", "<OnLeave>local x</OnLeave>", "clicks motion"),
        ("", "<OnMouseDown>local x</OnMouseDown>", "clicks motion"),
        ("", "<OnMouseUp>local x</OnMouseUp>", "clicks motion"),
        ("", "<OnMouseWheel>local x</OnMouseWheel>", "wheel"),
        ("", "<OnKeyDown>local x</OnKeyDown>", "keyboard"),
        ("", "<OnKeyUp>local x</OnKeyUp>", "keyboard"),
        ("", "<OnChar>local x</OnChar>", "keyboard"),
        (
            r#"enableMouse="false""#,
            "<OnEnter>local x</OnEnter>",
            "clicks motion",
        ),
        (
            "",
            r#"<OnEnter autoEnableInput="false">local x</OnEnter>"#,
            "",
        ),
        (
            r#"enableMouseMotion="true""#,
            r#"<OnEnter autoEnableInput="false">local x</OnEnter>"#,
            "motion",
        ),
        (
            r#"enableKeyboard="true""#,
            r#"<OnMouseWheel autoEnableInput="false">local x</OnMouseWheel>"#,
            "keyboard",
        ),
    ];
    let frame = |(index, (attributes, script, _)): (usize, &(&str, &str, &str))| {
        format!(r#"<Frame name="Test{index}" {attributes}><Scripts>{script}</Scripts></Frame>"#)
    };
    load_xml(
        &env,
        &cases.iter().enumerate().map(frame).collect::<String>(),
    );
    for (index, (_, _, wanted)) in cases.iter().enumerate() {
        check(&env, &format!("expect({wanted:?}, input(Test{index}))"));
    }
}

/// A script of a template switches its input on, and no element switches it off again
/// (docs/specs/frame-input.md).
#[test]
fn an_element_changes_the_input_of_its_templates() {
    let env = environment();
    load_xml(
        &env,
        r#"
        <Frame name="ScriptTemplate" virtual="true">
            <Scripts><OnEnter>Entered = self</OnEnter></Scripts>
        </Frame>
        <Frame name="QuietTemplate" virtual="true" enableMouse="false"/>
        <Frame name="Inherits" inherits="ScriptTemplate"/>
        <Frame name="SwitchesOff" inherits="ScriptTemplate" enableMouse="false"/>
        <Frame name="SwitchesOn" inherits="QuietTemplate">
            <Scripts><OnMouseWheel>local x</OnMouseWheel></Scripts>
        </Frame>
        "#,
    );
    check(
        &env,
        r#"
        expect("clicks motion", input(Inherits))
        expect("clicks motion", input(SwitchesOff))
        expect("wheel", input(SwitchesOn))
        expect("clicks motion", input(CreateFrame("Frame", nil, nil, "ScriptTemplate")))
        "#,
    );
}

/// The script itself is there in any case.
#[test]
fn a_script_that_leaves_the_input_alone_runs_when_lua_switches_it_on() {
    let env = environment();
    load_xml(
        &env,
        r#"
        <Frame name="Quiet" parent="UIParent">
            <Size x="50" y="50"/>
            <Anchors><Anchor point="CENTER"/></Anchors>
            <Scripts>
                <OnLoad>self:EnableKeyboard(true)</OnLoad>
                <OnKeyDown autoEnableInput="false">Pressed = key</OnKeyDown>
            </Scripts>
        </Frame>
        "#,
    );
    check(&env, "expect('keyboard', input(Quiet))");
    env.send_key_press("F24", None).expect("press the key");
    check(&env, "expect('F24', Pressed)");
}

#[test]
fn a_script_of_lua_switches_on_its_input() {
    let env = environment();
    check(
        &env,
        r#"
        local function noop() end
        for script, wanted in pairs({
            OnShow = "",
            OnEnter = "clicks motion",
            OnMouseDown = "clicks motion",
            OnMouseWheel = "wheel",
            OnKeyDown = "keyboard",
        }) do
            local frame = CreateFrame("Frame")
            frame:SetScript(script, nil)
            expect("", input(frame))
            frame:SetScript(script, noop)
            expect(wanted, input(frame))
            frame:EnableMouse(false)
            frame:EnableMouseWheel(false)
            frame:EnableKeyboard(false)
            expect("", input(frame))

            local hooked = CreateFrame("Frame")
            hooked:HookScript(script, noop)
            expect(wanted, input(hooked))
        end
        "#,
    );
}
