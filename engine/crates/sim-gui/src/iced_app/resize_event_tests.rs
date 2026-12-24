use super::*;
use crate::iced_app::app::AppInit;
use crate::iced_app::state::CanvasMessage;
use iced::Size;
use std::cell::RefCell;
use std::rc::Rc;
use tokio::sync::mpsc;
use wow_ui_sim::screen::ScreenKind;
use wow_ui_sim::texture::TextureManager;

fn build_test_app() -> App {
    let env = Rc::new(RefCell::new(
        WowLuaEnv::new().expect("Failed to create Lua environment"),
    ));
    env.borrow().set_screen_mode(ScreenKind::Game);

    let texture_manager = Rc::new(RefCell::new(TextureManager::new()));
    let font_system = Rc::new(RefCell::new(wow_ui_sim::render::WowFontSystem::new()));
    let glyph_atlas = Rc::new(RefCell::new(wow_ui_sim::render::GlyphAtlas::new()));
    let (_cmd_tx, cmd_rx) = mpsc::channel(1);
    let (_lua_tx, lua_rx) = std::sync::mpsc::channel();

    App::build_app(AppInit {
        env,
        log_messages: Vec::new(),
        texture_manager,
        font_system,
        glyph_atlas,
        cmd_rx,
        lua_rx,
        debug_borders: false,
        debug_anchors: false,
        saved_vars: None,
        config: wow_ui_sim::config::SimConfig::default(),
    })
}

// Retail (12.0.5, live probe via docs/addons/ScaleEventProbe) fires
// DISPLAY_SIZE_CHANGED then UI_SCALE_CHANGED as an ordered pair on every
// display/scale recalculation; neither event ever fires alone. See
// docs/wiki/investigations/display-size-ui-scale-events.md.
#[test]
fn resizing_window_fires_display_size_changed_then_ui_scale_changed() {
    let app = build_test_app();
    app.env.borrow().set_screen_size(800.0, 600.0);
    app.env
        .borrow()
        .exec(
            r#"
            __event_order = {}
            local frame = CreateFrame("Frame")
            frame:RegisterEvent("DISPLAY_SIZE_CHANGED")
            frame:RegisterEvent("UI_SCALE_CHANGED")
            frame:SetScript("OnEvent", function(_, event)
                table.insert(__event_order, event)
            end)
            "#,
        )
        .expect("event counter setup should succeed");

    app.sync_screen_size_to_state(Size::new(1024.0, 768.0));

    let order: String = app
        .env
        .borrow()
        .eval("return table.concat(__event_order, ',')")
        .expect("event order should be readable");
    assert_eq!(
        order, "DISPLAY_SIZE_CHANGED,UI_SCALE_CHANGED",
        "window resize should fire the retail event pair, display-first"
    );
}

#[test]
fn ui_scale_cvar_change_fires_pair_before_cvar_update() {
    let app = build_test_app();
    app.env
        .borrow()
        .state()
        .borrow()
        .cvars
        .set("useUiScale", "1");
    app.env
        .borrow()
        .exec(
            r#"
            local function captureScaleCVarOrder(cvarName, requestedValue, expectedScale)
                local events = {}
                local oldValue = GetCVar(cvarName)
                local frame = CreateFrame("Frame")
                frame:RegisterEvent("DISPLAY_SIZE_CHANGED")
                frame:RegisterEvent("UI_SCALE_CHANGED")
                frame:RegisterEvent("CVAR_UPDATE")
                frame:SetScript("OnEvent", function(_, event, name, value)
                    local pairStateMatches = GetCVar(cvarName) == oldValue
                        and math.abs(UIParent:GetEffectiveScale() - expectedScale) < 0.0001
                    local cvarStateMatches = name == cvarName
                        and tostring(value) == tostring(requestedValue)
                        and GetCVar(cvarName) == tostring(requestedValue)
                    table.insert(events, table.concat({
                        event,
                        tostring(event == "CVAR_UPDATE" and cvarStateMatches or pairStateMatches),
                    }, ":"))
                end)

                SetCVar(cvarName, requestedValue)
                frame:UnregisterAllEvents()
                return table.concat(events, "|")
            end

            __ui_scale_order = captureScaleCVarOrder("uiScale", 0.8, 0.8)
            __use_ui_scale_order = captureScaleCVarOrder("useUiScale", 0, 0.8)
            "#,
        )
        .expect("UI scale CVar probe should succeed");

    let order: String = app
        .env
        .borrow()
        .eval("return __ui_scale_order .. ';' .. __use_ui_scale_order")
        .expect("UI scale CVar event order should be readable");
    assert_eq!(
        order,
        "DISPLAY_SIZE_CHANGED:true|UI_SCALE_CHANGED:true|CVAR_UPDATE:true;\
         DISPLAY_SIZE_CHANGED:true|UI_SCALE_CHANGED:true|CVAR_UPDATE:true"
    );
}

