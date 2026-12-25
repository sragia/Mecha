use super::*;

#[test]
fn test_virtual_xml_font_publishes_global_font_object() {
    let ctx = load_test_xml(
        "virtual-font-publishes-global",
        r#"
        <Ui xmlns="http://www.blizzard.com/wow/ui/">
            <Font name="VirtualXmlFontGlobalProbe" virtual="true" font="Fonts\FRIZQT__.TTF" height="17"/>
            <Frame name="VirtualXmlFontParent">
                <Layers>
                    <Layer level="ARTWORK">
                        <FontString name="VirtualXmlFontStringProbe" inherits="VirtualXmlFontGlobalProbe"/>
                    </Layer>
                </Layers>
            </Frame>
        </Ui>
        "#,
    );

    let probe: (String, String, String, bool, String, f64) = ctx
        .env
        .eval(
            r#"
            local font = VirtualXmlFontGlobalProbe
            local fontObject = VirtualXmlFontStringProbe:GetFontObject()
            local path, height = VirtualXmlFontStringProbe:GetFont()
            return type(font),
                font:GetObjectType(),
                font:GetName(),
                fontObject == font,
                path,
                height
            "#,
        )
        .expect("virtual font probe should execute");

    assert_eq!(
        probe,
        (
            "table".to_string(),
            "Font".to_string(),
            "VirtualXmlFontGlobalProbe".to_string(),
            true,
            "Fonts/FRIZQT__.TTF".to_string(),
            17.0,
        ),
        "retail 12.0.7 publishes virtual XML Font globals and uses them for FontString inheritance",
    );
}

#[test]
fn a_font_string_runs_the_method_of_its_on_load() {
    let ctx = load_test_xml(
        "font-string-on-load-method",
        r#"
        <Ui xmlns="http://www.blizzard.com/wow/ui/">
            <Script>
                TitleMixin = {}
                function TitleMixin:OnLoad() self:SetText("set by " .. self:GetName()) end
            </Script>
            <FontString name="TitleTemplate" font="Fonts\FRIZQT__.TTF" mixin="TitleMixin" virtual="true">
                <FontHeight val="12"/>
                <Scripts><OnLoad method="OnLoad"/></Scripts>
            </FontString>
            <Frame name="OnLoadMethodParent">
                <Layers>
                    <Layer level="ARTWORK">
                        <FontString name="OnLoadMethodTitle" inherits="TitleTemplate"/>
                    </Layer>
                </Layers>
            </Frame>
        </Ui>
        "#,
    );
    let text: Option<String> = ctx.env.eval("return OnLoadMethodTitle:GetText()").unwrap();
    assert_eq!(text.as_deref(), Some("set by OnLoadMethodTitle"));
}

#[test]
fn a_template_of_another_animation_type_leaves_out_what_the_animation_lacks() {
    let ctx = load_test_xml(
        "animation-template-of-another-type",
        r#"
        <Ui xmlns="http://www.blizzard.com/wow/ui/">
            <FlipBook name="PagesTemplate" duration="2" flipBookRows="3" flipBookColumns="4" flipBookFrames="12" virtual="true"/>
            <Frame name="OtherAnimationParent">
                <Animations>
                    <AnimationGroup parentKey="Fade">
                        <Alpha parentKey="Out" inherits="PagesTemplate" fromAlpha="1" toAlpha="0"/>
                        <FlipBook parentKey="Pages" inherits="PagesTemplate"/>
                    </AnimationGroup>
                </Animations>
            </Frame>
        </Ui>
        "#,
    );
    let (duration, rows): (f64, f64) = ctx
        .env
        .eval(
            r#"
            local fade = OtherAnimationParent.Fade
            return fade.Out:GetDuration(), fade.Pages:GetFlipBookRows()
            "#,
        )
        .unwrap();
    assert_eq!((duration, rows), (2.0, 3.0));
}
