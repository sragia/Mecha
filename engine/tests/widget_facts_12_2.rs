//! Widgets of the 12.2 client: their start values, methods and script handlers as the
//! wowless project recorded them in the real client, and what XML can set.
#![cfg(feature = "retail-12-2-0")]

use wow_ui_sim::lua_api::WowLuaEnv;

fn environment() -> WowLuaEnv {
    WowLuaEnv::new().expect("create Lua environment")
}

fn run(env: &WowLuaEnv, script: &str) {
    env.eval::<()>(script).expect("client behaviour");
}

fn load_xml(env: &WowLuaEnv, xml: &str) {
    let addon = tempfile::tempdir().unwrap();
    let toc = addon.path().join("Facts.toc");
    std::fs::write(&toc, "## Title: Facts\nFacts.xml\n").unwrap();
    std::fs::write(addon.path().join("Facts.xml"), format!("<Ui>{xml}</Ui>")).unwrap();
    let result = wow_ui_sim::loader::load_addon(&env.loader_env(), &toc).expect("load XML");
    assert!(result.warnings.is_empty(), "{:?}", result.warnings);
}

/// `expect(object, "GetValue", 1, 2)` compares the results of a getter.
const EXPECT: &str = r##"
    local function expect(object, method, ...)
        local got, want = { object[method](object) }, { ... }
        for index = 1, select("#", ...) do
            local a, b = got[index], want[index]
            local same = a == b or type(a) == "number" and type(b) == "number" and math.abs(a - b) < 1e-4
            assert(same, ("%s:%s %d: %s, not %s"):format(object:GetObjectType(), method, index, tostring(a), tostring(b)))
        end
    end
"##;

fn check(env: &WowLuaEnv, script: &str) {
    run(env, &format!("{EXPECT}{script}"));
}

#[test]
fn new_widgets_have_the_start_values_of_the_client() {
    check(
        &environment(),
        r#"
        local bar = CreateFrame("StatusBar")
        expect(bar, "GetMinMaxValues", 0, 0)
        expect(bar, "GetOrientation", "HORIZONTAL")
        local slider = CreateFrame("Slider")
        expect(slider, "GetMinMaxValues", 0, 0)
        expect(slider, "GetValueStep", 0.001)
        expect(slider, "GetStepsPerPage", 0)
        expect(slider, "GetOrientation", "VERTICAL")
        local cooldown = CreateFrame("Cooldown")
        expect(cooldown, "GetDrawEdge", true)
        expect(cooldown, "GetEdgeScale", math.sqrt(2))
        expect(cooldown, "GetMinimumCountdownDuration", 2000)
        expect(CreateFrame("ColorSelect"), "IsMouseClickEnabled", true)
        expect(CreateFrame("SimpleHTML"), "IsMouseClickEnabled", false)
        expect(CreateFrame("GameTooltip"), "GetFrameStrata", "MEDIUM")
        expect(CreateFrame("Frame"), "GetResizeBounds", 0, 0, 0, 0)
        expect(UIParent:CreateLine(), "GetThickness", 4)
        "#,
    );
}

#[test]
fn a_new_edit_box_takes_the_focus_unless_told_otherwise() {
    let env = environment();
    check(
        &env,
        r#"
        quiet, eager = CreateFrame("EditBox", nil, UIParent), CreateFrame("EditBox", nil, UIParent)
        expect(eager, "IsAutoFocus", true)
        quiet:SetAutoFocus(false)
        "#,
    );
    env.fire_on_update(0.01).unwrap();
    run(&env, "assert(eager:HasFocus() and not quiet:HasFocus())");
}

