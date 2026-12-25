use super::*;
use iced::advanced::renderer::Headless as _;
use iced::advanced::{clipboard, mouse};
use iced::{Event, Point, Size};
use iced_runtime::user_interface::{Cache, UserInterface};

const WINDOW: Size = Size::new(900.0, 760.0);
/// The control of the first row, and the first row of a list that opens below it.
const FIRST_CONTROL: Point = Point::new(210.0, 70.0);
const FIRST_OPTION: f32 = 96.0;
const OPTION_HEIGHT: f32 = 25.0;

fn choice(id: &str, label: &str, value: Value, options: Value) -> Value {
    json!({ "id": id, "label": label, "kind": "choice", "value": value, "options": options })
}

fn switch_item(id: &str, label: &str, value: bool) -> Value {
    json!({ "id": id, "label": label, "kind": "switch", "value": value })
}

fn one(item: Value) -> Value {
    let title = item["label"].clone();
    json!({ "groups": [{ "title": title, "items": [item] }] })
}

fn groups_of_players() -> Value {
    choice(
        "players",
        "Group",
        json!(5),
        json!([[1, "Alone"], [5, "5 players"], [20, "Raid of 20"]]),
    )
}

/// The menu alone in a window that nobody sees.
struct Screen {
    menu: GameMenu,
    renderer: iced::Renderer,
    cache: Cache,
    mouse: Point,
}

impl Screen {
    fn new(menu: Value) -> Self {
        let mut screen = Self {
            menu: GameMenu::default(),
            renderer: pollster::block_on(iced::Renderer::new(Font::DEFAULT, 16.into(), None))
                .expect("a graphics adapter"),
            cache: Cache::default(),
            mouse: Point::ORIGIN,
        };
        screen.menu.set(menu).unwrap();
        assert!(screen.menu.toggle());
        screen
    }

    fn send(&mut self, event: mouse::Event) -> (Vec<Message>, bool) {
        let mut messages = Vec::new();
        let mut ui = UserInterface::build(
            self.menu.view(),
            WINDOW,
            std::mem::take(&mut self.cache),
            &mut self.renderer,
        );
        let (_, statuses) = ui.update(
            &[Event::Mouse(event)],
            mouse::Cursor::Available(self.mouse),
            &mut self.renderer,
            &mut clipboard::Null,
            &mut messages,
        );
        self.cache = ui.into_cache();
        (messages, statuses == [iced::event::Status::Captured])
    }

    fn click(&mut self, at: Point) -> Vec<Message> {
        self.mouse = at;
        self.send(mouse::Event::CursorMoved { position: at });
        let mut messages = self
            .send(mouse::Event::ButtonPressed(mouse::Button::Left))
            .0;
        messages.extend(
            self.send(mouse::Event::ButtonReleased(mouse::Button::Left))
                .0,
        );
        messages
    }
}

#[test]
fn choosing_an_option_is_one_change() {
    let mut screen = Screen::new(one(groups_of_players()));
    assert!(screen.click(FIRST_CONTROL).is_empty(), "opens the list");
    let third = Point::new(FIRST_CONTROL.x, FIRST_OPTION + OPTION_HEIGHT * 2.0);
    let messages = screen.click(third);
    let [Message::MenuChanged(id, value)] = messages.as_slice() else {
        panic!("{messages:?}");
    };
    assert_eq!((id.as_str(), value), ("players", &json!(20)));
}

#[test]
fn a_switch_tells_its_new_state() {
    let mut screen = Screen::new(one(switch_item("combat", "In combat", true)));
    let messages = screen.click(Point::new(32.0, 68.0));
    let [Message::MenuChanged(id, value)] = messages.as_slice() else {
        panic!("{messages:?}");
    };
    assert_eq!((id.as_str(), value), ("combat", &json!(false)));
}

#[test]
fn only_its_sheet_takes_the_mouse_from_the_game() {
    let mut screen = Screen::new(one(groups_of_players()));
    let press = mouse::Event::ButtonPressed(mouse::Button::Left);
    screen.mouse = Point::new(CORNER.x + 4.0, CORNER.y + 4.0);
    assert!(screen.send(press).1);
    screen.mouse = Point::new(CORNER.x + WIDTH + 4.0, CORNER.y + 4.0);
    assert!(!screen.send(press).1);
    screen.menu.close();
    screen.mouse = Point::new(CORNER.x + 4.0, CORNER.y + 4.0);
    assert!(!screen.send(press).1);
}

#[test]
fn a_change_shows_at_once_and_the_front_end_has_the_last_word() {
    let mut menu = GameMenu::default();
    assert!(!menu.toggle(), "nothing to show yet");
    menu.set(one(groups_of_players())).unwrap();
    menu.change("players", json!(20));
    let shown = |menu: &GameMenu| match &menu.menu.as_ref().unwrap().groups[0].items[0].kind {
        Kind::Choice { value, .. } => value.clone(),
        Kind::Switch { value } => json!(value),
    };
    assert_eq!(shown(&menu), json!(20));
    menu.set(one(groups_of_players())).unwrap();
    assert_eq!(shown(&menu), json!(5));

    assert!(menu.set(json!({ "groups": [{ "title": "?" }] })).is_err());
    assert_eq!(shown(&menu), json!(5), "a broken message changes nothing");
}

#[test]
fn a_window_that_replaces_another_one_goes_on_with_its_menu() {
    let mut menu = GameMenu::default();
    let mut settings = one(groups_of_players());
    settings["open"] = json!(true);
    menu.set(settings).unwrap();
    assert!(menu.is_open());
    menu.set(one(groups_of_players())).unwrap();
    assert!(menu.is_open(), "new values do not close it");
    assert!(menu.close());
    assert!(!menu.close(), "the next Escape is for the game");
}
