//! Drags, clicks with something on the cursor, and the world where no frame is.

use super::test_support::*;
use super::*;
use wow_ui_sim::lua_api::state::{CursorInfo, CursorItemOrigin};
use wow_ui_sim::screen::ScreenKind;

/// `Source` can be dragged and fills the cursor; `Target` has every script; `Panel` only covers
/// the world.
const FRAMES: &str = r#"
    Log = {}
    local function log(...)
        local parts = { ... }
        for index, part in ipairs(parts) do parts[index] = tostring(part) end
        table.insert(Log, table.concat(parts, " "))
    end
    local function button(name, x)
        local frame = CreateFrame("Button", name, UIParent)
        frame:SetSize(50, 50)
        frame:SetPoint("TOPLEFT", x, -100)
        for _, script in ipairs({ "OnMouseDown", "OnMouseUp", "OnClick", "OnDragStart", "OnDragStop", "OnReceiveDrag" }) do
            frame:SetScript(script, function() log(name, script) end)
        end
        return frame
    end
    button("Source", 100):RegisterForDrag("LeftButton")
    button("Target", 200)
    local panel = CreateFrame("Frame", "Panel", UIParent)
    panel:SetSize(50, 50)
    panel:SetPoint("TOPLEFT", 300, -100)
    panel:EnableMouse(true)
    for _, script in ipairs({ "OnMouseDown", "OnMouseUp" }) do
        WorldFrame:SetScript(script, function(_, ...) log("World", script, ...) end)
    end
    local events = CreateFrame("Frame")
    events:RegisterEvent("DELETE_ITEM_CONFIRM")
    events:SetScript("OnEvent", function(_, ...) log(...) end)
"#;
const ON_SOURCE: Point = Point::new(125.0, 125.0);
const ON_TARGET: Point = Point::new(225.0, 125.0);
const ON_PANEL: Point = Point::new(325.0, 125.0);
const ON_WORLD: Point = Point::new(500.0, 400.0);

fn app_with_frames(cursor: Option<CursorInfo>) -> App {
    let app = build_test_app(ScreenKind::Game);
    app.env.borrow().exec(FRAMES).expect("frames");
    app.env.borrow().state().borrow_mut().cursor_item = cursor;
    rebuild_hittable_cache(&app);
    app
}

fn spell() -> Option<CursorInfo> {
    Some(CursorInfo::Spell { spell_id: 19750 })
}

fn water() -> Option<CursorInfo> {
    Some(CursorInfo::Item {
        owned_identity: None,
        item_id: 159,
        stack_count: 5,
        origin: CursorItemOrigin::Bag { bag: 0, slot: 2 },
        applied_transmog: None,
    })
}

fn log(app: &App) -> String {
    let log = app
        .env
        .borrow()
        .eval("local log = table.concat(Log, ', '); wipe(Log); return log");
    log.expect("log")
}

fn holds_something(app: &App) -> bool {
    app.env.borrow().state().borrow().cursor_item.is_some()
}

fn drag(app: &mut App, from: Point, to: Point) {
    app.handle_mouse_move(from);
    app.handle_mouse_down(from);
    app.handle_mouse_move(to);
    app.handle_mouse_up(to);
}

fn click(app: &mut App, pos: Point) {
    app.handle_mouse_move(pos);
    app.handle_mouse_down(pos);
    app.handle_mouse_up(pos);
}

#[test]
fn only_a_drag_gives_a_frame_what_the_cursor_holds() {
    let mut app = app_with_frames(spell());
    click(&mut app, ON_TARGET);
    assert_eq!(
        log(&app),
        "Target OnMouseDown, Target OnMouseUp, Target OnClick"
    );
    drag(&mut app, ON_SOURCE, ON_TARGET);
    assert_eq!(
        log(&app),
        "Source OnMouseDown, Source OnDragStart, Source OnDragStop, Target OnReceiveDrag, Source OnMouseUp"
    );
    assert!(holds_something(&app), "Target's scripts did not take it");
}

#[test]
fn what_is_dropped_on_the_world_leaves_the_cursor() {
    let mut app = app_with_frames(spell());
    drag(&mut app, ON_SOURCE, ON_PANEL);
    assert!(holds_something(&app), "a frame without a script keeps it");
    drag(&mut app, ON_SOURCE, ON_WORLD);
    assert!(!holds_something(&app), "the end of a drag");

    let mut app = app_with_frames(spell());
    click(&mut app, ON_PANEL);
    assert!(holds_something(&app));
    click(&mut app, ON_WORLD);
    assert!(!holds_something(&app), "a click on the world");
}

#[test]
fn an_item_on_the_world_asks_before_it_is_destroyed() {
    let mut app = app_with_frames(water());
    drag(&mut app, ON_SOURCE, ON_WORLD);
    assert!(log(&app).contains("Refreshing Spring Water 1 0 0"));
    assert!(holds_something(&app), "it waits for the answer");
}

#[test]
fn the_world_frame_takes_the_mouse_where_no_other_frame_does() {
    let mut app = app_with_frames(None);
    let focus = |app: &App| {
        let env = app.env.borrow();
        env.eval::<bool>("return GetMouseFoci()[1] == WorldFrame")
            .expect("focus")
    };
    click(&mut app, ON_WORLD);
    assert_eq!(
        log(&app),
        "World OnMouseDown LeftButton, World OnMouseUp LeftButton true"
    );
    assert!(focus(&app));
    app.handle_mouse_move(ON_TARGET);
    assert!(!focus(&app));
    app.handle_mouse_move(ON_PANEL);
    assert!(!focus(&app));
    app.handle_right_mouse_down(ON_WORLD);
    app.handle_right_mouse_up(ON_TARGET);
    assert_eq!(
        log(&app),
        "World OnMouseDown RightButton, World OnMouseUp RightButton false"
    );
}
