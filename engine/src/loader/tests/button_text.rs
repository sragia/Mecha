use super::*;

#[test]
fn test_inherited_button_text_defaults_to_center_anchor_when_anchors_omitted() {
    let t = load_test_xml(
        "test-inherited-button-text-default-anchor",
        r#"<Ui>
            <Button name="ButtonTextCenterTemplate" virtual="true">
                <ButtonText name="$parentText"/>
            </Button>
            <Button name="ButtonTextCenterButton" parent="UIParent" inherits="ButtonTextCenterTemplate" text="APPLY">
                <Size x="160" y="24"/>
                <Anchors><Anchor point="CENTER"/></Anchors>
            </Button>
        </Ui>"#,
    );

    t.assert_lua_true(
        r#"
        return (function()
            local btn = ButtonTextCenterButton
            local fs = btn and btn:GetFontString()
            if not btn or not fs then return false end
            local point, relativeTo, relativePoint, x, y = fs:GetPoint(1)
            if point ~= "CENTER" or relativeTo ~= btn or relativePoint ~= "CENTER" then
                return false
            end
            if (x or 0) ~= 0 or (y or 0) ~= 0 then
                return false
            end
            local left, right = fs:GetLeft(), fs:GetRight()
            local bleft, bright = btn:GetLeft(), btn:GetRight()
            if not left or not right or not bleft or not bright then
                return false
            end
            local fsCenter = (left + right) / 2
            local btnCenter = (bleft + bright) / 2
            return math.abs(fsCenter - btnCenter) < 0.6
        end)()
        "#,
        "ButtonText without explicit anchors should default to centered anchoring on its button",
    );
}

#[test]
fn font_string_takes_position_size_and_text_from_its_templates() {
    let t = load_test_xml(
        "test-font-string-template-fields",
        r#"<Ui>
            <Font name="FontStringFieldsFont" font="Fonts/FRIZQT__.TTF" height="12" outline="NORMAL"/>
            <FontString name="FontStringFieldsBase" inherits="FontStringFieldsFont" virtual="true" text="90">
                <Size x="40" y="10"/>
                <Anchors><Anchor point="CENTER"/></Anchors>
            </FontString>
            <FontString name="FontStringFieldsTemplate" inherits="FontStringFieldsBase" virtual="true">
                <Anchors><Anchor point="TOPRIGHT" x="-24.5" y="-28"/></Anchors>
            </FontString>
            <Frame name="FontStringFieldsFrame" parent="UIParent">
                <Size x="200" y="100"/>
                <Anchors><Anchor point="CENTER"/></Anchors>
                <Layers><Layer level="OVERLAY">
                    <FontString parentKey="Level" inherits="FontStringFieldsTemplate"/>
                    <FontString parentKey="Moved" inherits="FontStringFieldsTemplate">
                        <Anchors><Anchor point="LEFT" x="3"/></Anchors>
                    </FontString>
                </Layer></Layers>
            </Frame>
        </Ui>"#,
    );

    t.assert_lua_true(
        r#"
        return (function()
            local level, moved = FontStringFieldsFrame.Level, FontStringFieldsFrame.Moved
            local point, _, _, x, y = level:GetPoint(1)
            local _, _, flags = level:GetFont()
            return level:GetNumPoints() == 1 and point == "TOPRIGHT" and x == -24.5 and y == -28
                and level:GetWidth() == 40 and level:GetText() == "90" and flags == "OUTLINE"
                and moved:GetNumPoints() == 1 and (moved:GetPoint(1)) == "LEFT"
        end)()
        "#,
        "the template's fields apply, and own anchors replace the template's",
    );
}
