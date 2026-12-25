//! The menu under the cogwheel: what the front end lets the user change, over the running game.
//!
//! The front end sends every setting with its options (`SetMenu`) and reads one line on stdout for each
//! change. What the settings mean is only known there.

use std::io::Write as _;

use iced::font::{Family, Weight};
use iced::widget::{
    button, checkbox, column, container, opaque, pick_list, row, rule, scrollable, space, text,
};
use iced::{Background, Border, Color, Element, Font, Length, Padding, Shadow, Theme, Vector};
use serde::Deserialize;
use serde_json::{Value, json};

use super::Message;

const WIDTH: f32 = 292.0;
const CONTROL_WIDTH: f32 = 160.0;
/// The corner of the sheet, right below the cogwheel.
const CORNER: Vector = Vector::new(10.0, 44.0);
/// Space that stays free below the sheet in a low window.
const BELOW: f32 = 10.0;
const INNER: f32 = 14.0;
const TEXT: f32 = 13.0;
/// Longer lists scroll.
const LIST_HEIGHT: f32 = 330.0;
/// Height of an option: a line of text with its padding.
const OPTION_HEIGHT: f32 = TEXT * 1.3 + 8.0;
/// The font of the system's own menus. By its name, because a generic family takes the bold
/// letters from another font.
const FONT: Font = Font {
    family: if cfg!(target_os = "macos") {
        Family::Name(".SF NS")
    } else if cfg!(target_os = "windows") {
        Family::Name("Segoe UI")
    } else {
        Family::SansSerif
    },
    ..Font::DEFAULT
};

/// The dark colours of the front end's own window (`panel/panel.css`).
mod colors {
    use iced::Color;

    pub(super) const SHEET: Color = Color::from_rgb8(0x28, 0x2b, 0x30);
    pub(super) const FIELD: Color = Color::from_rgb8(0x1a, 0x1c, 0x1f);
    pub(super) const LINE: Color = Color::from_rgb8(0x3d, 0x41, 0x48);
    pub(super) const HOVER: Color = Color::from_rgb8(0x33, 0x37, 0x3e);
    pub(super) const INK: Color = Color::from_rgb8(0xe4, 0xe6, 0xea);
    pub(super) const SOFT: Color = Color::from_rgb8(0xa3, 0xa8, 0xb2);
    pub(super) const FILL: Color = Color::from_rgb8(0x22, 0x78, 0x9a);
    pub(super) const ON_FILL: Color = Color::WHITE;
    pub(super) const PROBLEM: Color = Color::from_rgb8(0xf5, 0x8a, 0x7b);
}

/// The settings as the front end sent them.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
pub(super) struct Menu {
    groups: Vec<Group>,
    /// Buttons below the settings.
    #[serde(default)]
    actions: Vec<Action>,
    /// Why the last change did not work.
    #[serde(default)]
    problem: Option<String>,
    /// Opens or closes it too: a window that replaces another one goes on where that was.
    #[serde(default)]
    open: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
struct Group {
    title: String,
    items: Vec<Item>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
struct Item {
    id: String,
    label: String,
    /// Fits beside another one.
    #[serde(default)]
    half: bool,
    #[serde(flatten)]
    kind: Kind,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
enum Kind {
    Choice { value: Value, options: Vec<Choice> },
    Switch { value: bool },
}

/// `[value, label]`
#[derive(Debug, Clone, Deserialize)]
struct Choice(Value, String);

/// The value makes the choice; its label may change, such as the name of a picture.
impl PartialEq for Choice {
    fn eq(&self, other: &Self) -> bool {
        self.0 == other.0
    }
}

impl std::fmt::Display for Choice {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(&self.1)
    }
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
struct Action {
    id: String,
    label: String,
    /// It is about something that went wrong.
    #[serde(default)]
    problem: bool,
}

impl Menu {
    fn item_mut(&mut self, id: &str) -> Option<&mut Item> {
        self.groups
            .iter_mut()
            .flat_map(|group| &mut group.items)
            .find(|item| item.id == id)
    }
}

/// The menu of the window. It cannot open before the front end has sent the settings.
#[derive(Debug, Default)]
pub(super) struct GameMenu {
    menu: Option<Menu>,
    open: bool,
}

impl GameMenu {
    pub(super) fn set(&mut self, menu: Value) -> Result<(), String> {
        let menu: Menu = serde_json::from_value(menu).map_err(|error| error.to_string())?;
        self.open = menu.open.unwrap_or(self.open);
        self.menu = Some(menu);
        Ok(())
    }

