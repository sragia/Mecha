//! The page of a SimpleHTML frame. What it shows is checked by the conformance suite
//! (`29-simple-html.lua`); these tests look at what it does with its regions.

use wow_ui_sim::lua_api::WowLuaEnv;
use wow_ui_sim::lua_api::simple_html::document::parse_document;

const PAGE: &str = r#"
    page = CreateFrame("SimpleHTML", "Page", UIParent)
    page:SetSize(300, 200)
    page:SetPoint("CENTER")
    function show(content) page:SetText("<html><body>" .. content .. "</body></html>") end
    function look()
        local all = {}
        for i, region in ipairs({ page:GetRegions() }) do
            all[i] = region.GetText and tostring(region:GetText()) or "picture"
        end
        return table.concat(all, " ")
    end
"#;
const FONT: &str = r#"page:SetFont("P", "Fonts\\FRIZQT__.TTF", 12, "")"#;

fn page() -> WowLuaEnv {
    let env = WowLuaEnv::new().expect("environment");
    env.exec(PAGE).expect("page");
    env
}

fn look(env: &WowLuaEnv) -> String {
    env.eval("return look()").expect("regions")
}

#[test]
<<<<<<< ce63f9166c312ce47db5a1c9aeb37959fedffe5d
fn it_is_a_frame() {
    let env = page();
    let kinds: String = env
=======
fn test_simple_html_is_object_type_frame() {
    let env = WowLuaEnv::new().unwrap();

    env.exec(r#"local f = CreateFrame("SimpleHTML", "TestHTML2", UIParent)"#)
        .unwrap();

    let is_frame: bool = env.eval("return TestHTML2:IsObjectType('Frame')").unwrap();
    assert!(is_frame);

    let is_region: bool = env.eval("return TestHTML2:IsObjectType('Region')").unwrap();
    assert!(is_region);

    let is_html: bool = env
        .eval("return TestHTML2:IsObjectType('SimpleHTML')")
        .unwrap();
    assert!(is_html);

    let is_button: bool = env.eval("return TestHTML2:IsObjectType('Button')").unwrap();
    assert!(!is_button);
}

#[test]
fn test_settext_stores_plain_text() {
    let env = WowLuaEnv::new().unwrap();

    env.exec(
        r#"
        local f = CreateFrame("SimpleHTML", "TestHTMLText", UIParent)
        f:SetText("Hello world")
    "#,
    )
    .unwrap();

    let text: String = env
        .eval("return TestHTMLText:GetTextData()[1].text")
        .unwrap();
    assert_eq!(text, "Hello world");
}

#[test]
fn test_settext_gives_one_text_block_for_each_html_block() {
    // This is not rendering proof; H1's original-consumer tests assert distinct
    // presented block rectangles.
    let env = WowLuaEnv::new().unwrap();

    env.exec(
        r#"
        local f = CreateFrame("SimpleHTML", "TestHTMLStrip", UIParent)
        f:SetText("<h1>Title</h1><p>Body text</p>")
    "#,
    )
    .unwrap();

    let blocks: (i64, String, String) = env
        .eval("local d = TestHTMLStrip:GetTextData() return #d, d[1].text, d[2].text")
        .unwrap();
    assert_eq!(blocks, (2, "Title".into(), "Body text".into()));
}

#[test]
fn test_settext_strips_wow_markup_after_html_tags() {
    let env = WowLuaEnv::new().unwrap();

    env.exec(
        r#"
        local f = CreateFrame("SimpleHTML", "TestHTMLWowMarkup", UIParent)
        f:SetText("<p>|cFF2959D3|Hspell:1225135|h[Suppression Zones]|h|r|nNext</p>")
    "#,
    )
    .unwrap();

    let text: String = env
        .eval("return TestHTMLWowMarkup:GetTextData()[1].text")
        .unwrap();
    assert_eq!(text, "[Suppression Zones]\nNext");
}

#[test]
fn test_hyperlink_format_default() {
    let env = WowLuaEnv::new().unwrap();

    env.exec(r#"local f = CreateFrame("SimpleHTML", "TestHTMLHyper", UIParent)"#)
        .unwrap();

    let format: String = env
        .eval("return TestHTMLHyper:GetHyperlinkFormat()")
        .unwrap();
    assert_eq!(format, "|H%s|h%s|h");
}

#[test]
fn test_set_get_hyperlink_format() {
    let env = WowLuaEnv::new().unwrap();

    env.exec(
        r#"
        local f = CreateFrame("SimpleHTML", "TestHTMLHyper2", UIParent)
        f:SetHyperlinkFormat("|cff%s|h%s|h")
    "#,
    )
    .unwrap();

    let format: String = env
        .eval("return TestHTMLHyper2:GetHyperlinkFormat()")
        .unwrap();
    assert_eq!(format, "|cff%s|h%s|h");
}

#[test]
fn test_hyperlinks_enabled_default() {
    let env = WowLuaEnv::new().unwrap();

    env.exec(r#"local f = CreateFrame("SimpleHTML", "TestHTMLHE", UIParent)"#)
        .unwrap();

    let enabled: bool = env
        .eval("return TestHTMLHE:GetHyperlinksEnabled()")
        .unwrap();
    assert!(enabled);
}

#[test]
fn test_set_get_hyperlinks_enabled() {
    let env = WowLuaEnv::new().unwrap();

    env.exec(
        r#"
        local f = CreateFrame("SimpleHTML", "TestHTMLHE2", UIParent)
        f:SetHyperlinksEnabled(false)
    "#,
    )
    .unwrap();

    let enabled: bool = env
        .eval("return TestHTMLHE2:GetHyperlinksEnabled()")
        .unwrap();
    assert!(!enabled);
}

#[test]
fn test_per_texttype_set_text_color() {
    let env = WowLuaEnv::new().unwrap();

    env.exec(
        r#"
        local f = CreateFrame("SimpleHTML", "TestHTMLColor", UIParent)
        f:SetTextColor("h1", 1, 0, 0, 1)
    "#,
    )
    .unwrap();

    let (r, g, b, a): (f32, f32, f32, f32) =
        env.eval("return TestHTMLColor:GetTextColor('h1')").unwrap();
    assert_eq!((r, g, b, a), (1.0, 0.0, 0.0, 1.0));
}

#[test]
fn test_per_texttype_set_font() {
    let env = WowLuaEnv::new().unwrap();

    env.exec(
        r#"
        local f = CreateFrame("SimpleHTML", "TestHTMLFont", UIParent)
        f:SetFont("h1", "Fonts\\FRIZQT__.TTF", 24)
    "#,
    )
    .unwrap();

    let (font, size): (String, f64) = env
        .eval(r#"local a, b = TestHTMLFont:GetFont("h1"); return a, b"#)
        .unwrap();
    assert_eq!(font, "Fonts\\FRIZQT__.TTF");
    assert_eq!(size, 24.0);
}

#[test]
fn test_per_texttype_set_font_object_by_name() {
    let env = WowLuaEnv::new().unwrap();

    env.exec(
        r#"
        local font = CreateFont("TestHTMLHeadingFont")
        font:SetFont("Fonts\\FRIZQT__.TTF", 24, "OUTLINE")

        local f = CreateFrame("SimpleHTML", "TestHTMLFontObject", UIParent)
        f:SetFontObject("h1", "TestHTMLHeadingFont")
    "#,
    )
    .unwrap();

    let (font, size, flags): (String, f64, String) = env
        .eval(r#"return TestHTMLFontObject:GetFont("h1")"#)
        .unwrap();
    assert_eq!(font, "Fonts\\FRIZQT__.TTF");
    assert_eq!(size, 24.0);
    assert_eq!(flags, "OUTLINE");
}

#[test]
fn test_get_content_height_nonzero_with_text() {
    let env = WowLuaEnv::new().unwrap();

    env.exec(
        r#"
        local f = CreateFrame("SimpleHTML", "TestHTMLHeight", UIParent)
        f:SetSize(400, 300)
        f:SetText("Some content text that should give a non-zero content height")
    "#,
    )
    .unwrap();

    let height: f64 = env
        .eval("return TestHTMLHeight:GetContentHeight()")
        .unwrap();
    assert!(
        height > 0.0,
        "GetContentHeight should return > 0 when text is set, got {}",
        height
    );
}

#[test]
fn test_get_content_height_zero_without_text() {
    let env = WowLuaEnv::new().unwrap();

    env.exec(r#"local f = CreateFrame("SimpleHTML", "TestHTMLHeight2", UIParent)"#)
        .unwrap();

    let height: f64 = env
        .eval("return TestHTMLHeight2:GetContentHeight()")
        .unwrap();
    assert_eq!(height, 0.0);
}

#[test]
fn test_get_content_height_tracks_resolved_layout_width() {
    let env = WowLuaEnv::new().unwrap();

    env.exec(
        r#"
        local parent = CreateFrame("Frame", "TestHTMLLayoutParent", UIParent)
        parent:SetPoint("TOPLEFT", UIParent, "TOPLEFT", 0, 0)
        parent:SetSize(400, 200)

        local f = CreateFrame("SimpleHTML", "TestHTMLLayoutWidth", parent)
        f:SetPoint("TOPLEFT", parent, "TOPLEFT", 0, 0)
        f:SetPoint("TOPRIGHT", parent, "TOPRIGHT", 0, 0)
        f:SetHeight(200)
        f:SetText("This is long SimpleHTML content that should wrap differently when the resolved layout width changes from wide to narrow. This is long SimpleHTML content that should wrap differently when the resolved layout width changes from wide to narrow. This is long SimpleHTML content that should wrap differently when the resolved layout width changes from wide to narrow.")
    "#,
    )
    .unwrap();

    let wide_height: f64 = env
        .eval("return TestHTMLLayoutWidth:GetContentHeight()")
        .unwrap();

    env.exec("TestHTMLLayoutParent:SetWidth(160)").unwrap();

    let narrow_height: f64 = env
        .eval("return TestHTMLLayoutWidth:GetContentHeight()")
        .unwrap();

    assert!(
        narrow_height > wide_height,
        "Narrower resolved layout width should increase wrapped content height (wide={}, narrow={})",
        wide_height,
        narrow_height
    );
}

#[test]
fn test_get_text_data_returns_table() {
    let env = WowLuaEnv::new().unwrap();

    env.exec(r#"local f = CreateFrame("SimpleHTML", "TestHTMLData", UIParent)"#)
        .unwrap();

    let is_table: bool = env
        .eval("return type(TestHTMLData:GetTextData()) == 'table'")
        .unwrap();
    assert!(is_table);
}

#[test]
fn test_get_text_data_returns_expected_fields() {
    let env = WowLuaEnv::new().unwrap();

    env.exec(
        r#"
        local f = CreateFrame("SimpleHTML", "TestHTMLDataFields", UIParent)
        f:SetHyperlinkFormat("|cffffd200|H%s|h[%s]|h")
        f:SetHyperlinksEnabled(false)
        f:SetText("Hello <b>world</b>")
    "#,
    )
    .unwrap();

    let (hyperlink_format, hyperlinks_enabled, text, text_styles_type): (
        String,
        bool,
        String,
        String,
    ) = env
>>>>>>> 93e99daa8cfe8803d7dfdef9794b9b8b6307e151
        .eval(
            r#"
            local kinds = { page:GetObjectType() }
            for _, kind in ipairs({ "Frame", "Region", "SimpleHTML", "Button" }) do
                table.insert(kinds, tostring(page:IsObjectType(kind)))
            end
            return table.concat(kinds, " ")
            "#,
        )
        .unwrap();
    assert_eq!(kinds, "SimpleHTML true true true false");
}

#[test]
fn links_have_a_format_and_are_on() {
    let env = page();
    let start: String = env
        .eval("return page:GetHyperlinkFormat() .. ' ' .. tostring(page:GetHyperlinksEnabled())")
        .unwrap();
    assert_eq!(start, "|H%s|h%s|h true");
    let changed: String = env
        .eval(
            r#"
            page:SetHyperlinkFormat("|H%s|h[%s]|h")
            page:SetHyperlinksEnabled(false)
            return page:GetHyperlinkFormat() .. " " .. tostring(page:GetHyperlinksEnabled())
            "#,
        )
        .unwrap();
    assert_eq!(changed, "|H%s|h[%s]|h false");
}

/// Quest logs and guides show a new page all the time.
#[test]
fn a_new_page_takes_the_regions_of_the_old_one() {
    let env = page();
    env.exec(FONT).unwrap();
    env.exec(r#"show('<h1>One</h1><img src="Interface\\Icons\\INV_Misc_QuestionMark" width="9"/><p>Two</p>')"#)
        .unwrap();
    assert_eq!(look(&env), "One picture Two");
    let widgets = || env.state().borrow().widgets.iter_ids().count();
    let before = widgets();
    env.exec(r#"show("<p>Three</p><p>Four</p>")"#).unwrap();
    assert_eq!(look(&env), "Three Four");
    let width: f64 = env
        .eval("return (select(2, page:GetRegions())):GetWidth()")
        .unwrap();
    assert_eq!(width, 300.0, "nothing is left of the picture");
    env.exec(r#"show("<p>Five</p><p>Six</p><p>Seven</p>")"#)
        .unwrap();
    assert_eq!(look(&env), "Five Six Seven");
    assert_eq!(widgets(), before);
}

#[test]
fn the_own_regions_of_the_frame_stay() {
    let env = page();
    env.exec(FONT).unwrap();
    env.exec(
        r#"
        own = page:CreateTexture()
        show("<p>One</p>")
        show("<p>Two</p>")
        assert(page:GetNumRegions() == 2 and own:GetParent() == page)
        "#,
    )
    .unwrap();
    assert_eq!(look(&env), "picture Two");
}

#[test]
fn texts_wait_for_a_font() {
    let env = page();
    env.exec(r#"show("<h1>Title</h1><p>One</p>")"#).unwrap();
    assert_eq!(look(&env), "nil nil");
    let texts: String = env
        .eval("local all = page:GetTextData() return all[1].text .. ' ' .. all[2].text")
        .unwrap();
    assert_eq!(texts, "Title One");
    env.exec(FONT).unwrap();
    assert_eq!(look(&env), "Title One");
}

#[test]
fn a_copy_of_the_texts_is_a_copy() {
    let env = page();
    env.exec(FONT).unwrap();
    let text: String = env
        .eval(
            r#"
            show("<p>One</p>")
            page:GetTextData()[1].text = "changed"
            return page:GetTextData()[1].text
            "#,
        )
        .unwrap();
    assert_eq!(text, "One");
}

#[cfg(feature = "retail-12-0-7")]
#[test]
fn a_secret_page_has_secret_texts() {
    let env = page();
    env.exec(FONT).unwrap();
    let as_addon = |code: &str| -> String {
        env.eval(&format!(
            r#"
            local run = loadstring([[{code}]], "@Interface/AddOns/Test/Test.lua")
            debug.setobjecttaint(run, "Test")
            return run()
            "#
        ))
        .unwrap()
    };
    env.exec(r#"page:SetText(secretwrap("<html><body><p>One</p><p>Two</p></body></html>"))"#)
        .unwrap();
    let secrets = as_addon(
        r#"
        local one, two = page:GetRegions()
        local values = { one:GetText(), two:GetText(), page:GetTextData()[2].text }
        for i = 1, 3 do
            values[i] = tostring(issecretvalue(values[i]))
        end
        return table.concat(values, " ")
        "#,
    );
    assert_eq!(secrets, "true true true");
    env.exec(r#"show("<p>Three</p>")"#).unwrap();
    assert_eq!(as_addon("return page:GetRegions():GetText()"), "Three");
}

#[test]
fn html_anchor_becomes_hyperlink_markup_of_the_format() {
    let blocks = parse_document(r#"<p>See <a href="x:1">here</a>.</p>"#, "|H%s|h[%s]|h");
    assert_eq!(blocks[0].text, "See [here].");
    let link = &blocks[0].links[0];
    assert_eq!(link.target, "x:1");
    assert_eq!(link.text, "|Hx:1|h[here]|h");
    assert_eq!(&blocks[0].text[link.range.clone()], "[here]");
}

#[test]
fn native_hyperlink_markup_keeps_its_enclosing_color() {
    let source = "|cffa335ee|Hitem:1|h[Axe]|h|r and |Htype:data|h[text]|h";
    let blocks = parse_document(source, "|H%s|h%s|h");
    let links: Vec<_> = blocks[0]
        .links
        .iter()
        .map(|link| (link.target.as_str(), link.text.as_str()))
        .collect();
    assert_eq!(
        links,
        [
            ("item:1", "|cffa335ee|Hitem:1|h[Axe]|h|r"),
            ("type:data", "|Htype:data|h[text]|h"),
        ]
    );
    assert_eq!(blocks[0].text, "[Axe] and [text]");
}

// Answer 213: each block is its string height and one more spacing, rounded up
// to a pixel. Size 14 and spacing 2.5 on a screen of 1 pixel per unit: two
// lines are 14 + 3 + 14 = 31 and the block is 34; one line is 14 and the block
// is 17.
#[test]
fn a_block_is_its_string_height_and_one_more_spacing() {
    let env = WowLuaEnv::new().unwrap();
    env.exec(
        r#"
        local f = CreateFrame("SimpleHTML", "TestHTMLBlocks", UIParent)
        f:SetSize(400, 300)
        f:SetSpacing(2.5)
        f:SetText("<html><body><p>a<br/>b</p><p>c</p></body></html>")
    "#,
    )
    .unwrap();

    let height: f64 = env
        .eval("return TestHTMLBlocks:GetContentHeight()")
        .unwrap();
    assert_eq!(height, 51.0);
}

// The same rule in a block with an inline icon, whose first line is as high as
// the icon: 40 + 3 + 14 + 3 = 60. The next block is 17.
#[test]
fn a_block_with_an_icon_has_the_rounded_spacing() {
    let env = WowLuaEnv::new().unwrap();
    env.exec(
        r#"
        local f = CreateFrame("SimpleHTML", "TestHTMLIconSpacing", UIParent)
        f:SetSize(400, 300)
        f:SetSpacing(2.5)
        f:SetText("<html><body><p>|TInterface\\Icons\\Tall:40|ta<br/>b</p><p>c</p></body></html>")
    "#,
    )
    .unwrap();

    let height: f64 = env
        .eval("return TestHTMLIconSpacing:GetContentHeight()")
        .unwrap();
    assert_eq!(height, 77.0);
}
