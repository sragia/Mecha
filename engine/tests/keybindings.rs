//! `SetBinding` / `GetBindingKey` / `GetBindingAction` / override
//! bindings round-trip through `SimState.keybindings`.
//!
//! The commands come from the binding files of the interface and of the addons. An
//! environment without an interface has the simulator's own list of commands instead.

use wow_ui_sim::lua_api::WowLuaEnv;

fn env() -> WowLuaEnv {
    WowLuaEnv::new().expect("WowLuaEnv init")
}

#[test]
fn unknown_commands_and_free_keys_have_no_binding() {
    let env = env();
    let (keys, action, num): (i64, String, i64) = env
        .eval(
            r##"
            local action = GetBindingAction("CTRL-ALT-F12")
            return select("#", GetBindingKey("NOSUCHCOMMAND")), action, GetNumBindings()
            "##,
        )
        .unwrap();
    assert_eq!(keys, 0);
    assert_eq!(action, "");
    if cfg!(feature = "client-wrath") {
        // `FrameXML/Bindings.xml` supplies the Wrath actions; this environment has no UI.
        assert_eq!(num, 0);
    } else {
        assert!(num > 0, "binding registry should expose default actions");
    }
}

#[test]
fn set_binding_round_trips_key_and_action() {
    let env = env();
    let (k1, action): (Option<String>, String) = env
        .eval(
            r#"
            SetBinding("SPACE", "JUMP")
            -- NUMPAD0 jumps too; the key that was bound last comes last.
            return select(-1, GetBindingKey("JUMP")), GetBindingAction("SPACE")
            "#,
        )
        .unwrap();
    assert_eq!(k1.as_deref(), Some("SPACE"));
    assert_eq!(action, "JUMP");
}

#[test]
fn every_key_of_a_command_is_returned_in_the_order_of_binding() {
    let keys: String = env()
        .eval(
            r#"
            SetBinding("SPACE", "TESTCOMMAND")
            SetBinding("X", "TESTCOMMAND")
            SetBinding("Y", "TESTCOMMAND")
            return table.concat({ GetBindingKey("TESTCOMMAND") }, " ")
            "#,
        )
        .unwrap();
    assert_eq!(keys, "SPACE X Y");
}

#[test]
fn set_binding_with_empty_action_unbinds_key() {
    let env = env();
    let action: String = env
        .eval(
            r#"
            SetBinding("SPACE", "JUMP")
            SetBinding("SPACE", "")
            return GetBindingAction("SPACE")
            "#,
        )
        .unwrap();
    assert_eq!(action, "");
}

#[test]
fn set_binding_same_key_replaces_action() {
    let env = env();
    let action: String = env
        .eval(
            r#"
            SetBinding("SPACE", "JUMP")
            SetBinding("SPACE", "TOGGLEAUTORUN")
            return GetBindingAction("SPACE")
            "#,
        )
        .unwrap();
    assert_eq!(action, "TOGGLEAUTORUN");
}

#[test]
fn get_binding_key_for_action_returns_first_match() {
    let env = env();
    let k: Option<String> = env
        .eval(
            r#"
            SetBinding("SPACE", "TESTCOMMAND")
            SetBinding("X", "TESTCOMMAND")
            return GetBindingKeyForAction("TESTCOMMAND")
            "#,
        )
        .unwrap();
    assert_eq!(k.as_deref(), Some("SPACE"));
}

// Wrath lists the rows of its Bindings.xml: tests/wrath_key_bindings.rs.
#[cfg(not(feature = "client-wrath"))]
#[test]
fn get_num_bindings_counts_user_set_entries() {
    let env = env();
    let (base_count, after_count): (i64, i64) = env
        .eval(
            r#"
            -- Commands that the simulator does not know become rows when they have a key.
            local baseCount = GetNumBindings()
            SetBinding("CTRL-F23", "ACTIONA")
            SetBinding("CTRL-F24", "ACTIONB")
            SetBinding("CTRL-F23", "") -- unbind
            return baseCount, GetNumBindings()
            "#,
        )
        .unwrap();
    assert_eq!(after_count, base_count + 1);
}

// Wrath lists the rows of its Bindings.xml: tests/wrath_key_bindings.rs.
#[cfg(not(feature = "client-wrath"))]
#[test]
fn get_binding_returns_1_indexed_pair() {
    let env = env();
    let (a1, k1, a2, k2): (String, String, String, String) = env
        .eval(
            r#"
            SetBinding("A", "ACTIONA")
            SetBinding("B", "ACTIONB")
            local act1, cat1, key1 = GetBinding(C_KeyBindings.GetBindingIndex("ACTIONA"))
            local act2, cat2, key2 = GetBinding(C_KeyBindings.GetBindingIndex("ACTIONB"))
            assert(cat1 == "BINDING_HEADER_OTHER" and cat2 == "BINDING_HEADER_OTHER")
            return act1, key1, act2, key2
            "#,
        )
        .unwrap();
    assert_eq!((a1.as_str(), k1.as_str()), ("ACTIONA", "A"));
    assert_eq!((a2.as_str(), k2.as_str()), ("ACTIONB", "B"));
}

