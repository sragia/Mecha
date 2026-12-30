//! Dragging with a mouse button (`docs/specs/frame-dragging.md`): which frame hears of the drag,
//! and the frame that `StartMoving` or `StartSizing` made follow the pointer. They are often two,
//! such as the title bar of a window and the window.

use rilua::vm::state::LuaState;
use rilua::{LuaApiMut, LuaResult, Val, runtime_error};

use crate::lua_api::editbox_update::flush_at_host_boundary;
use crate::lua_api::env::WowLuaEnv;
use crate::lua_api::env_events::fire_script_handler_state;
use crate::lua_api::frame::methods::button_anchor_hierarchy::set_button_pushed;
use crate::lua_api::frame::methods::misc::drag_input::stop_following_pointer;
use crate::lua_api::methods::{borrow_state, borrow_state_mut, create_string};
use crate::lua_api::script_helpers::get_script;
use crate::lua_api::state::SimState;

mod movement;

impl WowLuaEnv {
    /// The pointer left the spot where a button went down on a frame, the first of `pressed`.
    /// The others are those that its clicks go on to. Returns whether a drag starts.
    pub fn start_drag(&self, pressed: &[u64], button: &str) -> crate::Result<bool> {
        let started = start(self.rilua_mut().state_mut(), pressed, button)?;
        flush_at_host_boundary(self)?;
        Ok(started)
    }

    /// The pressed frame that the drag started on, also when a script has ended the drag or
    /// handed it on.
    pub fn drag_source(&self) -> Option<u64> {
        self.state().borrow().drag_source
    }

    /// The button of a drag was let go over a frame, or over none. `target` is that frame and
    /// those that its clicks go on to.
    pub fn finish_drag(&self, target: &[u64]) -> crate::Result<()> {
        finish(self.rilua_mut().state_mut(), target)?;
        flush_at_host_boundary(self)
    }
}

/// The one of the pressed frames that a drag belongs to. A hidden one hears nothing.
fn source(state: &mut LuaState, pressed: &[u64], button: &str) -> LuaResult<Option<u64>> {
    listener(state, pressed, |state, frame| {
        let registered = {
            let sim = borrow_state(state)?;
            sim.widgets.is_ancestor_visible(frame)
                && (sim.widgets.get(frame))
                    .is_some_and(|frame| frame.registered_drag_buttons.contains(button))
        };
        Ok(registered && get_script(state, frame, "OnDragStart").is_some())
    })
}

/// MEASURED on 12.2.0.71601 (tests/conformance/client/12.2.0.71601-mousecard.txt): a button is no
/// longer pushed in when its drag starts, and a disabled one is dragged without `OnDragStart`.
fn start(state: &mut LuaState, pressed: &[u64], button: &str) -> LuaResult<bool> {
    let Some(source) = source(state, pressed, button)? else {
        return Ok(false);
    };
    set_button_pushed(state, source, false)?;
    let enabled = {
        let mut sim = borrow_state_mut(state)?;
        sim.set_active_drag_frame(Some(source));
        sim.drag_source = Some(source);
        sim.widgets
            .get(source)
            .is_some_and(|frame| frame.is_enabled())
    };
    if enabled {
        let button = create_string(state, button);
        run_script(state, source, "OnDragStart", vec![button])?;
    }
    Ok(true)
}

/// `InterceptStartDrag` may have handed the drag to another frame, and `AbortDrag` or hiding the
/// frame may have ended it.
fn finish(state: &mut LuaState, target: &[u64]) -> LuaResult<()> {
    let source = borrow_state_mut(state)?.active_drag_frame.take();
    if let Some(source) = source {
        run_script(state, source, "OnDragStop", Vec::new())?;
    }
    let receiver = listener(state, target, |state, frame| {
        Ok(get_script(state, frame, "OnReceiveDrag").is_some())
    })?;
    match receiver {
        Some(receiver) => run_script(state, receiver, "OnReceiveDrag", Vec::new()),
        None => Ok(()),
    }
}