#[test]
fn animations_start_at_zero_in_lua_and_at_one_in_xml() {
    let env = environment();
    load_xml(
        &env,
        r#"<Frame name="FactsAnimated" parent="UIParent"><Animations>
            <AnimationGroup parentKey="Group">
                <Alpha parentKey="Fade" duration="1"/>
                <Rotation parentKey="Turn" duration="1" degrees="90"/>
                <FlipBook parentKey="Flip" duration="1" flipBookFrameWidth="16" flipBookFrameHeight="8"/>
                <RadialProgress parentKey="Radial" duration="1" fromPercent="0.25" toPercent="0.75"/>
            </AnimationGroup></Animations></Frame>"#,
    );
    check(
        &env,
        r#"
        local group = FactsAnimated.Group
        expect(group.Fade, "GetOrder", 1)
        expect(group.Fade, "GetFromAlpha", 0)
        expect(group.Fade, "GetToAlpha", 1)
        expect(group.Turn, "GetDegrees", 90)
        expect(group.Flip, "GetFlipBookFrameWidth", 16)
        expect(group.Flip, "GetFlipBookFrameHeight", 8)
        expect(group.Radial, "GetFromPercent", 0.25)
        expect(group.Radial, "GetToPercent", 0.75)
        local fade = FactsAnimated:CreateAnimationGroup():CreateAnimation("Alpha")
        expect(fade, "GetOrder", 0)
        expect(fade, "GetToAlpha", 0)
        "#,
    );
}

#[test]
fn enumerate_frames_lists_frames_and_no_regions() {
    run(
        &environment(),
        r#"
        local parent = CreateFrame("Frame", nil, UIParent)
        parent:CreateTexture()
        parent:CreateFontString()
        parent:CreateAnimationGroup():CreateAnimation("Alpha")
        local child, found = CreateFrame("Button", nil, parent), false
        local frame = EnumerateFrames()
        while frame do
            assert(frame:IsObjectType("Frame"), frame:GetObjectType())
            found = found or frame == child
            frame = EnumerateFrames(frame)
        end
        assert(found)
        "#,
    );
}

#[test]
fn a_font_string_keeps_its_line_limit() {
    check(
        &environment(),
        r#"
        local text = UIParent:CreateFontString()
        expect(text, "GetMaxLines", 0)
        text:SetMaxLines(2)
        expect(text, "GetMaxLines", 2)
        "#,
    );
}

#[test]
fn a_widget_has_the_methods_and_handlers_of_its_type_only() {
    run(
        &environment(),
        r#"
        local frame, button, bar = CreateFrame("Frame"), CreateFrame("Button"), CreateFrame("StatusBar")
        assert(not frame.SetText and button.SetText and not button.SetMinMaxValues and not bar.SetText)
        assert(button:HasScript("OnDoubleClick") and not frame:HasScript("OnDoubleClick"))
        assert(not pcall(frame.SetScript, frame, "OnClick", print))
        assert(not frame.CreateFrame and not frame:CreateTexture().CreateTexture)
        "#,
    );
}

#[test]
fn the_simulator_brings_no_frames_of_blizzard_addons() {
    run(
        &environment(),
        r#"
        assert(UIParent and WorldFrame)
        for _, name in ipairs({ "GameTooltip", "Minimap", "ObjectiveTrackerFrame", "InterfaceOptionsFrame", "BuffFrame" }) do
            assert(_G[name] == nil, name)
        end
        "#,
    );
}

#[test]
fn children_of_runtime_templates_get_the_mixin_of_their_intrinsic() {
    let env = environment();
    env.exec("FactsMixin = { Answer = function() return 42 end }")
        .unwrap();
    load_xml(
        &env,
        r#"<Frame name="FactsIntrinsic" intrinsic="true" mixin="FactsMixin"/>
           <Frame name="FactsTemplate" virtual="true"><Frames>
               <FactsIntrinsic parentKey="Inner"/>
           </Frames></Frame>"#,
    );
    run(
        &env,
        r#"
        local frame = CreateFrame("Frame", nil, UIParent, "FactsTemplate")
        assert(frame.Inner:Answer() == 42)
        assert(CreateFrame("FactsIntrinsic"):Answer() == 42)
        "#,
    );
}