#[test]
fn an_override_counts_only_for_those_who_ask_for_it() {
    let env = env();
    let (without, with, keys): (String, String, String) = env
        .eval(
            r#"
            SetBinding("SPACE", "TESTCOMMAND")
            SetOverrideBinding(UIParent, false, "SPACE", "TOGGLEAUTORUN")
            SetOverrideBinding(UIParent, false, "X", "TESTCOMMAND")
            return GetBindingAction("SPACE"), GetBindingAction("SPACE", true),
                table.concat({ GetBindingKey("TESTCOMMAND") }, " ")
            "#,
        )
        .unwrap();
    assert_eq!(without, "TESTCOMMAND");
    assert_eq!(with, "TOGGLEAUTORUN");
    assert_eq!(keys, "SPACE", "an override is no key of its command");

    // Only the boolean `true` includes overrides.
    for second in ["", ", false", ", 1", ", 'x'"] {
        let normal: String = env
            .eval(&format!("return GetBindingAction('SPACE'{second})"))
            .unwrap();
        assert_eq!(normal, "TESTCOMMAND", "GetBindingAction(key{second})");
    }
}

#[test]
fn a_frame_clears_only_its_own_overrides() {
    let (first, cleared, priority): (String, String, String) = env()
        .eval(
            r#"
            local a, b = CreateFrame("Frame"), CreateFrame("Frame")
            SetBinding("SPACE", "TESTCOMMAND")
            SetOverrideBinding(a, true, "SPACE", "FIRST")
            SetOverrideBinding(b, false, "SPACE", "SECOND")
            local first = GetBindingAction("SPACE", true)
            ClearOverrideBindings(a)
            local second = GetBindingAction("SPACE", true)
            SetOverrideBinding(b, false, "SPACE")
            return first, second, GetBindingAction("SPACE", true)
            "#,
        )
        .unwrap();
    assert_eq!(first, "FIRST", "a priority override wins over a newer one");
    assert_eq!(cleared, "SECOND");
    assert_eq!(
        priority, "TESTCOMMAND",
        "without a command the override ends"
    );
}

#[test]
fn update_bindings_follows_a_change_of_keys_but_not_of_overrides() {
    let (bound, overridden): (i64, i64) = env()
        .eval(
            r#"
            local count = 0
            local frame = CreateFrame("Frame")
            frame:RegisterEvent("UPDATE_BINDINGS")
            frame:SetScript("OnEvent", function() count = count + 1 end)
            SetBinding("SPACE", "TESTCOMMAND")
            local bound = count
            SetOverrideBinding(frame, false, "SPACE", "OTHERCOMMAND")
            ClearOverrideBindings(frame)
            return bound, count
            "#,
        )
        .unwrap();
    assert_eq!((bound, overridden), (1, 1));
}

#[test]
fn set_binding_click_encodes_click_action() {
    let env = env();
    let action: String = env
        .eval(
            r#"
            SetBindingClick("F1", "MyButton")
            return GetBindingAction("F1")
            "#,
        )
        .unwrap();
    assert_eq!(action, "CLICK MyButton:LeftButton");
}

#[test]
fn set_binding_spell_encodes_spell_action() {
    let env = env();
    let action: String = env
        .eval(
            r#"
            SetBindingSpell("F2", "Fireball")
            return GetBindingAction("F2")
            "#,
        )
        .unwrap();
    assert_eq!(action, "SPELL Fireball");
}