    pub(super) fn is_open(&self) -> bool {
        self.open
    }

    /// Opens or closes it; false when there is nothing to show.
    pub(super) fn toggle(&mut self) -> bool {
        if self.menu.is_none() {
            return false;
        }
        self.show(!self.open);
        true
    }

    /// Returns whether it was open.
    pub(super) fn close(&mut self) -> bool {
        let was_open = self.open;
        if was_open {
            self.show(false);
        }
        was_open
    }

    fn show(&mut self, open: bool) {
        self.open = open;
        tell_front_end(&event_line(&json!({ "t": "menu", "open": open })));
    }

    /// Shows the new value at once. The front end sends the settings again when the change is made,
    /// or with the old value when it did not work.
    pub(super) fn change(&mut self, id: &str, value: Value) {
        if let Some(item) = self.menu.as_mut().and_then(|menu| menu.item_mut(id)) {
            match &mut item.kind {
                Kind::Choice { value: shown, .. } => *shown = value.clone(),
                Kind::Switch { value: shown } => *shown = value.as_bool().unwrap_or(*shown),
            }
        }
        tell_front_end(&event_line(
            &json!({ "t": "menu", "id": id, "value": value }),
        ));
    }

    /// The layer over the game: empty while the menu is closed.
    pub(super) fn view(&self) -> Element<'_, Message> {
        match &self.menu {
            Some(menu) if self.open => container(opaque(sheet(menu)))
                .padding(Padding {
                    top: CORNER.y,
                    left: CORNER.x,
                    bottom: BELOW,
                    right: 0.0,
                })
                .into(),
            _ => space().into(),
        }
    }
}

fn event_line(event: &Value) -> String {
    format!("@@MECHA {event}")
}

/// One line on stdout, where the front end reads.
pub(super) fn tell_front_end(line: &str) {
    let mut out = std::io::stdout().lock();
    // A front end that has gone away must not end the session.
    let _ = writeln!(out, "{line}").and_then(|()| out.flush());
}

fn sheet(menu: &Menu) -> Element<'_, Message> {
    let settings = column(menu.groups.iter().map(group))
        .spacing(12)
        .padding(Padding::from([12.0, INNER]));
    let list = scrollable(settings)
        .direction(scrollable::Direction::Vertical(
            scrollable::Scrollbar::new()
                .width(6)
                .scroller_width(6)
                .margin(2),
        ))
        .style(scrollbar);
    let mut sheet = column![list];
    if let Some(problem) = &menu.problem {
        sheet = sheet.push(
            container(label(problem).color(colors::PROBLEM)).padding(Padding {
                top: 0.0,
                bottom: 10.0,
                left: INNER,
                right: INNER,
            }),
        );
    }
    if !menu.actions.is_empty() {
        let last = menu.actions.len() - 1;
        let actions = menu.actions.iter().enumerate().map(|(index, action)| {
            action_button(
                action,
                if index == last {
                    Length::Fill
                } else {
                    Length::Shrink
                },
            )
        });
        let actions = row(actions).spacing(8);
        sheet = sheet
            .push(rule::horizontal(1).style(|_| rule::Style {
                color: colors::LINE,
                radius: 0.0.into(),
                fill_mode: rule::FillMode::Full,
                snap: true,
            }))
            .push(container(actions).padding(Padding::from([10.0, INNER])));
    }
    container(sheet)
        .width(WIDTH)
        .style(|_| container::Style {
            text_color: Some(colors::INK),
            background: Some(colors::SHEET.into()),
            border: border(colors::LINE, 7.0),
            shadow: Shadow {
                color: Color::from_rgba(0.0, 0.0, 0.0, 0.45),
                offset: Vector::new(0.0, 6.0),
                blur_radius: 20.0,
            },
            ..container::Style::default()
        })
        .into()
}

fn label(content: &str) -> text::Text<'_, Theme> {
    text(content).size(TEXT).font(FONT)
}

fn group(group: &Group) -> Element<'_, Message> {
    let mut rows = column![].spacing(3);
    // A title that only repeats the label below it says nothing.
    if group
        .items
        .first()
        .is_none_or(|item| item.label != group.title)
    {
        rows = rows.push(
            container(label(&group.title).font(Font {
                weight: Weight::Semibold,
                ..FONT
            }))
            .padding(Padding::ZERO.bottom(3)),
        );
    }
    let (half, whole): (Vec<_>, Vec<_>) = group.items.iter().partition(|item| item.half);
    for item in whole {
        rows = rows.push(control(item));
    }
    for pair in half.chunks(2) {
        rows = rows.push(row(pair
            .iter()
            .map(|item| container(control(item)).width(Length::Fill).into())
            .chain((pair.len() == 1).then(|| space::horizontal().into()))));
    }
    rows.into()
}

