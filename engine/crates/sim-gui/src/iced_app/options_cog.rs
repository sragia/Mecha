//! Cogwheel over the bare game window. It opens the menu of `game_menu`.
//!
//! The shell draws it over the finished scene. It is not a frame of the simulated UI,
//! and screenshots do not contain it because they render the scene only.

use std::time::{Duration, Instant};

use iced::widget::canvas::{self, Canvas, Frame, Geometry, Path, Stroke, Text};
use iced::{Color, Element, Event, Length, Point, Rectangle, Renderer, Size, Theme, mouse, window};

use super::Message;

/// One line on stdout, which the front end reads as "open the options".
const OPTIONS_REQUEST: &str = r#"@@MECHA {"t":"options"}"#;

const DIAMETER: f32 = 28.0;
const CENTER: Point = Point::new(24.0, 24.0);
/// The cogwheel appears while the mouse is in this corner of the window.
const ZONE: Size = Size::new(120.0, 80.0);
/// Room for the cogwheel and its label.
const CANVAS: Size = Size::new(170.0, ZONE.height);
const LABEL: &str = "Mecha options";

const FADE_IN: Duration = Duration::from_millis(150);
const STAY: Duration = Duration::from_secs(1);
const FADE_OUT: Duration = Duration::from_millis(300);

/// `open` tells whether its menu is open: then it stays, as the way to close it.
pub(super) fn view<'a>(open: bool) -> Element<'a, Message> {
    Canvas::new(OptionsCog { open })
        .width(Length::Fixed(CANVAS.width))
        .height(Length::Fixed(CANVAS.height))
        .into()
}

pub(super) fn request_options() {
    super::game_menu::tell_front_end(OPTIONS_REQUEST);
}

/// Opacity over time. The mouse decides the direction, the clock of the caller the pace.
#[derive(Debug, Default)]
struct Fade {
    opacity: f32,
    wanted: bool,
    advanced_at: Option<Instant>,
    left_at: Option<Instant>,
}

#[derive(Debug, PartialEq)]
enum NextStep {
    Rest,
    NextFrame,
    At(Instant),
}

impl Fade {
    fn is_visible(&self) -> bool {
        self.opacity > 0.0
    }

    /// Returns whether the fade has to run.
    fn set_wanted(&mut self, wanted: bool) -> bool {
        let changed = self.wanted != wanted;
        self.wanted = wanted;
        if changed {
            self.advanced_at = None;
            self.left_at = None;
        }
        changed && (wanted || self.is_visible())
    }

    fn advance(&mut self, now: Instant) -> NextStep {
        let elapsed = self
            .advanced_at
            .replace(now)
            .map_or(Duration::ZERO, |before| {
                now.saturating_duration_since(before)
            });
        if self.wanted {
            self.opacity = (self.opacity + share(elapsed, FADE_IN)).min(1.0);
            return if self.opacity < 1.0 {
                NextStep::NextFrame
            } else {
                NextStep::Rest
            };
        }
        if !self.is_visible() {
            return NextStep::Rest;
        }
        let fades_from = *self.left_at.get_or_insert(now) + STAY;
        if now < fades_from {
            return NextStep::At(fades_from);
        }
        let fading = elapsed.min(now - fades_from);
        self.opacity = (self.opacity - share(fading, FADE_OUT)).max(0.0);
        if self.is_visible() {
            NextStep::NextFrame
        } else {
            NextStep::Rest
        }
    }
}

fn share(elapsed: Duration, whole: Duration) -> f32 {
    elapsed.as_secs_f32() / whole.as_secs_f32()
}

#[derive(Debug, Default)]
struct State {
    fade: Fade,
    /// The mouse is in the corner, and not with a drag from elsewhere.
    near: bool,
    /// The left button went down on the cogwheel and is still held.
    armed: bool,
    /// Buttons that went down elsewhere. Such a drag belongs to the game UI.
    foreign_buttons: Vec<mouse::Button>,
}

impl State {
    fn takes_mouse(&self, bounds: Rectangle, cursor: mouse::Cursor) -> bool {
        self.fade.is_visible()
            && self.foreign_buttons.is_empty()
            && cursor.position_in(bounds).is_some_and(is_on_cog)
    }

    fn mouse_event(
        &mut self,
        open: bool,
        event: &mouse::Event,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Option<canvas::Action<Message>> {
        match event {
            mouse::Event::CursorMoved { .. } | mouse::Event::CursorLeft => {
                self.near = !matches!(event, mouse::Event::CursorLeft)
                    && self.foreign_buttons.is_empty()
                    && cursor.position_in(bounds).is_some_and(is_in_zone);
                self.fade
                    .set_wanted(open || self.near)
                    .then(canvas::Action::request_redraw)
            }
            mouse::Event::ButtonPressed(button) => {
                if !self.takes_mouse(bounds, cursor) {
                    if !self.foreign_buttons.contains(button) {
                        self.foreign_buttons.push(*button);
                    }
                    return None;
                }
                self.armed |= *button == mouse::Button::Left;
                Some(canvas::Action::capture())
            }
            mouse::Event::ButtonReleased(button) => {
                self.foreign_buttons.retain(|held| held != button);
                let clicked = *button == mouse::Button::Left
                    && std::mem::take(&mut self.armed)
                    && self.takes_mouse(bounds, cursor);
                clicked.then(|| canvas::Action::publish(Message::CogPressed).and_capture())
            }
            mouse::Event::WheelScrolled { .. } if self.takes_mouse(bounds, cursor) => {
                Some(canvas::Action::capture())
            }
            _ => None,
        }
    }
}

fn is_on_cog(position: Point) -> bool {
    position.distance(CENTER) <= DIAMETER / 2.0
}

fn is_in_zone(position: Point) -> bool {
    Rectangle::with_size(ZONE).contains(position)
}

struct OptionsCog {
    open: bool,
}

impl canvas::Program<Message> for OptionsCog {
    type State = State;

