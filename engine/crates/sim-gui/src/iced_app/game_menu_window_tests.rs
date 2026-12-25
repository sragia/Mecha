//! The gear and its menu over a running game: who gets the mouse and the keys.

use std::time::{Duration, Instant};

use iced::advanced::renderer::{self, Headless as _};
use iced::advanced::{clipboard, mouse};
use iced::{Color, Event, Font, Point, Size, Theme, window};
use iced_runtime::user_interface::{Cache, UserInterface};
use serde_json::json;
use wow_ui_sim::screen::ScreenKind;

use super::super::Message;
use super::super::app::App;
use super::super::mouse::mouse_test_modules::test_support::{
    build_test_app, rebuild_hittable_cache,
};

const WINDOW: Size = Size::new(800.0, 600.0);
const GEAR: Point = Point::new(24.0, 24.0);
/// On the first switch of the open menu, where the game has a button.
const SWITCH: Point = Point::new(32.0, 68.0);
const GAME: Point = Point::new(700.0, 68.0);

struct GameWindow {
    app: App,
    size: Size,
    renderer: iced::Renderer,
    cache: Cache,
    mouse: Point,
    now: Instant,
}

impl GameWindow {
    fn new() -> Self {
        let app = build_test_app(ScreenKind::Game);
        app.env
            .borrow()
            .exec(
                r#"
                clicks = 0
                local button = CreateFrame("Button", "Everywhere", UIParent)
                button:SetAllPoints()
                button:SetScript("OnClick", function() clicks = clicks + 1 end)
                "#,
            )
            .unwrap();
        rebuild_hittable_cache(&app);
        Self {
            app,
            size: WINDOW,
            renderer: pollster::block_on(iced::Renderer::new(Font::DEFAULT, 16.into(), None))
                .expect("a graphics adapter"),
            cache: Cache::default(),
            mouse: Point::ORIGIN,
            now: Instant::now(),
        }
    }

    fn send(&mut self, event: Event) -> Vec<Message> {
        let mut messages = Vec::new();
        let mut ui = UserInterface::build(
            self.app.bare_view(),
            self.size,
            std::mem::take(&mut self.cache),
            &mut self.renderer,
        );
        ui.update(
            &[event],
            mouse::Cursor::Available(self.mouse),
            &mut self.renderer,
            &mut clipboard::Null,
            &mut messages,
        );
        self.cache = ui.into_cache();
        for message in messages.clone() {
            let _ = self.app.update(message);
        }
        messages
    }

    fn move_to(&mut self, position: Point) {
        self.mouse = position;
        self.send(Event::Mouse(mouse::Event::CursorMoved { position }));
        // The gear fades in.
        for _ in 0..12 {
            self.now += Duration::from_millis(16);
            self.send(Event::Window(window::Event::RedrawRequested(self.now)));
        }
    }

    fn click(&mut self, position: Point) -> Vec<Message> {
        self.move_to(position);
        let mut messages = self.send(Event::Mouse(mouse::Event::ButtonPressed(
            mouse::Button::Left,
        )));
        messages.extend(self.send(Event::Mouse(mouse::Event::ButtonReleased(
            mouse::Button::Left,
        ))));
        messages
    }

    fn clicks_in_the_game(&self) -> i32 {
        self.app.env.borrow().eval("return clicks").unwrap()
    }

    fn press_escape(&mut self) {
        let key = Message::KeyPress("ESCAPE".to_string(), None, Instant::now());
        let _ = self.app.update(key);
    }

    fn is_menu_open(&self) -> bool {
        self.app.game_menu.is_open()
    }

    fn offer(&mut self) {
        let item =
            json!({ "id": "combat", "label": "In combat", "kind": "switch", "value": false });
        let groups = json!([{ "title": "In combat", "items": [item] }]);
        self.app.game_menu.set(json!({ "groups": groups })).unwrap();
    }
}