/// Hiding a frame ends its drag without `OnDragStop`, and its movement.
pub(crate) fn release_hidden(sim: &mut SimState) {
    let hidden = |id: &u64| !sim.widgets.is_ancestor_visible(*id);
    let (dragged, moving) = (
        sim.active_drag_frame.filter(hidden),
        sim.moving_frame.filter(hidden),
    );
    if dragged.is_some() {
        sim.active_drag_frame = None;
    }
    if let Some(id) = moving {
        stop_following_pointer(sim, id);
    }
}

fn run_script(state: &mut LuaState, frame: u64, script: &str, args: Vec<Val>) -> LuaResult<()> {
    fire_script_handler_state(state, frame, script, args)
        .map_err(|error| runtime_error(error.to_string()))
}

/// The first of the frames that `hears`.
fn listener(
    state: &mut LuaState,
    frames: &[u64],
    hears: impl Fn(&mut LuaState, u64) -> LuaResult<bool>,
) -> LuaResult<Option<u64>> {
    for &frame in frames {
        if hears(state, frame)? {
            return Ok(Some(frame));
        }
    }
    Ok(None)
}

/// A frame and those that its clicks go on to. The client asks what lies below the pointer. A
/// test names a frame and no place, so here it is the parents.
#[cfg(feature = "retail-12-2-0")]
fn with_parents(state: &mut LuaState, frame: u64) -> LuaResult<Vec<u64>> {
    let mut frames = vec![frame];
    let mut frame = frame;
    loop {
        let forced = crate::lua_api::input_propagation_forced(state, frame)?;
        let next = borrow_state(state)?
            .widgets
            .get(frame)
            .filter(|frame| forced || frame.propagate_mouse_clicks)
            .and_then(|frame| frame.parent_id);
        let Some(next) = next else {
            return Ok(frames);
        };
        frames.push(next);
        frame = next;
    }
}

/// `A_Admin.StartDrag(frame, button)`: whether that starts a drag, and whether it is the frame
/// itself that is dragged.
#[cfg(feature = "retail-12-2-0")]
pub(crate) fn start_from_lua(state: &mut LuaState) -> LuaResult<u32> {
    use crate::lua_bridge::FromStack;
    let frame = super::methods::frame_id_from_stack(state, 1)?;
    let button = String::from_stack(state, 2)?;
    let pressed = with_parents(state, frame)?;
    let started = start(state, &pressed, &button)?;
    let is_source = started && borrow_state(state)?.drag_source == Some(frame);
    state.push(Val::Bool(started));
    state.push(Val::Bool(is_source));
    Ok(2)
}

/// `A_Admin.FinishDrag(frame)`: the button is let go over a frame, or over none for nil.
#[cfg(feature = "retail-12-2-0")]
pub(crate) fn finish_from_lua(state: &mut LuaState) -> LuaResult<u32> {
    let target = match crate::lua_bridge::stack_val(state, 1) {
        Val::Nil => Vec::new(),
        _ => {
            let frame = super::methods::frame_id_from_stack(state, 1)?;
            with_parents(state, frame)?
        }
    };
    finish(state, &target)?;
    Ok(0)
}

/// `A_Admin.MovePointer(x, y)`: by a distance in units of `UIParent`, to the right and up. Returns
/// whether a frame followed the pointer.
#[cfg(feature = "retail-12-2-0")]
pub(crate) fn move_pointer_from_lua(state: &mut LuaState) -> LuaResult<u32> {
    use crate::lua_bridge::FromStack;
    let x = f64::from_stack(state, 1)? as f32;
    let y = f64::from_stack(state, 2)? as f32;
    let followed = {
        let mut sim = borrow_state_mut(state)?;
        let scale = (sim.widgets.get_id_by_name("UIParent"))
            .and_then(|id| sim.widgets.get(id))
            .map_or(1.0, |parent| parent.effective_scale);
        let (right, down) = (x * scale, -y * scale);
        let (from_x, from_y) = sim.mouse_position.unwrap_or_default();
        sim.set_mouse_position(Some((from_x + right, from_y + down)));
        sim.move_with_pointer(right, down)
    };
    state.push(Val::Bool(followed));
    Ok(1)
}
