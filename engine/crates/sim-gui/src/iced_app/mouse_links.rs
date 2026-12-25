//! The mouse on links in texts.

use iced::Point;
use wow_ui_sim::lua_api::WowLuaEnv;
use wow_ui_sim::lua_api::hyperlinks::{LinkArea, LinkScript};

use super::app::App;

/// A link on which a mouse button went down.
pub(crate) struct PressedLink {
    button: &'static str,
    link: LinkArea,
}

impl App {
    /// Whether a mouse button went down on a link. The frame below does not get that click.
    pub(super) fn press_link(
        &mut self,
        pos: Point,
        button: &'static str,
        mouse_frame: Option<u64>,
    ) -> bool {
        let link = self.link_at(pos, mouse_frame);
        self.pressed_link = link.map(|link| PressedLink { button, link });
        self.pressed_link.is_some()
    }

    /// Whether the mouse button had gone down on a link. If it goes up on the same link,
    /// that is a click.
    pub(super) fn release_link(&mut self, pos: Option<Point>, button: &'static str) -> bool {
        let Some(pressed) = self.pressed_link.take_if(|link| link.button == button) else {
            return false;
        };
        let released_on =
            pos.and_then(|pos| self.link_at(pos, self.hit_test_mouse_button(pos, button, true)));
        if let Some(link) = released_on.filter(|link| link.is_same_link(&pressed.link)) {
            run_link_script(&self.env.borrow(), &link, LinkScript::Click(button));
        }
        true
    }

    pub(super) fn is_on_same_link(&self, link: Option<&LinkArea>) -> bool {
        match (link, &self.hovered_link) {
            (Some(link), Some(hovered)) => link.is_same_link(hovered),
            (link, hovered) => link.is_none() && hovered.is_none(),
        }
    }
}

pub(super) fn run_link_script(env: &WowLuaEnv, link: &LinkArea, script: LinkScript<'_>) {
    if let Err(error) = env.run_link_script(link, script) {
        eprintln!("{script:?} of the link {} failed: {error}", link.data);
    }
}
