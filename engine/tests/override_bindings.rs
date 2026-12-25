//! Override bindings: each owner frame has its own set, and `isPriority` ranks owners.
//!
//! See `docs/specs/override-bindings.md`.

use wow_ui_sim::lua_api::WowLuaEnv;

/// Two owner frames, and `F9` bound to a click of `Base`.
fn env() -> WowLuaEnv {
    let env = WowLuaEnv::new().expect("WowLuaEnv init");
    env.exec(
        r#"
        clicked = {}
        for _, name in ipairs({ "Base", "First", "Second" }) do
            local button = CreateFrame("Button", name, UIParent)
            button:SetScript("OnClick", function(self)
                table.insert(clicked, self:GetName())
            end)
        end
        ownerA = CreateFrame("Frame")
        ownerB = CreateFrame("Frame")
        SetBindingClick("F9", "Base")
        "#,
    )
    .expect("create buttons and owners");
    env
}

/// Press `F9`; return the clicked button and the reported override action.
fn press(env: &WowLuaEnv) -> (String, String) {
    env.send_key_press("F9", None).expect("press F9");
    env.eval(
        r#"
        local seen = table.concat(clicked, ",")
        clicked = {}
        return seen, GetBindingAction("F9", true)
        "#,
    )
    .expect("read the click log")
}

fn click_of(button: &str) -> (String, String) {
    (button.to_string(), format!("CLICK {button}:LeftButton"))
}

#[test]
fn clear_removes_only_the_overrides_of_that_owner() {
    let env = env();
    env.exec(
        r#"
        SetOverrideBindingClick(ownerA, false, "F9", "First")
        SetOverrideBindingClick(ownerB, false, "F9", "Second")
        "#,
    )
    .unwrap();
    assert_eq!(press(&env), click_of("Second"));

    env.exec("ClearOverrideBindings(ownerB)").unwrap();
    assert_eq!(press(&env), click_of("First"));

    env.exec("ClearOverrideBindings(ownerA)").unwrap();
    assert_eq!(press(&env), click_of("Base"));
}

#[test]
fn priority_override_beats_a_later_normal_override() {
    let env = env();
    env.exec(
        r#"
        SetOverrideBindingClick(ownerA, true, "F9", "First")
        SetOverrideBindingClick(ownerB, false, "F9", "Second")
        "#,
    )
    .unwrap();
    assert_eq!(press(&env), click_of("First"));

    env.exec(r#"SetOverrideBindingClick(ownerB, true, "F9", "Second")"#)
        .unwrap();
    assert_eq!(press(&env), click_of("Second"));

    env.exec("ClearOverrideBindings(ownerB)").unwrap();
    assert_eq!(press(&env), click_of("First"));
}

#[test]
fn an_owner_replaces_and_removes_only_its_own_override() {
    let env = env();
    env.exec(
        r#"
        SetOverrideBindingClick(ownerA, false, "F9", "First")
        SetOverrideBindingClick(ownerB, false, "F9", "Second")
        SetOverrideBindingClick(ownerA, false, "F9", "First")
        "#,
    )
    .unwrap();
    assert_eq!(press(&env), click_of("First"), "last set wins");

    // `HANDLE:ClearBinding` passes isPriority true for any override of the owner.
    env.exec(r#"SetOverrideBinding(ownerA, true, "F9", nil)"#)
        .unwrap();
    assert_eq!(press(&env), click_of("Second"));

    env.exec(r#"SetOverrideBinding(ownerB, false, "F9", "")"#)
        .unwrap();
    assert_eq!(press(&env), click_of("Base"));
}

#[test]
fn every_override_setter_belongs_to_its_owner() {
    let setters = [
        (r#"SetOverrideBinding(ownerA, false, "F9", "JUMP")"#, "JUMP"),
        (
            r#"SetOverrideBindingClick(ownerA, false, "F9", "First")"#,
            "CLICK First:LeftButton",
        ),
        (
            r#"SetOverrideBindingSpell(ownerA, false, "F9", "Fireball")"#,
            "SPELL Fireball",
        ),
        (
            r#"SetOverrideBindingItem(ownerA, false, "F9", "Hearthstone")"#,
            "ITEM Hearthstone",
        ),
        (
            r#"SetOverrideBindingMacro(ownerA, false, "F9", "Greet")"#,
            "MACRO Greet",
        ),
    ];
    let env = env();
    for (setter, expected) in setters {
        env.exec(&format!("{setter}; ClearOverrideBindings(ownerB)"))
            .unwrap();
        let kept: String = env.eval("return GetBindingAction('F9', true)").unwrap();
        assert_eq!(kept, expected, "{setter}");

        env.exec("ClearOverrideBindings(ownerA)").unwrap();
        assert_eq!(press(&env), click_of("Base"), "{setter}");
    }
}

/// Action bar addons (Dominos, Bartender4) bind the keys of a command to their own buttons and ask
/// for the keys of the command again after that, for the texts on the buttons.
#[test]
fn get_binding_key_knows_the_normal_bindings_only() {
    let env = env();
    env.exec(
        r##"
        assert(SetBinding("F10", "JUMP"))
        SetOverrideBindingClick(ownerA, false, "F10", "First")
        assert(GetBindingAction("F10", true) == "CLICK First:LeftButton")
        assert(GetBindingKey("CLICK First:LeftButton") == nil)
        for index = 1, select("#", GetBindingKey("JUMP")) do
            if select(index, GetBindingKey("JUMP")) == "F10" then return end
        end
        error("F10 still belongs to JUMP")
        "##,
    )
    .unwrap();
}

/// Action bar addons rewrite their overrides from `UPDATE_BINDINGS`, so the
/// override functions must not fire that event again.
#[test]
fn override_changes_do_not_fire_update_bindings() {
    let env = env();
    env.exec(
        r#"
        updates = 0
        ownerA:RegisterEvent("UPDATE_BINDINGS")
        ownerA:SetScript("OnEvent", function(self)
            updates = updates + 1
            ClearOverrideBindings(self)
            SetOverrideBindingClick(self, false, "F9", "First")
        end)
        SetBinding("F10", "JUMP")
        "#,
    )
    .unwrap();

    assert_eq!(env.eval::<f64>("return updates").unwrap(), 1.0);
    assert_eq!(press(&env), click_of("First"));
}

#[test]
fn spell_item_and_macro_setters_store_numbers_as_lua_text() {
    let env = WowLuaEnv::new().expect("WowLuaEnv init");
    env.exec("owner = CreateFrame('Frame', nil, UIParent)")
        .unwrap();
    for (call, action) in [
        (
            "SetOverrideBindingSpell(owner, false, 'F9', 123)",
            "SPELL 123",
        ),
        (
            "SetOverrideBindingItem(owner, false, 'F9', 6948)",
            "ITEM 6948",
        ),
        ("SetOverrideBindingMacro(owner, false, 'F9', 1)", "MACRO 1"),
        (
            "SetOverrideBindingSpell(owner, false, 'F9', 0.1 + 0.2)",
            "SPELL 0.3",
        ),
    ] {
        env.exec(call).unwrap();
        let stored: String = env.eval("return GetBindingAction('F9', true)").unwrap();
        assert_eq!(stored, action, "{call}");
    }

    env.exec("ClearOverrideBindings(owner); SetBindingSpell('F9', 0.1 + 0.2)")
        .unwrap();
    let stored: String = env.eval("return GetBindingAction('F9')").unwrap();
    assert_eq!(stored, "SPELL 0.3");
}