#[test]
fn set_binding_returns_false_on_empty_key() {
    let env = env();
    let ok: bool = env.eval(r#"return SetBinding("", "JUMP")"#).unwrap();
    assert!(!ok);
}

#[test]
fn saving_and_loading_bindings_does_not_error() {
    let env = env();
    let ok: bool = env
        .eval(
            r#"
            SaveBindings(1)
            LoadBindings(1)
            return true
            "#,
        )
        .unwrap();
    assert!(ok);
}

#[cfg(feature = "retail-12-2-0")]
#[test]
fn a_character_has_keys_of_its_own_after_saving_them() {
    let steps: String = env()
        .eval(
            r#"
            local steps = {}
            local function step()
                steps[#steps + 1] = GetCurrentBindingSet() .. GetBindingAction("F5", false)
            end
            SetBinding("F5", "ACCOUNTCOMMAND")
            SaveBindings(Enum.BindingSet.Account)
            step()
            SetBinding("F5", "CHARACTERCOMMAND")
            SaveBindings(Enum.BindingSet.Character)
            step()
            LoadBindings(Enum.BindingSet.Account)
            step()
            LoadBindings(Enum.BindingSet.Current)
            step()
            LoadBindings(Enum.BindingSet.Default)
            step()
            return table.concat(steps, " ")
            "#,
        )
        .unwrap();
    assert_eq!(
        steps,
        "1ACCOUNTCOMMAND 2CHARACTERCOMMAND 2ACCOUNTCOMMAND 2CHARACTERCOMMAND 2TARGETPARTYMEMBER4"
    );
}

#[cfg(feature = "retail-12-2-0")]
#[test]
fn a_new_character_has_the_keys_of_the_client() {
    let keys: String = env()
        .eval(
            r#"
            local keys = {}
            for _, command in ipairs({ "JUMP", "TOGGLEBACKPACK", "TOGGLEACHIEVEMENT", "OPENCHAT" }) do
                keys[#keys + 1] = command .. "=" .. tostring((GetBindingKey(command)))
            end
            return table.concat(keys, " ")
            "#,
        )
        .unwrap();
    assert_eq!(
        keys,
        "JUMP=SPACE TOGGLEBACKPACK=SHIFT-B TOGGLEACHIEVEMENT=Y OPENCHAT=ENTER"
    );
}

#[test]
fn explicit_unbind_blocks_default_key_dispatch() {
    let env = env();
    env.exec(r#"SetBinding("F1", "")"#).unwrap();

    env.send_key_press("F1", None).unwrap();
    let has_target: bool = env.eval("return UnitExists('target')").unwrap();

    assert!(!has_target, "explicit unbind should shadow the F1 default");
}

#[cfg(any(
    feature = "client-wrath",
    feature = "client-era",
    feature = "client-anniversary"
))]
#[test]
fn profession_book_binding_is_not_listed() {
    let env = env();
    env.exec(
        r#"
        for index = 1, GetNumBindings() do
            assert(GetBinding(index) ~= "TOGGLEPROFESSIONBOOK")
        end
        "#,
    )
    .unwrap();
}

// Mists calls another function: `classic_named_bindings.rs`.
#[cfg(any(
    feature = "client-retail",
    feature = "client-ptr",
    feature = "client-wowforever"
))]
#[test]
fn profession_book_binding_dispatches_registered_toggle() {
    let env = env();
    env.exec(
        r#"
        __profession_toggle_count = 0
        function ToggleProfessionsBook()
            __profession_toggle_count = __profession_toggle_count + 1
        end
        SetBinding("ALT-P", "TOGGLEPROFESSIONBOOK")
        "#,
    )
    .unwrap();

    env.send_key_press("ALT-P", None).unwrap();
    let count: i32 = env.eval("return __profession_toggle_count").unwrap();

    assert_eq!(
        count, 1,
        "TOGGLEPROFESSIONBOOK keybind should dispatch ToggleProfessionsBook()"
    );
}

#[test]
fn social_binding_dispatches_friends_panel_toggle() {
    let env = env();
    env.exec(
        r#"
        CreateFrame("Frame", "FriendsFrame")
        FriendsFrame:Hide()
        SetBinding("S", "TOGGLESOCIAL")
        "#,
    )
    .unwrap();

    env.send_key_press("S", None).unwrap();
    let shown: bool = env.eval("return FriendsFrame:IsShown()").unwrap();

    assert!(shown, "TOGGLESOCIAL keybind should show FriendsFrame");
}

// Wrath lists the rows of its Bindings.xml: tests/wrath_key_bindings.rs.
#[cfg(not(feature = "client-wrath"))]
#[test]
fn c_keybindings_index_resolves_registry_rows() {
    let env = env();
    let (has_index, action, category, key, custom_type_is_nil, tags_empty): (
        bool,
        String,
        String,
        Option<String>,
        bool,
        bool,
    ) = env
        .eval(
            r#"
            local index = C_KeyBindings.GetBindingIndex("INTERACTTARGET")
            local action, category, key = GetBinding(index)
            local tags = C_KeyBindings.GetSearchTagsForAction(action)
            return type(index) == "number",
                   action,
                   category,
                   key,
                   C_KeyBindings.GetCustomBindingType(index) == nil,
                   tags == nil or #tags == 0
            "#,
        )
        .unwrap();

    assert!(
        has_index,
        "C_KeyBindings should return concrete registry indexes"
    );
    assert_eq!(action, "INTERACTTARGET");
    assert_eq!(category, "BINDING_HEADER_TARGETING");
    assert_eq!(key.as_deref(), Some("F"));
    assert!(custom_type_is_nil);
    assert!(tags_empty);
}

