use super::test_support::*;
use super::*;
use wow_ui_sim::screen::ScreenKind;

#[test]
fn scaled_moving_drag_converts_screen_delta_to_anchor_offset() {
    let mut app = build_test_app(ScreenKind::Game);
    let env = app.env.borrow();
    env.exec(
        r#"
        ScaledMovingDragFrame = CreateFrame("Frame", "ScaledMovingDragFrame", UIParent)
        ScaledMovingDragFrame:SetSize(100, 100)
        ScaledMovingDragFrame:SetScale(0.5)
        ScaledMovingDragFrame:SetPoint("TOPLEFT", UIParent, "TOPLEFT", 100, -100)
        ScaledMovingDragFrame:SetMovable(true)
        ScaledMovingDragFrame:EnableMouse(true)
        ScaledMovingDragFrame:RegisterForDrag("LeftButton")
        ScaledMovingDragFrame:SetScript("OnDragStart", function(self) self:StartMoving() end)
        "#,
    )
    .expect("scaled moving drag frame setup should succeed");
    drop(env);

    rebuild_hittable_cache(&app);
    app.handle_mouse_move(Point::new(75.0, 75.0));
    app.handle_mouse_down(Point::new(75.0, 75.0));
    app.handle_mouse_move(Point::new(95.0, 95.0));

    let (x, y): (f64, f64) = app
        .env
        .borrow()
        .eval("local _, _, _, x, y = ScaledMovingDragFrame:GetPoint(1); return x, y")
        .expect("scaled moving drag anchor query should succeed");
    assert_eq!(x, 140.0, "20 screen pixels should become 40 UI units");
    assert_eq!(y, -140.0, "20 screen pixels should become 40 UI units");
}

#[test]
fn scaled_sizing_drag_tracks_mouse_until_frame_unit_bound() {
    let mut app = build_test_app(ScreenKind::Game);
    let env = app.env.borrow();
    env.exec(
        r#"
        ScaledSizingFrame = CreateFrame("Frame", "ScaledSizingFrame", UIParent)
        ScaledSizingFrame:SetSize(100, 100)
        ScaledSizingFrame:SetScale(0.5)
        ScaledSizingFrame:SetPoint("TOPLEFT", UIParent, "TOPLEFT", 100, -100)
        ScaledSizingFrame:SetResizable(true)
        ScaledSizingFrame:SetResizeBounds(80, 80, 140, 120)
        ScaledSizingFrame:EnableMouse(true)
        ScaledSizingFrame:SetScript("OnMouseDown", function(self) self:StartSizing("BOTTOMRIGHT") end)
        "#,
    )
    .expect("scaled sizing drag frame setup should succeed");
    let initial_top: f64 = env.eval("return ScaledSizingFrame:GetTop()").unwrap();
    drop(env);

    rebuild_hittable_cache(&app);
    app.handle_mouse_move(Point::new(95.0, 95.0));
    app.handle_mouse_down(Point::new(95.0, 95.0));

    for (mouse_y, expected_height) in [(100.0, 110.0), (105.0, 120.0), (110.0, 120.0)] {
        app.handle_mouse_move(Point::new(95.0, mouse_y));
        let geometry: (f64, f64, f64) = app
            .env
            .borrow()
            .eval("return ScaledSizingFrame:GetWidth(), ScaledSizingFrame:GetHeight(), ScaledSizingFrame:GetTop()")
            .expect("scaled sizing geometry query should succeed");
        assert_eq!(geometry, (100.0, expected_height, initial_top));
    }
}

#[test]
fn dragged_window_moves_and_its_children_keep_their_size() {
    let mut app = build_test_app(ScreenKind::Game);
    app.env
        .borrow()
        .exec(
            r#"
        local window = CreateFrame("Frame", "DraggedWindow", UIParent)
        window:SetSize(200, 200)
        window:SetPoint("TOPLEFT", UIParent, "TOPLEFT", 100, -100)
        window:SetMovable(true)
        window:SetClampedToScreen(true)
        window:EnableMouse(true)
        window:RegisterForDrag("LeftButton")
        window:SetScript("OnDragStart", window.StartMoving)
        window:SetScript("OnDragStop", window.StopMovingOrSizing)
        local list = CreateFrame("Frame", "DraggedWindowList", window)
        list:SetPoint("TOPLEFT", 5, -5)
        list:SetPoint("BOTTOMRIGHT", -5, 5)
        "#,
        )
        .expect("dragged window setup should succeed");
    let measure = |app: &App| -> (f64, f64, f64) {
        app.env
            .borrow()
            .eval("return DraggedWindow:GetLeft() or -1, DraggedWindow:GetWidth(), DraggedWindowList:GetWidth()")
            .expect("a dragged window has a place and a size")
    };
    assert_eq!(measure(&app), (100.0, 200.0, 190.0));

    rebuild_hittable_cache(&app);
    app.handle_mouse_move(Point::new(150.0, 150.0));
    app.handle_mouse_down(Point::new(150.0, 150.0));
    app.handle_mouse_move(Point::new(190.0, 170.0));
    assert_eq!(measure(&app), (140.0, 200.0, 190.0), "during the drag");
    app.handle_mouse_up(Point::new(190.0, 170.0));
    assert_eq!(measure(&app), (140.0, 200.0, 190.0), "after the drag");
}