/// The same attributes on a frame, on an instance of a template and on a template's child.
#[test]
fn xml_attributes_count_wherever_they_are_written() {
    let env = environment();
    let frame = r#"movable="true" resizable="true" ignoreParentAlpha="true" clipChildren="true"
        hyperlinksEnabled="true" enableMouseMotion="true" frameStrata="HIGH" alpha="0.5" id="12""#;
    let regions = r#"<Layers><Layer level="OVERLAY">
        <Texture parentKey="Picture" alphaMode="ADD" desaturated="true" horizTile="true" rotation="90" ignoreParentAlpha="true"/>
        <FontString parentKey="Label" maxLines="2" wordwrap="false" spacing="3" justifyH="RIGHT" ignoreParentAlpha="true"/>
        <Line parentKey="Edge" thickness="7"/>
    </Layer></Layers>"#;
    load_xml(
        &env,
        &format!(
            r#"<Frame name="FactsDirect" parent="UIParent" {frame}>{regions}</Frame>
            <Frame name="FactsAttributes" virtual="true" {frame}>{regions}</Frame>
            <Frame name="FactsInstance" parent="UIParent" inherits="FactsAttributes"/>
            <Frame name="FactsHolder" virtual="true"><Frames><Frame parentKey="Inner" {frame}>{regions}</Frame></Frames></Frame>"#
        ),
    );
    check(
        &env,
        r#"
        local created = CreateFrame("Frame", nil, UIParent, "FactsAttributes")
        local holder = CreateFrame("Frame", nil, UIParent, "FactsHolder")
        for _, frame in ipairs({ FactsDirect, FactsInstance, created, holder.Inner }) do
            for _, method in ipairs({ "IsMovable", "IsResizable", "IsIgnoringParentAlpha", "DoesClipChildren",
                "GetHyperlinksEnabled", "IsMouseMotionEnabled" }) do expect(frame, method, true) end
            expect(frame, "IsMouseClickEnabled", false)
            expect(frame, "GetFrameStrata", "HIGH")
            expect(frame, "GetAlpha", 0.5)
            expect(frame, "GetID", 12)
            expect(frame.Picture, "GetBlendMode", "ADD")
            expect(frame.Picture, "IsDesaturated", true)
            expect(frame.Picture, "GetHorizTile", true)
            expect(frame.Picture, "GetRotation", math.pi / 2)
            expect(frame.Picture, "IsIgnoringParentAlpha", true)
            expect(frame.Label, "GetMaxLines", 2)
            expect(frame.Label, "CanWordWrap", false)
            expect(frame.Label, "GetSpacing", 3)
            expect(frame.Label, "GetJustifyH", "RIGHT")
            expect(frame.Label, "IsIgnoringParentAlpha", true)
            expect(frame.Edge, "GetThickness", 7)
        end
        "#,
    );
}

#[test]
fn only_parent_key_puts_a_child_into_the_table_of_its_parent() {
    let env = environment();
    load_xml(
        &env,
        r#"
        <Frame name="KeyFactsTemplate" virtual="true">
            <KeyValues><KeyValue key="titleText" value="Title" type="string"/></KeyValues>
            <Layers><Layer><FontString name="$parentLabel"/></Layer></Layers>
            <Frames>
                <CheckButton name="$parentCheck"/>
                <Button name="$parentTitle" parentKey="title">
                    <ButtonText name="$parentText"/>
                </Button>
            </Frames>
        </Frame>"#,
    );
    run(
        &env,
        r#"
        local frame = CreateFrame("Frame", "KeyFacts", UIParent, "KeyFactsTemplate")
        assert(frame.titleText == "Title", tostring(frame.titleText))
        assert(frame.title == KeyFactsTitle and KeyFactsTitleText and KeyFactsLabel and KeyFactsCheck)
        for _, key in ipairs({ "Title", "TitleText", "Label", "label", "Check", "check", "CheckButton" }) do
            assert(frame[key] == nil, key)
        end
        "#,
    );
}