const MODIFIED_CLICKS_LUA: &str = r#"
    local before = GetModifiedClick("SELFCAST")
    local focus = GetModifiedClick("FOCUSCAST")
    local autoLoot = GetModifiedClick("AUTOLOOTTOGGLE")
    SetModifiedClick("SELFCAST", "CTRL")
    return before, focus, autoLoot, GetModifiedClick("SELFCAST"),
           GetModifiedClick("UNKNOWN_ACTION")
"#;

/// VERIFIED (Retail 12.1.5.70688, pr46-49 decomp answers): `GetModifiedClick`
/// returns one nil for an unknown action; b0718ad9c2 models that on Retail.
const UNKNOWN_MODIFIED_CLICK: Option<&str> = if cfg!(feature = "retail-12-1-5") {
    None
} else {
    Some("NONE")
};

// loader/addon.rs:537 loads selected Bindings XML defaults; Forever
// Bindings_Camelot.xml:1533, Bindings_Mists.xml:1603 and Bindings_Vanilla.xml:1465
// supply SELFCAST=ALT, not the bare environment. Wrath has no such XML file.
#[cfg(not(feature = "client-wrath"))]
fn modified_click_env() -> WowLuaEnv {
    let (env, loaded) = crate::common::blizzard_addon_harness::build_blizzard_addon_closure_env(
        &crate::common::blizzard_addon_harness::blizzard_ui_dir(),
        &["Blizzard_FrameXML"],
        &[],
    );
    assert!(loaded.iter().any(|name| name == "Blizzard_FrameXML"));
    env
}

#[cfg(feature = "client-wrath")]
fn modified_click_env() -> WowLuaEnv {
    env()
}

#[test]
fn modified_clicks_round_trip_through_runtime_surface() {
    type Clicks = (String, String, String, String, Option<String>);
    let (self_cast, focus_cast, auto_loot, updated_self_cast, unknown): Clicks =
        modified_click_env().eval(MODIFIED_CLICKS_LUA).unwrap();

    assert_eq!(self_cast, "ALT");
    assert_eq!(focus_cast, "NONE");
    assert_eq!(auto_loot, "SHIFT");
    assert_eq!(updated_self_cast, "CTRL");
    assert_eq!(unknown.as_deref(), UNKNOWN_MODIFIED_CLICK);
}

#[cfg(any(feature = "client-retail", feature = "client-wowforever"))]
const SETTINGS_BINDING_ROWS: &str = r#"
    local category = Settings.GetCategory(Settings.KEYBINDINGS_CATEGORY_ID)
    SettingsPanel:Open()
    SettingsPanel:SelectCategory(category, true)
    local layout = SettingsPanel:GetLayout(category)
    local function check(action, expectedCategory, key1, key2)
        local idx = C_KeyBindings.GetBindingIndex(action)
        for _, initializer in ipairs(layout:GetInitializers()) do
            local data = initializer.data
            for _, entry in ipairs(data and data.bindingsCategories or {}) do
                if entry[1] == idx then
                    assert(data.name == expectedCategory, tostring(data.name))
                    local row = CreateFrame('Frame', nil, SettingsPanel, 'KeyBindingFrameBindingTemplate')
                    row:Init({data={bindingIndex=idx}})
                    assert(row.Label:GetText() == GetBindingName(action))
                    assert(row.Button1:GetText() == key1, row.Button1:GetText())
                    assert(row.Button2:GetText() == key2, row.Button2:GetText())
                    row:Hide()
                    return
                end
            end
        end
        error('No Settings section for ' .. action)
    end
    for _, action in ipairs({ 'OPENCHAT', 'TOGGLEBACKPACK' }) do
        for _, key in ipairs({ GetBindingKey(action) }) do SetBinding(key) end
    end
    assert(SetBinding('CTRL-F1', 'OPENCHAT'))
    assert(SetBinding('CTRL-F2', 'OPENCHAT'))
    assert(SetBinding('ALT-F1', 'TOGGLEBACKPACK'))
    assert(SetBinding('ALT-F2', 'TOGGLEBACKPACK'))
    check('OPENCHAT', BINDING_HEADER_CHAT, 'CTRL-F1', 'CTRL-F2')
    check('TOGGLEBACKPACK', BINDING_HEADER_INTERFACE, 'ALT-F1', 'ALT-F2')
"#;

#[cfg(any(feature = "client-retail", feature = "client-wowforever"))]
#[test]
fn settings_binding_sections_show_categories_and_two_keys() {
    let env = crate::common::panel_fixtures::setup_env();
    env.exec(SETTINGS_BINDING_ROWS).unwrap();
}
