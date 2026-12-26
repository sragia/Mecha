//! Links in texts take the mouse from the frame around them.

use super::test_support::*;
use super::*;
use wow_ui_sim::screen::ScreenKind;

/// `Box` at 100, 100 with a link in the text at 110, 110, and `Cover` over a second box.
const BOXES: &str = r#"
    Log = {}
    local function box(name, x)
        local frame = CreateFrame("Button", name, UIParent)
        frame:SetSize(150, 60)
        frame:SetPoint("TOPLEFT", x, -100)
        frame:SetHyperlinksEnabled(true)
        for _, script in ipairs({ "OnEnter", "OnLeave", "OnMouseDown", "OnMouseUp", "OnClick" }) do
            frame:SetScript(script, function() table.insert(Log, script) end)
        end
        for _, script in ipairs({ "OnHyperlinkEnter", "OnHyperlinkLeave", "OnHyperlinkClick" }) do
            frame:SetScript(script, function(_, link, _, button)
                button = type(button) == "string" and button or ""
                table.insert(Log, script .. " " .. (link or "") .. button)
            end)
        end
        local text = frame:CreateFontString(nil, "ARTWORK")
        text:SetFont("Fonts\\FRIZQT__.TTF", 14, "")
        text:SetPoint("TOPLEFT", 10, -10)
        text:SetText("|Htest:1|hA long link|h")
    end
    box("Box", 100)
    box("SecondBox", 400)
    local cover = CreateFrame("Frame", "Cover", SecondBox)
    cover:SetAllPoints()
    cover:EnableMouse(true)
"#;
const ON_BOX: Point = Point::new(200.0, 150.0);
const ON_LINK: Point = Point::new(130.0, 117.0);
const ON_COVERED_LINK: Point = Point::new(430.0, 117.0);

fn app_with_boxes() -> App {
    let app = build_test_app(ScreenKind::Game);
    app.env
        .borrow()
        .set_font_system(std::rc::Rc::clone(&app.font_system));
    app.env.borrow().exec(BOXES).expect("boxes");
    rebuild_hittable_cache(&app);
    app
}

fn log(app: &App) -> String {
    let log = app
        .env
        .borrow()
        .eval("local log = table.concat(Log, ', '); wipe(Log); return log");
    log.expect("log")
}

#[test]
fn the_mouse_on_a_link_is_not_on_its_frame() {
    let mut app = app_with_boxes();
    app.handle_mouse_move(ON_BOX);
    assert_eq!(log(&app), "OnEnter");
    app.handle_mouse_move(ON_LINK);
    assert_eq!(log(&app), "OnLeave, OnHyperlinkEnter test:1");
    app.handle_mouse_move(Point::new(ON_LINK.x + 5.0, ON_LINK.y));
    assert_eq!(log(&app), "", "still on the same link");
    app.handle_mouse_move(ON_BOX);
    assert_eq!(log(&app), "OnHyperlinkLeave , OnEnter");
    app.handle_mouse_move(ON_LINK);
    app.handle_mouse_leave();
    assert_eq!(
        log(&app),
        "OnLeave, OnHyperlinkEnter test:1, OnHyperlinkLeave "
    );
}

#[test]
fn a_click_on_a_link_does_not_reach_its_frame() {
    let mut app = app_with_boxes();
    app.handle_mouse_move(ON_LINK);
    log(&app);
    app.handle_mouse_down(ON_LINK);
    app.handle_mouse_up(ON_LINK);
    app.handle_right_mouse_down(ON_LINK);
    app.handle_right_mouse_up(ON_LINK);
    assert_eq!(
        log(&app),
        "OnHyperlinkClick test:1LeftButton, OnHyperlinkClick test:1RightButton"
    );
    app.handle_mouse_down(ON_LINK);
    app.handle_mouse_up(ON_BOX);
    assert_eq!(
        log(&app),
        "OnHyperlinkLeave , OnEnter",
        "it let go elsewhere"
    );
}

#[test]
fn a_frame_above_a_text_covers_its_links() {
    let mut app = app_with_boxes();
    app.handle_mouse_move(ON_COVERED_LINK);
    app.handle_mouse_down(ON_COVERED_LINK);
    app.handle_mouse_up(ON_COVERED_LINK);
    assert_eq!(log(&app), "");
    app.env.borrow().exec("Cover:EnableMouse(false)").unwrap();
    rebuild_hittable_cache(&app);
    app.handle_mouse_move(ON_COVERED_LINK);
    assert_eq!(log(&app), "OnHyperlinkEnter test:1");
}

#[test]
fn links_are_off_until_a_frame_turns_them_on() {
    let mut app = app_with_boxes();
    app.env
        .borrow()
        .exec("Box:SetHyperlinksEnabled(false)")
        .unwrap();
    app.handle_mouse_move(ON_LINK);
    assert_eq!(log(&app), "OnEnter");
}

#[test]
fn a_link_that_appears_under_a_resting_mouse_gets_it() {
    let mut app = app_with_boxes();
    let exec = |app: &mut App, code: &str| {
        app.env.borrow().exec(code).expect(code);
        app.flush_post_script_updates();
    };
    exec(&mut app, "Box:EnableMouse(false); Box:Hide()");
    app.handle_mouse_move(ON_LINK);
    assert_eq!(log(&app), "");
    exec(&mut app, "Box:Show()");
    assert_eq!(log(&app), "OnHyperlinkEnter test:1");
    exec(&mut app, "Box:Hide()");
    assert_eq!(log(&app), "OnHyperlinkLeave ");
}

/// A page at 100, 100 with a heading of one line and a link that needs two.
const PAGE: &str = r#"
    Log = {}
    Page = CreateFrame("SimpleHTML", "Page", UIParent)
    Page:SetSize(120, 100)
    Page:SetPoint("TOPLEFT", 100, -100)
    Page:SetFont("P", "Fonts\\FRIZQT__.TTF", 14, "")
    Page:SetJustifyH("P", "LEFT")
    Page:SetScript("OnHyperlinkClick", function(_, link, _, button)
        table.insert(Log, link .. " " .. button)
    end)
    function show(text)
        Page:SetText("<html><body><h1>Heading</h1><p>" .. text .. "</p></body></html>")
    end
    show('<a href="page:1">A link that needs two lines</a>')
"#;

#[test]
fn each_line_of_a_link_in_a_page_takes_clicks() {
    let mut app = build_test_app(ScreenKind::Game);
    app.env
        .borrow()
        .set_font_system(std::rc::Rc::clone(&app.font_system));
    app.env.borrow().exec(PAGE).expect("page");
    rebuild_hittable_cache(&app);
    let mut clicks = |code: &str| {
        app.env.borrow().exec(code).expect(code);
        app.flush_post_script_updates();
        for y in [107.0, 121.0, 135.0] {
            let line = Point::new(120.0, y);
            app.handle_mouse_move(line);
            app.handle_mouse_down(line);
            app.handle_mouse_up(line);
        }
        log(&app)
    };
    assert_eq!(clicks(""), "page:1 LeftButton, page:1 LeftButton");
    assert_eq!(clicks("Page:SetHyperlinksEnabled(false)"), "");
    let without_link = "Page:SetHyperlinksEnabled(true) show('Words that need two lines')";
    assert_eq!(clicks(without_link), "");
}
