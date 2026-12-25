use super::*;
use iced::widget::canvas::Program as _;

const BOUNDS: Rectangle = Rectangle {
    x: 0.0,
    y: 0.0,
    width: CANVAS.width,
    height: CANVAS.height,
};
const FRAME: Duration = Duration::from_millis(16);

/// A window with only the cogwheel in it, whose time is simulated.
struct Window {
    state: State,
    open: bool,
    now: Instant,
    mouse: Point,
}

impl Window {
    fn new() -> Self {
        Self {
            state: State::default(),
            open: false,
            now: Instant::now(),
            mouse: Point::new(600.0, 400.0),
        }
    }

    fn send(&mut self, event: Event) -> (Option<Message>, bool) {
        let cursor = mouse::Cursor::Available(self.mouse);
        OptionsCog { open: self.open }
            .update(&mut self.state, &event, BOUNDS, cursor)
            .map_or((None, false), |action| {
                let (message, _, status) = action.into_inner();
                (message, status == iced::event::Status::Captured)
            })
    }

    fn move_to(&mut self, x: f32, y: f32) {
        self.mouse = Point::new(x, y);
        let position = self.mouse;
        self.send(Event::Mouse(mouse::Event::CursorMoved { position }));
    }

    fn press(&mut self, button: mouse::Button) -> bool {
        self.send(Event::Mouse(mouse::Event::ButtonPressed(button)))
            .1
    }

    fn release(&mut self, button: mouse::Button) -> (Option<Message>, bool) {
        self.send(Event::Mouse(mouse::Event::ButtonReleased(button)))
    }

    fn run(&mut self, time: Duration) {
        let end = self.now + time;
        while self.now < end {
            self.now += FRAME;
            self.send(Event::Window(window::Event::RedrawRequested(self.now)));
        }
    }

    fn interaction(&self) -> mouse::Interaction {
        let cursor = mouse::Cursor::Available(self.mouse);
        OptionsCog { open: self.open }.mouse_interaction(&self.state, BOUNDS, cursor)
    }

    fn show(&mut self) {
        self.move_to(CENTER.x, CENTER.y);
        self.run(FADE_IN + FRAME * 2);
        assert_eq!(self.state.fade.opacity, 1.0);
    }
}

#[test]
fn it_fades_in_near_the_corner_and_out_a_second_after_the_mouse_left() {
    let mut window = Window::new();
    window.run(STAY);
    assert!(!window.state.fade.is_visible());
    window.move_to(121.0, 40.0);
    window.run(STAY);
    assert!(!window.state.fade.is_visible());

    window.move_to(119.0, 79.0);
    window.run(FADE_IN / 2);
    let halfway = window.state.fade.opacity;
    assert!(halfway > 0.1 && halfway < 0.9, "{halfway}");
    window.run(FADE_IN);
    assert_eq!(window.state.fade.opacity, 1.0);
    window.run(STAY * 5);
    assert_eq!(window.state.fade.opacity, 1.0);

    window.move_to(500.0, 300.0);
    window.run(STAY - FRAME * 2);
    assert_eq!(window.state.fade.opacity, 1.0);
    window.run(FADE_OUT / 2);
    assert!(window.state.fade.opacity < 1.0 && window.state.fade.is_visible());
    window.run(FADE_OUT);
    assert!(!window.state.fade.is_visible());
}

#[test]
fn a_late_frame_does_not_skip_the_fade() {
    let mut fade = Fade::default();
    let start = Instant::now();
    fade.set_wanted(true);
    assert_eq!(fade.advance(start), NextStep::NextFrame);
    assert_eq!(fade.advance(start + FADE_IN), NextStep::Rest);
    fade.set_wanted(false);
    let left = start + Duration::from_secs(5);
    assert_eq!(fade.advance(left), NextStep::At(left + STAY));
    assert_eq!(fade.advance(left + STAY), NextStep::NextFrame);
    assert_eq!(fade.opacity, 1.0);
    assert_eq!(fade.advance(left + STAY + FADE_OUT), NextStep::Rest);
    assert!(!fade.is_visible());
}

#[test]
fn only_the_visible_wheel_takes_a_click() {
    let mut window = Window::new();
    window.move_to(CENTER.x, CENTER.y);
    assert!(!window.press(mouse::Button::Left), "invisible");
    assert!(window.release(mouse::Button::Left).0.is_none());

    window.show();
    assert_eq!(window.interaction(), mouse::Interaction::Pointer);
    assert!(window.press(mouse::Button::Left));
    let (message, captured) = window.release(mouse::Button::Left);
    assert!(matches!(message, Some(Message::CogPressed)) && captured);

    // The corner of its square and the label are not the wheel.
    for (x, y) in [(CENTER.x + 13.0, CENTER.y + 13.0), (70.0, CENTER.y)] {
        window.move_to(x, y);
        assert_eq!(window.interaction(), mouse::Interaction::None);
        assert!(!window.press(mouse::Button::Left));
        assert!(window.release(mouse::Button::Left).0.is_none());
    }
}

#[test]
fn a_press_that_ends_or_starts_elsewhere_is_no_click() {
    let mut window = Window::new();
    window.show();
    assert!(window.press(mouse::Button::Left));
    window.move_to(80.0, 60.0);
    assert!(window.release(mouse::Button::Left).0.is_none());

    assert!(!window.press(mouse::Button::Left));
    window.move_to(CENTER.x, CENTER.y);
    assert_eq!(window.interaction(), mouse::Interaction::None);
    assert!(window.release(mouse::Button::Left).0.is_none());
}

#[test]
fn dragging_a_frame_into_the_corner_does_not_show_it() {
    let mut window = Window::new();
    window.press(mouse::Button::Left);
    window.move_to(CENTER.x, CENTER.y);
    window.run(STAY);
    assert!(!window.state.fade.is_visible());
    window.release(mouse::Button::Left);
    window.move_to(CENTER.x + 1.0, CENTER.y);
    window.run(FADE_IN);
    assert!(window.state.fade.is_visible());
}

#[test]
fn it_stays_while_its_menu_is_open() {
    let mut window = Window::new();
    window.show();
    window.open = true;
    window.move_to(700.0, 500.0);
    window.run(STAY * 5);
    assert_eq!(window.state.fade.opacity, 1.0);

    // Closed with a key: the mouse is elsewhere and does not move.
    window.open = false;
    window.run(STAY + FADE_OUT + FRAME * 3);
    assert!(!window.state.fade.is_visible());
}

#[test]
fn the_request_is_the_line_that_the_front_end_reads() {
    let json = OPTIONS_REQUEST.strip_prefix("@@MECHA ").unwrap();
    let value: serde_json::Value = serde_json::from_str(json).unwrap();
    assert_eq!(value, serde_json::json!({ "t": "options" }));
}
