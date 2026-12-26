//! The mouse in an edit box: a press puts the cursor to a letter and gives the box the focus,
//! and while the button stays down, the pointer selects (3.3.5: whoa,
//! `CSimpleEditBox::OnLayerMouseDown`). See docs/specs/editbox-regions.md.

use rilua::vm::state::LuaState;
use rilua::{LuaApiMut, LuaResult};

use super::editbox_update::{flush_at_host_boundary, flush_edit_box};
use super::env::WowLuaEnv;
use super::frame::methods::widgets::{acquire_editbox_focus, release_focus};
use super::methods::{borrow_state, borrow_state_mut};
use super::rect_geometry::resolve_queryable_rect;
use crate::client_profile::{ACTIVE, ClientProfile};
use crate::widget::WidgetType;

/// The letters between which a mouse button selects in an edit box.
#[derive(Debug, Clone, Copy)]
pub struct TextDrag {
    edit_box: u64,
    pressed: usize,
    pointed: usize,
}

impl WowLuaEnv {
    /// The left button went down, on a frame or on none. Blizzard's Lua takes the focus away on
    /// Retail (`ClearCurrentKeyboardFocus` in Blizzard_Game), unless Shift or another such key
    /// is down. INFERRED: the older clients do it themselves, except for a press in the box.
    pub fn leave_edit_box(&self, pressed: Option<u64>) -> crate::Result<()> {
        if ACTIVE == ClientProfile::Retail {
            return Ok(());
        }
        let focus = self.state().borrow().focused_frame_id;
        if let Some(edit_box) = focus
            && !pressed.is_some_and(|frame| self.is_in_frame(frame, edit_box))
        {
            release_focus(self.rilua_mut().state_mut(), edit_box)?;
        }
        Ok(())
    }

    fn is_in_frame(&self, frame: u64, ancestor: u64) -> bool {
        let sim = self.state().borrow();
        let parent = |id: &u64| sim.widgets.get(*id).and_then(|frame| frame.parent_id);
        std::iter::successors(Some(frame), parent).any(|id| id == ancestor)
    }

    /// A mouse button went down on a frame, whose `OnMouseDown` script has run.
    pub fn press_edit_box(&self, frame: u64) -> crate::Result<()> {
        press(self.rilua_mut().state_mut(), frame)?;
        flush_at_host_boundary(self)
    }

    /// A mouse button went up.
    pub fn release_edit_box(&self) -> crate::Result<()> {
        Ok(release(self.rilua_mut().state_mut())?)
    }
}

/// Whether the frame is an edit box, which takes the press of any button.
fn press(state: &mut LuaState, id: u64) -> crate::Result<bool> {
    let is_edit_box = {
        let sim = borrow_state(state)?;
        (sim.widgets.get(id)).is_some_and(|frame| frame.widget_type == WidgetType::EditBox)
    };
    if !is_edit_box {
        return Ok(false);
    }
    flush_edit_box(state, id)?;
    if let Some(letter) = letter_under_pointer(state, id)? {
        let mut sim = borrow_state_mut(state)?;
        if let Some(frame) = sim.widgets.get_mut_visual(id) {
            frame.move_editbox_cursor(letter, false);
            frame.report_editbox_cursor();
        }
        sim.text_drag = Some(TextDrag {
            edit_box: id,
            pressed: letter,
            pointed: letter,
        });
    }
    acquire_editbox_focus(state, id)?;
    Ok(true)
}

/// Select up to the letter under the pointer. INFERRED: only another letter changes the
/// selection, so that what `OnEditFocusGained` selects stays when the mouse keeps still.
pub(crate) fn follow_pointer(state: &mut LuaState) -> LuaResult<()> {
    let Some(drag) = borrow_state(state)?.text_drag else {
        return Ok(());
    };
    let Some(letter) = letter_under_pointer(state, drag.edit_box)? else {
        return Ok(());
    };
    if letter == drag.pointed {
        return Ok(());
    }
    let mut sim = borrow_state_mut(state)?;
    if let Some(frame) = sim.widgets.get_mut_visual(drag.edit_box) {
        let letters = frame.editbox_text().chars().count();
        frame.move_editbox_cursor(drag.pressed.min(letters), false);
        frame.move_editbox_cursor(letter, true);
    }
    sim.text_drag = Some(TextDrag {
        pointed: letter,
        ..drag
    });
    Ok(())
}

fn release(state: &mut LuaState) -> LuaResult<()> {
    follow_pointer(state)?;
    borrow_state_mut(state)?.text_drag = None;
    Ok(())
}

fn letter_under_pointer(state: &mut LuaState, edit_box: u64) -> LuaResult<Option<usize>> {
    let text = {
        let sim = borrow_state(state)?;
        let frame = sim.widgets.get(edit_box);
        let frame = frame.filter(|_| sim.widgets.is_ancestor_visible(edit_box));
        frame.and_then(|frame| frame.editbox_regions)
    };
    let Some(text) = text.map(|regions| regions.text) else {
        return Ok(None);
    };
    resolve_queryable_rect(state, text)?;
    let sim = borrow_state(state)?;
    let (Some(frame), Some(region)) = (sim.widgets.get(edit_box), sim.widgets.get(text)) else {
        return Ok(None);
    };
    let (Some((x, y)), Some(rect)) = (sim.mouse_position, region.layout_rect) else {
        return Ok(None);
    };
    let rect = crate::layout::apply_scroll_offsets(&sim.widgets, text, rect);
    let scale = region.effective_scale;
    let place = ((x - rect.x) / scale, (y - rect.y) / scale);
    Ok(Some(frame.editbox_letter_under(place)))
}

/// `A_Admin.PressEditBox(frame)`: a mouse button goes down on a frame. Whether it is an edit box.
#[cfg(feature = "retail-12-2-0")]
pub(crate) fn press_from_lua(state: &mut LuaState) -> LuaResult<u32> {
    let id = super::methods::frame_id_from_stack(state, 1)?;
    let takes = press(state, id).map_err(|error| rilua::runtime_error(error.to_string()))?;
    state.push(rilua::Val::Bool(takes));
    Ok(1)
}

/// `A_Admin.ReleaseEditBox()`: the button goes up.
#[cfg(feature = "retail-12-2-0")]
pub(crate) fn release_from_lua(state: &mut LuaState) -> LuaResult<u32> {
    release(state)?;
    Ok(0)
}