/// A window at 100, 100 that its title bar moves, as in most addons, with a button that does
/// not, and a log of the scripts and events.
const WINDOW: &str = r#"
    Log = {}
    local function log(name)
        return function(_, ...)
            local parts = { name, ... }
            for index, part in ipairs(parts) do parts[index] = tostring(part) end
            table.insert(Log, table.concat(parts, " "))
        end
    end
    Window = CreateFrame("Frame", "Window", UIParent)
    Window:SetSize(200, 200)
    Window:SetPoint("TOPLEFT", UIParent, "TOPLEFT", 100, -100)
    Window:SetMovable(true)
    TitleBar = CreateFrame("Frame", "TitleBar", Window)
    TitleBar:SetSize(200, 30)
    TitleBar:SetPoint("TOPLEFT")
    TitleBar:EnableMouse(true)
    TitleBar:RegisterForDrag("LeftButton")
    TitleBar:SetScript("OnMouseDown", log("down"))
    TitleBar:SetScript("OnMouseUp", log("up"))
    TitleBar:SetScript("OnDragStart", function(...)
        log("start")(...)
        Window:StartMoving()
        table.insert(Log, tostring(TitleBar:IsDragging()) .. " " .. tostring(Window:IsDragging()))
    end)
    TitleBar:SetScript("OnDragStop", function(...)
        log("stop")(...)
        Window:StopMovingOrSizing()
    end)
    CloseButton = CreateFrame("Button", "CloseButton", TitleBar)
    CloseButton:SetSize(20, 20)
    CloseButton:SetPoint("TOPRIGHT", -5, -5)
    CloseButton:SetScript("OnClick", function() log("click")() end)
    local events = CreateFrame("Frame")
    events:RegisterEvent("GLOBAL_MOUSE_DOWN")
    events:RegisterEvent("GLOBAL_MOUSE_UP")
    events:SetScript("OnEvent", function(_, ...) log("event")(nil, ...) end)
"#;

fn app_with_window() -> App {
    let app = build_test_app(ScreenKind::Game);
    app.env.borrow().exec(WINDOW).expect("window");
    rebuild_hittable_cache(&app);
    app
}

fn log_and_place(app: &App) -> (String, f64) {
    let read = "local log = table.concat(Log, ', '); wipe(Log); return log, Window:GetLeft()";
    app.env.borrow().eval(read).expect("log and place")
}

#[test]
fn a_title_bar_hears_the_end_of_the_drag_that_moves_its_window() {
    let mut app = app_with_window();
    app.handle_mouse_move(Point::new(150.0, 110.0));
    app.handle_mouse_down(Point::new(150.0, 110.0));
    app.handle_mouse_move(Point::new(160.0, 110.0));
    app.handle_mouse_move(Point::new(180.0, 110.0));
    app.handle_mouse_up(Point::new(180.0, 110.0));
    let scripts = "event GLOBAL_MOUSE_DOWN LeftButton, down LeftButton, start LeftButton, \
                   true false, stop, event GLOBAL_MOUSE_UP LeftButton";
    assert_eq!(log_and_place(&app), (scripts.to_string(), 130.0));
    app.handle_mouse_move(Point::new(300.0, 110.0));
    assert_eq!(log_and_place(&app).1, 130.0, "nobody drags it any more");
}

#[test]
fn an_event_names_the_frame_under_a_mouse_button_and_nothing_for_the_world() {
    let mut app = app_with_window();
    let listen = r#"
        local events = CreateFrame("Frame")
        events:RegisterEvent("GLOBAL_REGION_MOUSE_DOWN")
        events:RegisterEvent("GLOBAL_REGION_MOUSE_UP")
        events:SetScript("OnEvent", function(_, event, region, button)
            local name = region and region:GetName() or "nothing"
            table.insert(Log, event:match("_(%u+)$") .. " " .. name .. " " .. button)
        end)
    "#;
    app.env.borrow().exec(listen).expect("listener");
    let mut click = |x: f32, y: f32| {
        app.handle_mouse_move(Point::new(x, y));
        app.handle_mouse_down(Point::new(x, y));
        app.handle_mouse_up(Point::new(x, y));
        log_and_place(&app).0
    };
    assert_eq!(
        click(285.0, 115.0),
        "event GLOBAL_MOUSE_DOWN LeftButton, DOWN CloseButton LeftButton, \
         UP CloseButton LeftButton, click, event GLOBAL_MOUSE_UP LeftButton"
    );
    assert_eq!(
        click(600.0, 500.0),
        "event GLOBAL_MOUSE_DOWN LeftButton, DOWN nothing LeftButton, \
         UP nothing LeftButton, event GLOBAL_MOUSE_UP LeftButton"
    );
}