// Retail fires the display/scale pair before PLAYER_LOGIN and never after it
// at startup (live probe, see the wiki investigation page).
#[test]
fn startup_fires_display_scale_pair_before_player_login_not_after() {
    let env = WowLuaEnv::new().expect("Failed to create Lua environment");
    env.set_screen_mode(ScreenKind::Game);
    env.exec(
        r#"
        __startup_seq = {}
        local frame = CreateFrame("Frame")
        frame:RegisterEvent("DISPLAY_SIZE_CHANGED")
        frame:RegisterEvent("UI_SCALE_CHANGED")
        frame:RegisterEvent("PLAYER_LOGIN")
        frame:SetScript("OnEvent", function(_, event)
            table.insert(__startup_seq, event)
        end)
        "#,
    )
    .expect("startup sequence recorder should install");

    wow_ui_sim::startup::fire_startup_events_headless(&env);

    let seq: String = env
        .eval("return table.concat(__startup_seq, ',')")
        .expect("startup sequence should be readable");
    assert!(
        seq.contains("DISPLAY_SIZE_CHANGED,UI_SCALE_CHANGED,PLAYER_LOGIN"),
        "pair should fire immediately before PLAYER_LOGIN, got: {seq}"
    );
    let after_login = seq.split("PLAYER_LOGIN").nth(1).unwrap_or("");
    assert!(
        !after_login.contains("DISPLAY_SIZE_CHANGED") && !after_login.contains("UI_SCALE_CHANGED"),
        "pair must not fire after PLAYER_LOGIN at startup, got: {seq}"
    );
}

/// Click the center of `name` the way the window reports it, in window points.
fn press_frame_center(app: &App, bounds: iced::Rectangle, name: &str) -> Option<u64> {
    use iced::widget::shader::Program;
    let (left, bottom, width, height, scale): (f32, f32, f32, f32, f32) = app
        .env
        .borrow()
        .eval(&format!(
            "local x, y, w, h = {name}:GetRect(); return x, y, w, h, {name}:GetEffectiveScale()"
        ))
        .unwrap();
    let points = bounds.height / 768.0;
    let position = iced::Point::new(
        bounds.x + (left + width / 2.0) * scale * points,
        bounds.y + bounds.height - (bottom + height / 2.0) * scale * points,
    );
    let action = Program::update(
        &app,
        &mut (),
        &iced::Event::Mouse(iced::mouse::Event::ButtonPressed(iced::mouse::Button::Left)),
        bounds,
        iced::mouse::Cursor::Available(position),
    );
    let Some(Message::CanvasEvent(CanvasMessage::MouseDown(point))) =
        action.and_then(|action| action.into_inner().0)
    else {
        panic!("the press was not over the canvas");
    };
    app.hit_test(point)
}

