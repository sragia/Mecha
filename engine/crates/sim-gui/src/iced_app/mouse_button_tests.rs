//! The buttons besides the left one and the wheel: frames first, then key bindings.

use super::super::mouse::mouse_test_modules::test_support::{
    build_test_app, rebuild_hittable_cache,
};
use super::*;
use wow_ui_sim::screen::ScreenKind;

/// `Taker` wants every button, `Panel` only covers the world, `Bound` is clicked by keys.
const FRAMES: &str = r#"
    Log = {}
    local function log(...)
        local parts = { ... }
        for index, part in ipairs(parts) do parts[index] = tostring(part) end
        table.insert(Log, table.concat(parts, " "))
    end
    local taker = CreateFrame("Button", "Taker", UIParent)
    taker:SetSize(50, 50)
    taker:SetPoint("TOPLEFT", 100, -100)
    taker:RegisterForClicks("AnyUp")
    taker:RegisterForDrag("RightButton", "Button4")
    taker:SetScript("OnMouseDown", function(_, button) log("down", button) end)
    taker:SetScript("OnMouseUp", function(_, button) log("up", button) end)
    taker:SetScript("OnClick", function(_, button) log("click", button) end)
    taker:SetScript("OnDragStart", function(_, button) log("drag", button) end)
    taker:SetScript("OnDragStop", function() log("stop") end)
    local panel = CreateFrame("Frame", "Panel", UIParent)
    panel:SetSize(50, 50)
    panel:SetPoint("TOPLEFT", 300, -100)
    panel:EnableMouse(true)
    local list = CreateFrame("Frame", "List", UIParent)
    list:SetSize(50, 50)
    list:SetPoint("TOPLEFT", 400, -100)
    list:EnableMouseWheel(true)
    list:SetScript("OnMouseWheel", function(_, delta) log("wheel", delta) end)
    local bound = CreateFrame("Button", "Bound", UIParent)
    bound:RegisterForClicks("AnyDown", "AnyUp")
    bound:SetScript("OnClick", function(_, button, down) log("bound", button, down) end)
    WorldFrame:SetScript("OnMouseDown", function(_, button) log("world", button) end)
    function Bind(key)
        SetOverrideBindingClick(bound, true, key, "Bound", key)
    end
"#;
const ON_TAKER: Point = Point::new(125.0, 125.0);
const ON_PANEL: Point = Point::new(325.0, 125.0);
const ON_LIST: Point = Point::new(425.0, 125.0);
const ON_WORLD: Point = Point::new(500.0, 400.0);

fn app_with_frames() -> App {
    let app = build_test_app(ScreenKind::Game);
    run(&app, FRAMES);
    rebuild_hittable_cache(&app);
    app
}

fn run(app: &App, code: &str) {
    app.env.borrow().exec(code).expect("Lua");
}

fn log(app: &App) -> String {
    let log = app
        .env
        .borrow()
        .eval("local log = table.concat(Log, ', '); wipe(Log); return log");
    log.expect("log")
}

fn click(app: &mut App, pos: Point, button: OtherButton) {
    app.handle_mouse_move(pos);
    app.handle_other_button_down(pos, button);
    app.handle_other_button_up(pos, button);
}

