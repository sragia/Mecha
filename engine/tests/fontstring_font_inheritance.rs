//! Explicit FontString properties against the linked Font (issue #89, item 52).

use wow_ui_sim::lua_api::WowLuaEnv;

fn env() -> WowLuaEnv {
    let env = WowLuaEnv::new().unwrap();
    env.exec(
        r#"
        Text = UIParent:CreateFontString()
        Linked = CreateFont("Issue89LinkedFont")
        Linked:SetFont("Fonts\\FRIZQT__.TTF", 20, "")
        Linked:SetJustifyH("CENTER")
        Linked:SetJustifyV("BOTTOM")
        Linked:SetTextColor(0.25, 0.5, 0.75, 1)
        Linked:SetShadowColor(0.5, 0.25, 0, 1)
        Linked:SetShadowOffset(3, -3)
        Linked:SetSpacing(6)
        Linked:SetIndentedWordWrap(true)
        function State()
            local r, g, b = Text:GetTextColor()
            local sr = Text:GetShadowColor()
            local _, height = Text:GetFont()
            return string.format("%d %s %s %.2f %.2f %d %d %s", height + 0.5,
                Text:GetJustifyH(), Text:GetJustifyV(), r, sr,
                (Text:GetShadowOffset()), Text:GetSpacing(),
                tostring(Text:GetIndentedWordWrap()))
        end
        "#,
    )
    .unwrap();
    env
}

fn state_after(env: &WowLuaEnv, script: &str) -> String {
    env.exec(script).unwrap();
    env.eval("return State()").unwrap()
}

#[test]
fn a_font_supplies_every_property_that_is_not_explicit() {
    let state = state_after(&env(), "Text:SetFontObject(Linked)");
    assert_eq!(state, "20 CENTER BOTTOM 0.25 0.50 3 6 true");
}

#[test]
fn each_setter_keeps_only_its_own_property() {
    for (setter, expected) in [
        (
            r#"Text:SetFont("Fonts\\FRIZQT__.TTF", 11, "")"#,
            "11 CENTER BOTTOM 0.25 0.50 3 6 true",
        ),
        (
            r#"Text:SetJustifyH("LEFT")"#,
            "20 LEFT BOTTOM 0.25 0.50 3 6 true",
        ),
        (
            r#"Text:SetJustifyV("TOP")"#,
            "20 CENTER TOP 0.25 0.50 3 6 true",
        ),
        (
            "Text:SetTextColor(1, 0, 0)",
            "20 CENTER BOTTOM 1.00 0.50 3 6 true",
        ),
        ("Text:SetSpacing(2)", "20 CENTER BOTTOM 0.25 0.50 3 2 true"),
        (
            "Text:SetIndentedWordWrap(false)",
            "20 CENTER BOTTOM 0.25 0.50 3 6 false",
        ),
    ] {
        let state = state_after(&env(), &format!("{setter} Text:SetFontObject(Linked)"));
        assert_eq!(state, expected, "{setter}");
    }
}

#[test]
fn shadow_colour_and_offset_share_one_group() {
    let state = state_after(
        &env(),
        "Text:SetShadowOffset(1, -1) Text:SetFontObject(Linked)",
    );
    assert_eq!(state, "20 CENTER BOTTOM 0.25 0.00 1 6 true");
}

#[test]
fn a_font_change_updates_linked_text_except_explicit_properties() {
    let state = state_after(
        &env(),
        r#"Text:SetFontObject(Linked) Text:SetJustifyH("RIGHT")
        Linked:SetJustifyH("LEFT") Linked:SetJustifyV("TOP")
        Linked:SetTextColor(0.75, 0, 0) Linked:SetSpacing(9)"#,
    );
    assert_eq!(state, "20 RIGHT TOP 0.75 0.50 3 9 true");
}

#[test]
fn nil_unlinks_and_keeps_values_and_explicit_properties() {
    let env = env();
    let state = state_after(
        &env,
        r#"Text:SetJustifyH("RIGHT") Text:SetFontObject(Linked)
        Text:SetFontObject(nil) Linked:SetSpacing(9)"#,
    );
    assert_eq!(state, "20 RIGHT BOTTOM 0.25 0.50 3 6 true");
    assert!(
        env.eval::<bool>("return Text:GetFontObject() == nil")
            .unwrap()
    );
    let state = state_after(&env, "Text:SetFontObject(Linked)");
    assert_eq!(state, "20 RIGHT BOTTOM 0.25 0.50 3 9 true");
}

#[test]
fn indented_word_wrap_converts_its_argument() {
    let env = WowLuaEnv::new().unwrap();
    env.exec(
        r#"
        local text = UIParent:CreateFontString(nil, "ARTWORK", "GameFontNormal")
        for _, value in ipairs({ 1, "x", true }) do
            text:SetIndentedWordWrap(false)
            text:SetIndentedWordWrap(value)
            assert(text:GetIndentedWordWrap(), tostring(value))
        end
        text:SetIndentedWordWrap(nil)
        assert(not text:GetIndentedWordWrap())
        "#,
    )
    .unwrap();
}