/// The canvas is 768 units high for every window, like the client's, and UIParent has the
/// client's automatic scale on top of it.
#[test]
fn windows_use_the_clients_canvas_for_their_physical_size() {
    // Window points, pixels per point, and the expected UIParent size.
    let cases = [
        ((1010.0, 576.0), 2.0, (1010.0 / 576.0 * 768.0, 768.0)),
        ((1920.0, 1080.0), 1.0, (1920.0 / 1080.0 * 768.0, 768.0)),
        ((2560.0, 1440.0), 1.0, (2560.0 / 1440.0 * 1200.0, 1200.0)),
    ];
    let app = build_test_app();
    app.env
        .borrow()
        .exec(
            "local b = CreateFrame('Button', 'CornerButton', UIParent); b:SetSize(24, 24); \
             b:SetPoint('BOTTOMRIGHT', -4, 4); b:EnableMouse(true)",
        )
        .unwrap();
    for ((width, height), window_scale, expected) in cases {
        app.window_scale.set(window_scale);
        app.record_canvas_size(Size::new(width, height));
        app.sync_screen_size_to_state(app.display_pixels().unwrap());

        let (ui_width, ui_height, screen_width, screen_height): (f32, f32, f32, f32) = app
            .env
            .borrow()
            .eval(
                "local w, h = UIParent:GetSize(); return w, h, GetScreenWidth(), GetScreenHeight()",
            )
            .unwrap();
        let (physical_width, physical_height): (f32, f32) = app
            .env
            .borrow()
            .eval("return GetPhysicalScreenSize()")
            .unwrap();
        let label = format!("{width}x{height}@{window_scale}");
        assert!((ui_width - expected.0).abs() < 0.01, "{label}: {ui_width}");
        assert!(
            (ui_height - expected.1).abs() < 0.01,
            "{label}: {ui_height}"
        );
        assert!(
            (screen_width - expected.0).abs() < 0.01,
            "{label}: {screen_width}"
        );
        assert!(
            (screen_height - expected.1).abs() < 0.01,
            "{label}: {screen_height}"
        );
        assert_eq!(
            (physical_width, physical_height),
            (width * window_scale, height * window_scale)
        );
        assert_eq!(app.screen_size.get().height, 768.0);
        let raster_scale = app.glyph_atlas.borrow().raster_scale();
        assert_eq!(raster_scale, height * window_scale / 768.0, "{label}");

        let bounds = iced::Rectangle::new(iced::Point::ORIGIN, Size::new(width, height));
        let button = app
            .env
            .borrow()
            .state()
            .borrow()
            .widgets
            .get_id_by_name("CornerButton");
        assert_eq!(
            press_frame_center(&app, bounds, "CornerButton"),
            button,
            "{label}"
        );
    }
}

#[test]
fn ui_scale_cvars_and_lua_scale_survive_a_resize() {
    let app = build_test_app();
    let scale = || {
        app.env
            .borrow()
            .eval::<f32>("return UIParent:GetScale()")
            .unwrap()
    };
    app.sync_screen_size_to_state(Size::new(2560.0, 1440.0));
    assert_eq!(scale(), 0.64);
    let set = |code: &str| app.env.borrow().exec(code).unwrap();
    set("SetCVar('uiScale', 0.9); SetCVar('useUiScale', 1)");
    assert_eq!(scale(), 0.9);
    set("SetCVar('uiScale', 0.5)");
    assert_eq!(scale(), 0.64, "the client ignores a uiScale below 0.64");
    app.sync_screen_size_to_state(Size::new(1432.0, 895.0));
    assert!((scale() - 768.0 / 895.0).abs() < 1e-4);
    set("SetCVar('useUiScale', 0)");
    assert_eq!(scale(), 1.0);
    set("UIParent:SetScale(768 / 1440)");
    app.sync_screen_size_to_state(Size::new(2560.0, 1440.0));
    assert!((scale() - 768.0 / 1440.0).abs() < 1e-4);
}
