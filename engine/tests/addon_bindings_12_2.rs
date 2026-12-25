//! The binding file of an addon in 12.2. The rows, the messages and the order of events are
//! as wowless measured them in the real client (`WowlessBindings`).
#![cfg(feature = "retail-12-2-0")]

use crate::common::test_addon::{self, check};
use wow_ui_sim::lua_api::WowLuaEnv;

const BINDINGS: &str = r#"<Bindings>
    <Binding name="TEST_OPEN" header="TESTADDON" category="ADDONS" default="F7">Log("open", keystate)</Binding>
    <Binding name="TEST_HELD" category="ADDONS" runOnUp="true">Log("held", keystate)</Binding>
    <Binding name="TEST_EMPTY" category="ADDONS"/>
    <Binding name="CLICK TestButton:LeftButton" category="ADDONS">this is not lua</Binding>
    <Binding name="TEST_BAD" category="ADDONS">
        local x = 1
        this is not lua
    </Binding>
    <Binding name="TEST_DEBUG" category="ADDONS" debug="true">Log("debug", keystate)</Binding>
    <Binding name="TEST_OPEN" header="AGAIN" category="AGAIN">this is not lua either</Binding>
</Bindings>"#;

/// `Log(what, keystate)` writes down what runs, `TakeLog()` gives it back.
const CODE: &str = r#"
    BINDING_HEADER_TESTADDON = "Test"
    local log = {}
    function Log(what, keystate) table.insert(log, what .. " " .. tostring(keystate)) end
    function TakeLog()
        local text = table.concat(log, ", ")
        log = {}
        return text
    end
"#;

/// An environment that lists the errors for the error handler in `Handled` and the messages
/// of the client in `Reported`.
fn environment() -> WowLuaEnv {
    let env = WowLuaEnv::new().expect("create Lua environment");
    check(
        &env,
        r#"
        Handled, Reported = {}, {}
        seterrorhandler(function(text) table.insert(Handled, text) end)
        local frame = CreateFrame("Frame")
        frame:RegisterEvent("SCRIPT_ERROR")
        frame:SetScript("OnEvent", function(_, _, kind, text, stack, locals)
            assert(stack == "" and locals == "")
            table.insert(Reported, kind .. " " .. text)
        end)
        "#,
    );
    env
}

fn load(env: &WowLuaEnv) {
    let files = [("Test.lua", CODE), ("Bindings.xml", BINDINGS)];
    test_addon::load(env, "Test.lua\n", &files);
}

#[test]
fn the_commands_of_an_addon_are_listed_after_its_header() {
    let env = environment();
    load(&env);
    check(
        &env,
        r#"
        local rows = {}
        for index = 1, GetNumBindings() do
            local command, category = GetBinding(index)
            if category == "ADDONS" then table.insert(rows, command) end
            assert(category ~= "AGAIN" and command ~= "TEST_DEBUG", command)
        end
        expect("HEADER_TESTADDON,TEST_OPEN,TEST_HELD,TEST_EMPTY,CLICK TestButton:LeftButton,TEST_BAD", table.concat(rows, ","))
        "#,
    );
}

#[test]
fn a_bad_body_is_an_error_and_a_second_declaration_a_message() {
    let env = environment();
    load(&env);
    env.fire_on_update(0.016).expect("next frame");
    check(
        &env,
        r#"
        local click = [=[[string "CLICK TestButton:LeftButton"]:1: '=' expected near 'is']=]
        local bad = [=[[string "TEST_BAD"]:2: '=' expected near 'is']=]
        local again = "Binding TEST_OPEN was attempted to be loaded more than once. Source: Interface/AddOns/TestAddon/Bindings.xml"
        expect(click .. "\n" .. bad, table.concat(Handled, "\n"))
        expect("1 " .. click .. "\n1 " .. bad .. "\n3 " .. again, table.concat(Reported, "\n"))
        "#,
    );
}

#[test]
fn a_key_runs_the_body_of_its_command() {
    let env = environment();
    load(&env);
    check(
        &env,
        r#"
        expect("F7", GetBindingKey("TEST_OPEN"))
        assert(SetBinding("F6", "TEST_HELD") and SetBinding("F", "TEST_BAD"))
        "#,
    );
    let press = |key| env.send_key_press(key, None).expect("press the key");
    press("F7");
    check(&env, "expect('open down', TakeLog())");
    press("F6");
    check(&env, "expect('held down, held up', TakeLog())");
    press("F");
    check(&env, "expect('', TakeLog())");
}

/// The key that a file proposes does not take the key of another command.
#[test]
fn a_default_key_stays_with_the_command_that_has_it() {
    let env = environment();
    check(&env, "assert(SetBinding('F7', 'JUMP'))");
    load(&env);
    check(
        &env,
        r#"
        expect("JUMP", GetBindingAction("F7"))
        assert(select('#', GetBindingKey("TEST_OPEN")) == 0)
        "#,
    );
}

#[test]
fn the_body_of_a_command_runs_as_code_of_its_addon() {
    let env = environment();
    let body = "<Bindings><Binding name=\"TEST_TAINT\">Secure = issecure()</Binding></Bindings>";
    test_addon::load(&env, "", &[("Bindings.xml", body)]);
    check(&env, "assert(SetBinding('F7', 'TEST_TAINT'))");
    env.send_key_press("F7", None).expect("press the key");
    check(&env, "assert(Secure == false)");
}

/// The bindings are there when the addon hears that it is loaded.
#[test]
fn the_bindings_come_before_addon_loaded() {
    let env = environment();
    let root = tempfile::tempdir().expect("temporary folder");
    for (name, bindings) in [("WithBindings", Some(BINDINGS)), ("Without", None)] {
        let folder = root.path().join(name);
        std::fs::create_dir(&folder).expect("addon folder");
        std::fs::write(folder.join(format!("{name}.toc")), "Test.lua\n").expect("addon TOC");
        std::fs::write(folder.join("Test.lua"), CODE).expect("addon file");
        if let Some(bindings) = bindings {
            std::fs::write(folder.join("Bindings.xml"), bindings).expect("binding file");
        }
    }
    env.state().borrow_mut().addon_base_paths = vec![root.path().to_path_buf()];
    check(
        &env,
        r#"
        local events = {}
        local frame = CreateFrame("Frame")
        frame:RegisterEvent("ADDON_LOADED")
        frame:RegisterEvent("UPDATE_BINDINGS")
        frame:SetScript("OnEvent", function(_, event, ...)
            local commands = (GetBindingKey("TEST_OPEN") and "bound" or "unbound")
            table.insert(events, join(event, commands, ...))
        end)
        assert(C_AddOns.LoadAddOn("Without"))
        assert(C_AddOns.LoadAddOn("WithBindings"))
        expect(
            "ADDON_LOADED unbound Without false, UPDATE_BINDINGS bound, ADDON_LOADED bound WithBindings true",
            table.concat(events, ", ")
        )
        "#,
    );
}