#[test]
fn a_frame_gets_the_side_buttons() {
    let mut app = app_with_frames();
    run(&app, r#"Bind("BUTTON4")"#);
    click(&mut app, ON_TAKER, OtherButton::Button4);
    assert_eq!(log(&app), "down Button4, up Button4, click Button4");
    click(&mut app, ON_TAKER, OtherButton::Button5);
    assert_eq!(log(&app), "down Button5, up Button5, click Button5");
    click(&mut app, ON_PANEL, OtherButton::Button4);
    assert_eq!(
        log(&app),
        "",
        "a frame that takes the mouse takes it from the binding too"
    );
}

#[test]
fn a_button_that_no_frame_wants_runs_its_binding() {
    let mut app = app_with_frames();
    run(
        &app,
        r#"Bind("BUTTON4") Bind("SHIFT-BUTTON5") Bind("BUTTON2")"#,
    );
    click(&mut app, ON_WORLD, OtherButton::Button4);
    let binding = "world Button4, bound BUTTON4 true, bound BUTTON4 false";
    assert_eq!(log(&app), binding);
    click(&mut app, ON_WORLD, OtherButton::Button5);
    assert_eq!(log(&app), "world Button5", "not without Shift");
    app.env
        .borrow()
        .send_key_down("LSHIFT", None)
        .expect("Shift");
    click(&mut app, ON_WORLD, OtherButton::Button5);
    let binding = "world Button5, bound SHIFT-BUTTON5 true, bound SHIFT-BUTTON5 false";
    assert_eq!(log(&app), binding);
    app.env.borrow().send_key_up("LSHIFT");
    click(&mut app, ON_WORLD, OtherButton::Right);
    let binding = "world RightButton, bound BUTTON2 true, bound BUTTON2 false";
    assert_eq!(log(&app), binding);
}

/// Addons for fishing do this: the press that the world hears of runs the binding.
#[test]
fn a_binding_set_by_the_press_runs_with_that_press() {
    let mut app = app_with_frames();
    run(
        &app,
        r#"WorldFrame:HookScript("OnMouseDown", function() Bind("BUTTON2") end)"#,
    );
    click(&mut app, ON_WORLD, OtherButton::Right);
    let binding = "world RightButton, bound BUTTON2 true, bound BUTTON2 false";
    assert_eq!(log(&app), binding);
}

#[test]
fn a_binding_ends_when_the_button_comes_up_elsewhere() {
    let mut app = app_with_frames();
    run(&app, r#"Bind("BUTTON4")"#);
    app.handle_mouse_move(ON_WORLD);
    app.handle_other_button_down(ON_WORLD, OtherButton::Button4);
    assert_eq!(log(&app), "world Button4, bound BUTTON4 true");
    app.handle_other_button_up_outside(OtherButton::Button4);
    assert_eq!(log(&app), "bound BUTTON4 false");
}

#[test]
fn other_buttons_drag_what_is_registered_for_them() {
    let mut app = app_with_frames();
    app.handle_mouse_move(ON_TAKER);
    app.handle_other_button_down(ON_TAKER, OtherButton::Right);
    app.handle_mouse_move(Point::new(ON_TAKER.x + 2.0, ON_TAKER.y));
    assert_eq!(log(&app), "down RightButton", "not far enough");
    app.handle_mouse_move(ON_WORLD);
    app.handle_other_button_up(ON_WORLD, OtherButton::Right);
    assert_eq!(log(&app), "drag RightButton, stop");

    app.handle_mouse_move(ON_TAKER);
    app.handle_other_button_down(ON_TAKER, OtherButton::Button5);
    app.handle_mouse_move(ON_WORLD);
    app.handle_other_button_up(ON_WORLD, OtherButton::Button5);
    assert_eq!(log(&app), "down Button5, up Button5", "not registered");
}

#[test]
fn the_wheel_turns_in_whole_steps() {
    let mut app = app_with_frames();
    run(&app, r#"Bind("MOUSEWHEELUP") Bind("CTRL-MOUSEWHEELDOWN")"#);
    app.handle_mouse_move(ON_LIST);
    app.handle_scroll(0.0, 1.0);
    app.handle_scroll(0.0, -2.0);
    assert_eq!(log(&app), "wheel 1, wheel -1, wheel -1");
    for _ in 0..4 {
        app.handle_pixel_scroll(POINTS_PER_STEP / 4.0);
    }
    assert_eq!(log(&app), "wheel 1");
    app.handle_pixel_scroll(POINTS_PER_STEP * 0.75);
    app.handle_pixel_scroll(-POINTS_PER_STEP / 2.0);
    assert_eq!(log(&app), "", "the other direction starts anew");
    app.handle_pixel_scroll(-POINTS_PER_STEP / 2.0);
    assert_eq!(log(&app), "wheel -1");

    app.handle_mouse_move(ON_WORLD);
    app.handle_scroll(0.0, 1.0);
    let binding = "bound MOUSEWHEELUP true, bound MOUSEWHEELUP false";
    assert_eq!(log(&app), binding);
    app.handle_scroll(0.0, -1.0);
    assert_eq!(log(&app), "", "bound only with Ctrl");
}
