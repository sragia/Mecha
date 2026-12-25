//! The mouse where no frame takes it: on the world behind the UI.

use iced::Point;
use rilua::Val;

use super::app::App;

/// The mouse buttons that went down on the world and are still down.
#[derive(Default)]
pub(crate) struct WorldPress {
    left: bool,
    right: bool,
}

impl WorldPress {
    pub(super) fn left(&self) -> bool {
        self.left
    }

    fn button(&mut self, name: &str) -> &mut bool {
        if name == "RightButton" {
            &mut self.right
        } else {
            &mut self.left
        }
    }
}

impl App {
    /// A button went down where no frame wants it.
    pub(super) fn press_world(&mut self, pos: Point, button: &str) {
        let on_world = self.world_at(pos);
        *self.world_press.button(button) = on_world;
        if on_world {
            self.fire_world_script("OnMouseDown", button, &[]);
            self.flush_post_script_updates();
        }
    }

    /// Whether the button had gone down on the world, which then hears of the release.
    pub(super) fn release_world(&mut self, pos: Option<Point>, button: &str) -> bool {
        let pressed = std::mem::take(self.world_press.button(button));
        if pressed {
            let inside = pos.is_some_and(|pos| self.world_at(pos));
            self.fire_world_script("OnMouseUp", button, &[Val::Bool(inside)]);
        }
        pressed
    }

    /// The left button let go over the world after a drag, or after it was pressed there.
    pub(super) fn drop_on_world(&self) {
        if let Err(error) = self.env.borrow().drop_cursor_on_world() {
            eprintln!("drop on the world failed: {error}");
        }
    }

    /// `GetMouseFoci` names the world where no frame is.
    pub(super) fn set_pointer_over_world(&self, over: bool) {
        let env = self.env.borrow();
        env.state().borrow_mut().cursor_storage.over_world = over;
    }

    fn fire_world_script(&self, script: &str, button: &str, more: &[Val]) {
        let env = self.env.borrow();
        let world = env.state().borrow().widgets.get_id_by_name("WorldFrame");
        let Some(world) = world else {
            return;
        };
        let args = std::iter::once(env.lua_string(button))
            .chain(more.iter().copied())
            .collect();
        let _ = env.fire_script_handler(world, script, args);
    }
}
