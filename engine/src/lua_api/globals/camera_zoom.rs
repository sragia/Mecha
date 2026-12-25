//! The distance of the camera from the player. The simulator shows no world, but an addon can
//! move the camera and ask where it is.

use super::group_queries::set_global;
use crate::lua_api::methods::{borrow_state, borrow_state_mut};
use crate::lua_api::state::SimState;
use crate::lua_bridge::FromStack;
use rilua::vm::state::LuaState;
use rilua::{LuaResult, Val};

/// Yards for a `cameraDistanceMaxZoomFactor` of 1. The default, 1.9, allows 28.5 yards.
const MAX_DISTANCE: f64 = 15.0;

/// The way of the camera from one distance to another, in yards. It started at a time of
/// `GetTime`.
#[derive(Clone, Copy)]
pub struct CameraZoom {
    from: f64,
    to: f64,
    started: f64,
}

impl CameraZoom {
    fn distance(&self, now: f64, yards_per_second: f64) -> f64 {
        let way = self.to - self.from;
        let travelled = (now - self.started).max(0.0) * yards_per_second;
        self.from + way.signum() * travelled.min(way.abs())
    }
}

/// The classic clients keep the functions that do nothing: their camera settings have other names.
pub(super) fn register(state: &mut LuaState) {
    if crate::client_profile::ACTIVE.shares_retail_12_api() {
        set_global(state, "CameraZoomIn", |state| move_camera(state, -1.0));
        set_global(state, "CameraZoomOut", |state| move_camera(state, 1.0));
        set_global(state, "GetCameraZoom", get_camera_zoom);
    }
}

fn setting(sim: &SimState, name: &str) -> f64 {
    (sim.cvars.get(name))
        .and_then(|value| value.parse().ok())
        .unwrap_or_default()
}

/// Where the camera is and where it goes. INFERRED: a new session starts where the last one ended.
fn position(sim: &SimState, now: f64) -> (f64, f64) {
    let Some(zoom) = sim.camera_zoom else {
        let distance = setting(sim, "cameraSavedDistance");
        return (distance, distance);
    };
    (zoom.distance(now, setting(sim, "cameraZoomSpeed")), zoom.to)
}

/// INFERRED: a further step adds to the way that is left.
fn move_camera(state: &mut LuaState, direction: f64) -> LuaResult<u32> {
    let step = f64::from_stack(state, 1)?;
    let mut sim = borrow_state_mut(state)?;
    let now = sim.clock_elapsed().as_secs_f64();
    let furthest = MAX_DISTANCE * setting(&sim, "cameraDistanceMaxZoomFactor");
    let (from, to) = position(&sim, now);
    sim.camera_zoom = Some(CameraZoom {
        from,
        to: (to + direction * step).clamp(0.0, furthest.max(0.0)),
        started: now,
    });
    Ok(0)
}

fn get_camera_zoom(state: &mut LuaState) -> LuaResult<u32> {
    let distance = {
        let sim = borrow_state(state)?;
        position(&sim, sim.clock_elapsed().as_secs_f64()).0
    };
    state.push(Val::Num(distance));
    Ok(1)
}