/// MEASURED on 12.2.0.71601 (squares 22 and 24 of /nextcard).
#[test]
fn an_event_names_each_frame_that_hears_a_click_and_a_texture_that_takes_the_mouse() {
    let mut app = app_with_window();
    let frames = r#"
        local function place(region, x)
            region:SetSize(40, 40)
            region:SetPoint("TOPLEFT", UIParent, "TOPLEFT", x, -400)
        end
        local below = CreateFrame("Button", "Below", UIParent)
        place(below, 400)
        below:SetScript("OnMouseDown", function() table.insert(Log, "below down") end)
        below:SetScript("OnMouseUp", function() table.insert(Log, "below up") end)
        local top = CreateFrame("Frame", "Top", below)
        top:SetAllPoints()
        top:EnableMouse(true)
        top:SetPropagateMouseClicks(true)
        top:SetScript("OnMouseDown", function() table.insert(Log, "top down") end)
        local holder = CreateFrame("Frame", nil, UIParent)
        place(holder, 500)
        local picture = holder:CreateTexture("Picture")
        picture:SetAllPoints()
        picture:SetColorTexture(1, 1, 1)
        picture:EnableMouse(true)
        local events = CreateFrame("Frame")
        events:RegisterEvent("GLOBAL_REGION_MOUSE_DOWN")
        events:RegisterEvent("GLOBAL_REGION_MOUSE_UP")
        events:SetScript("OnEvent", function(_, event, region)
            table.insert(Log, event:match("_(%u+)$") .. " " .. (region and region:GetName() or "nothing"))
        end)
    "#;
    app.env.borrow().exec(frames).expect("frames");
    rebuild_hittable_cache(&app);
    let mut click = |x: f32, right: bool| {
        let at = Point::new(x, 420.0);
        app.handle_mouse_move(at);
        if right {
            app.handle_right_mouse_down(at);
            app.handle_right_mouse_up(at);
        } else {
            app.handle_mouse_down(at);
            app.handle_mouse_up(at);
        }
        let log = log_and_place(&app).0;
        let kept = log.split(", ").filter(|entry| !entry.starts_with("event"));
        kept.collect::<Vec<_>>().join(", ")
    };
    let both = "DOWN Top, top down, DOWN Below, below down, UP Top, UP Below, below up";
    assert_eq!(click(420.0, false), both);
    assert_eq!(click(420.0, true), both);
    assert_eq!(click(520.0, false), "DOWN Picture, UP Picture");
}

#[test]
fn a_window_follows_the_mouse_until_it_is_stopped_or_hidden() {
    let mut app = app_with_window();
    app.env.borrow().exec("Window:StartMoving()").unwrap();
    app.handle_mouse_move(Point::new(150.0, 400.0));
    app.handle_mouse_move(Point::new(170.0, 400.0));
    assert_eq!(log_and_place(&app).1, 120.0, "without a button");
    app.env
        .borrow()
        .exec("Window:StopMovingOrSizing()")
        .unwrap();
    app.handle_mouse_move(Point::new(190.0, 400.0));
    assert_eq!(log_and_place(&app).1, 120.0);

    app.handle_mouse_move(Point::new(150.0, 110.0));
    app.handle_mouse_down(Point::new(150.0, 110.0));
    app.handle_mouse_move(Point::new(160.0, 110.0));
    log_and_place(&app);
    app.env.borrow().exec("Window:Hide()").unwrap();
    app.handle_mouse_move(Point::new(180.0, 110.0));
    app.handle_mouse_up(Point::new(180.0, 110.0));
    app.env.borrow().exec("Window:Show()").unwrap();
    app.handle_mouse_move(Point::new(200.0, 110.0));
    let ended = "event GLOBAL_MOUSE_UP LeftButton".to_string();
    assert_eq!(log_and_place(&app), (ended, 130.0));
}

#[test]
fn a_button_on_a_title_bar_does_not_drag_it() {
    let mut app = app_with_window();
    app.handle_mouse_move(Point::new(285.0, 115.0));
    app.handle_mouse_down(Point::new(285.0, 115.0));
    app.handle_mouse_move(Point::new(275.0, 115.0));
    assert!(!app.dragging);
    app.handle_mouse_up(Point::new(285.0, 115.0));
    let scripts = "event GLOBAL_MOUSE_DOWN LeftButton, click, event GLOBAL_MOUSE_UP LeftButton";
    assert_eq!(log_and_place(&app), (scripts.to_string(), 100.0));
}