/// Measured, probe6, for the font and the text colour.
#[test]
fn a_font_follows_its_source_down_to_the_strings() {
    let env = env();
    env.exec(
        r#"
        Child = CreateFont("LiveChildFont")
        Child:SetJustifyH("LEFT")
        Child:SetFontObject(Linked)
        assert(Child:GetFontObject() == Linked)
        Grandchild = CreateFont("LiveGrandchildFont")
        Grandchild:SetFontObject(Child)
        Text:SetFontObject(Grandchild)
        Text:SetText("a line of text")
        assert(State() == "20 LEFT BOTTOM 0.25 0.50 3 6 true", State())
        local width = Text:GetStringWidth()
        Linked:SetFont("Fonts\\FRIZQT__.TTF", 40, "OUTLINE")
        Linked:SetJustifyH("RIGHT")
        Linked:SetTextColor(1, 0.5, 0.75, 1)
        Linked:SetSpacing(2)
        assert(State() == "40 LEFT BOTTOM 1.00 0.50 3 2 true", State())
        assert(select(3, Grandchild:GetFont()) == "OUTLINE")
        assert(Text:GetStringWidth() > width * 1.5)
        "#,
    )
    .unwrap();
}

#[test]
fn a_font_keeps_its_own_properties_and_leaves_an_old_source() {
    let env = env();
    env.exec(
        r#"
        local other = CreateFont("LiveOtherFont")
        other:SetFont("Fonts\\ARIALN.TTF", 9, "")
        local child = CreateFont("LiveOwnFont")
        child:SetFontObject(Linked)
        child:SetFont("Fonts\\ARIALN.TTF", 11, "")
        Linked:SetFont("Fonts\\FRIZQT__.TTF", 40, "")
        assert(select(2, child:GetFont()) == 11)
        local moved = CreateFont("LiveMovedFont")
        moved:SetFontObject(Linked)
        moved:SetFontObject(other)
        assert(select(2, moved:GetFont()) == 9)
        Linked:SetFont("Fonts\\FRIZQT__.TTF", 30, "")
        assert(select(2, moved:GetFont()) == 9)
        assert(not pcall(other.SetFontObject, other, moved))
        "#,
    )
    .unwrap();
}

#[test]
fn a_font_from_xml_follows_its_parent() {
    let env = env();
    let directory = tempfile::tempdir().unwrap();
    std::fs::write(directory.path().join("LiveXml.toc"), "## Interface: 120200\nLive.xml\n").unwrap();
    std::fs::write(
        directory.path().join("Live.xml"),
        r#"<Ui>
            <Font name="LiveXmlBase" font="Fonts\FRIZQT__.TTF" height="12" virtual="true">
                <Color r="1" g="0" b="0"/>
            </Font>
            <Font name="LiveXmlPlain" inherits="LiveXmlBase" virtual="true"/>
            <Font name="LiveXmlHeight" inherits="LiveXmlBase" height="30" spacing="4" virtual="true">
                <Color r="0" g="1" b="0"/>
            </Font>
        </Ui>"#,
    )
    .unwrap();
    wow_ui_sim::loader::load_addon(&env.loader_env(), &directory.path().join("LiveXml.toc"))
        .unwrap();
    env.exec(
        r#"
        assert(LiveXmlPlain:GetFontObject() == LiveXmlBase)
        LiveXmlBase:SetFont("Fonts\\ARIALN.TTF", 16, "OUTLINE")
        LiveXmlBase:SetTextColor(0, 0, 1)
        local path, height, flags = LiveXmlPlain:GetFont()
        assert(path == "Fonts\\ARIALN.TTF" and height == 16 and flags == "OUTLINE")
        assert(select(3, LiveXmlPlain:GetTextColor()) == 1)
        path, height = LiveXmlHeight:GetFont()
        assert(path == "Fonts\\ARIALN.TTF" and height == 30, height)
        assert(select(2, LiveXmlHeight:GetTextColor()) == 1 and LiveXmlHeight:GetSpacing() == 4)
        "#,
    )
    .unwrap();
}

/// Measured, probe6, for the EditBox. INFERRED: own properties and the message frame.
#[test]
fn text_widgets_follow_their_font() {
    env()
        .exec(
            r#"
            for _, kind in ipairs({ "EditBox", "MessageFrame" }) do
                Linked:SetFont("Fonts\\FRIZQT__.TTF", 20, "")
                Linked:SetTextColor(1, 0, 0)
                local plain = CreateFrame(kind, nil, UIParent)
                plain:SetFontObject(Linked)
                local own = CreateFrame(kind, nil, UIParent)
                own:SetFontObject(Linked)
                own:SetFont("Fonts\\FRIZQT__.TTF", 9, "")
                Linked:SetFont("Fonts\\ARIALN.TTF", 30, "OUTLINE")
                Linked:SetTextColor(0, 1, 0)
                local path, height, flags = plain:GetFont()
                assert(path == "Fonts\\ARIALN.TTF" and height == 30 and flags == "OUTLINE", kind)
                assert(select(2, own:GetFont()) == 9, kind)
                assert(select(2, plain:GetTextColor()) == 1 and select(2, own:GetTextColor()) == 1, kind)
            end
            "#,
        )
        .unwrap();
}