fn control(item: &Item) -> Element<'_, Message> {
    let id = &item.id;
    match &item.kind {
        Kind::Switch { value } => container(
            checkbox(*value)
                .label(&item.label)
                .on_toggle(|on| Message::MenuChanged(id.clone(), Value::Bool(on)))
                .size(15)
                .spacing(8)
                .text_size(TEXT)
                .font(FONT)
                .style(switch),
        )
        .padding(Padding::from([4, 0]))
        .into(),
        Kind::Choice { value, options } => {
            let chosen = options.iter().find(|Choice(each, _)| each == value);
            let list = pick_list(options.as_slice(), chosen, |Choice(value, _)| {
                Message::MenuChanged(id.clone(), value)
            })
            .width(CONTROL_WIDTH)
            .menu_height((options.len() as f32 * OPTION_HEIGHT).min(LIST_HEIGHT))
            .padding(Padding::from([4, 8]))
            .text_size(TEXT)
            .font(FONT)
            .handle(pick_list::Handle::Arrow {
                size: Some(10.0.into()),
            })
            .style(field)
            .menu_style(options_list);
            row![label(&item.label).width(Length::Fill), list]
                .align_y(iced::Alignment::Center)
                .spacing(8)
                .into()
        }
    }
}

fn action_button(action: &Action, width: Length) -> Element<'_, Message> {
    let color = if action.problem {
        colors::PROBLEM
    } else {
        colors::INK
    };
    button(label(&action.label).center().width(width))
        .on_press_with(|| Message::MenuChanged(action.id.clone(), Value::Null))
        .width(width)
        .padding(Padding::from([5, 14]))
        .style(move |_, status| button::Style {
            background: Some(
                field_color(!matches!(
                    status,
                    button::Status::Hovered | button::Status::Pressed
                ))
                .into(),
            ),
            text_color: color,
            border: border(colors::LINE, 4.0),
            ..button::Style::default()
        })
        .into()
}

fn border(color: Color, radius: f32) -> Border {
    Border {
        color,
        width: 1.0,
        radius: radius.into(),
    }
}

fn field_color(at_rest: bool) -> Color {
    if at_rest {
        colors::FIELD
    } else {
        colors::HOVER
    }
}

fn field(_: &Theme, status: pick_list::Status) -> pick_list::Style {
    pick_list::Style {
        text_color: colors::INK,
        placeholder_color: colors::SOFT,
        handle_color: colors::SOFT,
        background: field_color(status == pick_list::Status::Active).into(),
        border: border(colors::LINE, 4.0),
    }
}

fn options_list(_: &Theme) -> iced::overlay::menu::Style {
    iced::overlay::menu::Style {
        background: colors::FIELD.into(),
        border: border(colors::LINE, 4.0),
        text_color: colors::INK,
        selected_text_color: colors::ON_FILL,
        selected_background: colors::FILL.into(),
        shadow: Shadow {
            color: Color::from_rgba(0.0, 0.0, 0.0, 0.4),
            offset: Vector::new(0.0, 3.0),
            blur_radius: 10.0,
        },
    }
}

fn switch(_: &Theme, status: checkbox::Status) -> checkbox::Style {
    let (is_checked, hovered) = match status {
        checkbox::Status::Active { is_checked } | checkbox::Status::Disabled { is_checked } => {
            (is_checked, false)
        }
        checkbox::Status::Hovered { is_checked } => (is_checked, true),
    };
    checkbox::Style {
        background: if is_checked {
            colors::FILL.into()
        } else {
            field_color(!hovered).into()
        },
        icon_color: colors::ON_FILL,
        border: border(
            if is_checked {
                colors::FILL
            } else {
                colors::SOFT
            },
            3.0,
        ),
        text_color: Some(colors::INK),
    }
}

fn scrollbar(theme: &Theme, status: scrollable::Status) -> scrollable::Style {
    let mut style = scrollable::default(theme, status);
    style.vertical_rail.background = None;
    style.vertical_rail.scroller.background = Background::Color(colors::LINE);
    style
}

#[cfg(test)]
#[path = "game_menu_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "game_menu_window_tests.rs"]
mod window_tests;