#[test]
fn the_gear_opens_a_menu_that_keeps_the_mouse_from_the_game() {
    let mut window = GameWindow::new();
    window.click(SWITCH);
    assert_eq!(window.clicks_in_the_game(), 1);

    window.offer();
    window.click(GEAR);
    assert!(window.is_menu_open());
    assert_eq!(window.clicks_in_the_game(), 1, "the gear is not the game");

    let messages = window.click(SWITCH);
    assert!(
        messages
            .iter()
            .any(|message| matches!(message, Message::MenuChanged(id, _) if id == "combat")),
        "{messages:?}"
    );
    assert_eq!(window.clicks_in_the_game(), 1);

    window.click(GAME);
    assert_eq!(window.clicks_in_the_game(), 2, "the game goes on beside it");
    assert!(window.is_menu_open());

    window.click(GEAR);
    assert!(!window.is_menu_open());
    window.click(SWITCH);
    assert_eq!(window.clicks_in_the_game(), 3);
}

#[test]
fn escape_closes_the_menu_before_it_reaches_the_game() {
    let mut window = GameWindow::new();
    window
        .app
        .env
        .borrow()
        .exec(
            r#"
            escapes = 0
            local frame = CreateFrame("Frame", nil, UIParent)
            frame:EnableKeyboard(true)
            frame:SetScript("OnKeyDown", function(_, key)
                if key == "ESCAPE" then escapes = escapes + 1 end
            end)
            "#,
        )
        .unwrap();
    let escapes =
        |window: &GameWindow| -> i32 { window.app.env.borrow().eval("return escapes").unwrap() };
    window.offer();
    window.click(GEAR);
    window.press_escape();
    assert!(!window.is_menu_open());
    assert_eq!(escapes(&window), 0);
    window.press_escape();
    assert_eq!(escapes(&window), 1);
}

#[test]
fn without_settings_the_gear_opens_nothing_here() {
    let mut window = GameWindow::new();
    let messages = window.click(GEAR);
    assert!(
        messages
            .iter()
            .any(|message| matches!(message, Message::CogPressed))
    );
    assert!(!window.is_menu_open());
}

/// Not a check: draws the window with its open menu to look at.
/// `MECHA_MENU=<settings.json> MECHA_MENU_PICTURE=<file.png>`, with `MECHA_MENU_GAME=<picture>` of a
/// game behind it, `MECHA_MENU_SIZE=<width>x<height>` in points and `MECHA_MENU_CLICK=<x>,<y>`.
#[test]
fn picture_to_look_at() {
    const SCALE: f32 = 2.0;
    let setting = |name: &str| std::env::var(name).ok();
    let (Some(menu), Some(file)) = (setting("MECHA_MENU"), setting("MECHA_MENU_PICTURE")) else {
        return;
    };
    let pair = |text: String, between: char| {
        let (first, second) = text.split_once(between).unwrap();
        (first.parse().unwrap(), second.parse().unwrap())
    };
    let mut window = GameWindow::new();
    if let Some(size) = setting("MECHA_MENU_SIZE") {
        window.size = pair(size, 'x').into();
    }
    if let Some(game) = setting("MECHA_MENU_GAME") {
        let show = format!("Everywhere:Hide() assert(A_Admin.SetWorldBackground({game:?}))");
        window.app.env.borrow().exec(&show).unwrap();
    }
    let menu = serde_json::from_str(&std::fs::read_to_string(menu).unwrap()).unwrap();
    window.app.game_menu.set(menu).unwrap();
    window.click(GEAR);
    if let Some(click) = setting("MECHA_MENU_CLICK") {
        window.click(pair(click, ',').into());
    }

    let cursor = mouse::Cursor::Available(window.mouse);
    let mut ui = UserInterface::build(
        window.app.bare_view(),
        window.size,
        window.cache,
        &mut window.renderer,
    );
    // Lists that are open are laid out here.
    ui.update(
        &[Event::Window(window::Event::RedrawRequested(window.now))],
        cursor,
        &mut window.renderer,
        &mut clipboard::Null,
        &mut Vec::new(),
    );
    let style = renderer::Style {
        text_color: Color::WHITE,
    };
    ui.draw(&mut window.renderer, &Theme::Dark, &style, cursor);
    let size = Size::new(
        (window.size.width * SCALE) as u32,
        (window.size.height * SCALE) as u32,
    );
    let pixels = window.renderer.screenshot(size, SCALE, Color::BLACK);
    image::RgbaImage::from_raw(size.width, size.height, pixels)
        .unwrap()
        .save(file)
        .unwrap();
}