    fn update(
        &self,
        state: &mut State,
        event: &Event,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Option<canvas::Action<Message>> {
        match event {
            Event::Mouse(event) => state.mouse_event(self.open, event, bounds, cursor),
            Event::Window(window::Event::RedrawRequested(now)) => {
                state.fade.set_wanted(self.open || state.near);
                match state.fade.advance(*now) {
                    NextStep::Rest => None,
                    NextStep::NextFrame => Some(canvas::Action::request_redraw()),
                    NextStep::At(time) => Some(canvas::Action::request_redraw_at(time)),
                }
            }
            // The release of a button may never arrive once another window has the focus.
            Event::Window(window::Event::Unfocused) => {
                state.armed = false;
                state.foreign_buttons.clear();
                None
            }
            _ => None,
        }
    }

    fn draw(
        &self,
        state: &State,
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Vec<Geometry> {
        if !state.fade.is_visible() {
            return Vec::new();
        }
        let mut frame = Frame::new(renderer, bounds.size());
        let hovered = state.takes_mouse(bounds, cursor);
        draw_cog(&mut frame, state.fade.opacity, hovered || self.open);
        if hovered && !self.open {
            draw_label(&mut frame, state.fade.opacity);
        }
        vec![frame.into_geometry()]
    }

    fn mouse_interaction(
        &self,
        state: &State,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> mouse::Interaction {
        // Any other value than None would hide the cursor from the game UI below.
        if state.takes_mouse(bounds, cursor) {
            mouse::Interaction::Pointer
        } else {
            mouse::Interaction::None
        }
    }
}

fn plate_color(opacity: f32) -> Color {
    Color::from_rgba(0.06, 0.07, 0.09, 0.72 * opacity)
}

fn draw_cog(frame: &mut Frame, opacity: f32, hovered: bool) {
    let icon = Color::from_rgba(0.95, 0.96, 0.98, if hovered { 1.0 } else { 0.85 } * opacity);
    let radius = DIAMETER / 2.0;
    frame.fill(&Path::circle(CENTER, radius), plate_color(opacity));
    frame.stroke(
        &Path::circle(CENTER, radius - 0.5),
        Stroke::default()
            .with_width(1.0)
            .with_color(Color::from_rgba(1.0, 1.0, 1.0, 0.25 * opacity)),
    );
    frame.fill(
        &cogwheel(),
        canvas::Fill {
            style: canvas::Style::Solid(icon),
            rule: canvas::fill::Rule::EvenOdd,
        },
    );
}

/// Body, teeth and hole as one path. As parts of their own they would overlap or
/// leave gaps, which show while the wheel is translucent.
fn cogwheel() -> Path {
    const TEETH: u8 = 8;
    const BODY_RADIUS: f32 = 6.2;
    const TOOTH_RADIUS: f32 = 8.8;
    const HOLE_RADIUS: f32 = 3.0;
    // Corners of a tooth: angle from its middle and distance from the centre.
    const CORNERS: [(f32, f32); 4] = [
        (-0.28, BODY_RADIUS),
        (-0.14, TOOTH_RADIUS),
        (0.14, TOOTH_RADIUS),
        (0.28, BODY_RADIUS),
    ];
    let mut outline = (0..TEETH).flat_map(|tooth| {
        let middle = f32::from(tooth) * std::f32::consts::TAU / f32::from(TEETH);
        CORNERS.map(|(turn, distance)| {
            let (sin, cos) = (middle + turn).sin_cos();
            CENTER + iced::Vector::new(distance * cos, distance * sin)
        })
    });
    Path::new(|path| {
        if let Some(first) = outline.next() {
            path.move_to(first);
        }
        outline.for_each(|corner| path.line_to(corner));
        path.close();
        path.circle(CENTER, HOLE_RADIUS);
    })
}

fn draw_label(frame: &mut Frame, opacity: f32) {
    let corner = Point::new(CENTER.x + DIAMETER / 2.0 + 6.0, CENTER.y - 11.0);
    let size = Size::new(102.0, 22.0);
    frame.fill(
        &Path::rounded_rectangle(corner, size, 6.0.into()),
        plate_color(opacity),
    );
    frame.fill_text(Text {
        content: LABEL.to_string(),
        position: Point::new(corner.x + size.width / 2.0, CENTER.y),
        color: Color::from_rgba(0.95, 0.96, 0.98, opacity),
        size: 13.0.into(),
        align_x: iced::alignment::Horizontal::Center.into(),
        align_y: iced::alignment::Vertical::Center,
        ..Text::default()
    });
}

#[cfg(test)]
#[path = "options_cog_tests.rs"]
mod tests;
