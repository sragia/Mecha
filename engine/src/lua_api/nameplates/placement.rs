//! Where the nameplates stand on the screen, how large they are and how opaque.
//!
//! There is no camera. The enemies stand in rows of five in the upper half of the screen, the
//! nearest in front, and the group stands in the lower half. While the player moves, all of them
//! move a little.
//!
//! What is inferred here stands in the list of the parent module.

use super::{Plate, PlateUnit, cvar_number, token_name};
use crate::lua_api::methods::{
    borrow_state, borrow_state_mut, call_function_state, create_string, frame_ref, native_method,
};
use crate::lua_api::state::SimState;
use crate::lua_api::taint::{clear_active_stack_taint, restore_active_stack_taint};
use rilua::vm::state::LuaState;
use rilua::{LuaResult, Val};

const MOST_COLUMNS: f64 = 5.0;
/// Shares of the screen: the width of a row, the heights of the first row of enemies, of the
/// highest one and of the group.
const ROW_WIDTH: f64 = 0.62;
const FIRST_ROW: f64 = 0.58;
const LAST_ROW: f64 = 0.93;
const GROUP_ROW: f64 = 0.3;
/// Free space beside a plate, and above it for its auras.
const GAP: (f64, f64) = (24.0, 40.0);
/// The most units for which there are places without overlap.
const PLACES: f64 = 20.0;
/// Yards to the units that move most when the player moves.
const NEAREST: f64 = 15.0;
/// Frame level of the lowest plate (MEASURED).
const LOWEST_LEVEL: i32 = 100;

/// The way that the player has moved, on the clock of `GetTime`.
#[derive(Default)]
pub(super) struct Drift {
    seconds: f64,
    seen: Option<f64>,
}

#[derive(Clone, Copy, PartialEq)]
pub(super) struct Geometry {
    size: [f64; 2],
    center: [f64; 2],
    scale: f64,
    alpha: f64,
    level: i32,
}

/// What is the same for all plates.
struct View {
    screen: [f64; 2],
    size: [f64; 2],
    /// Scale of `UIParent`.
    interface: f64,
    selected_scale: f64,
    drift: [f64; 2],
}

impl View {
    fn of(sim: &SimState) -> Self {
        let widget = |name| {
            sim.widgets
                .get_id_by_name(name)
                .and_then(|id| sim.widgets.get(id))
        };
        let screen = widget("WorldFrame").map(|world| [world.width, world.height]);
        let interface = widget("UIParent").map_or(1.0, |parent| parent.effective_scale);
        let moved = sim.nameplates.drift.seconds;
        Self {
            screen: screen.unwrap_or_default().map(f64::from),
            size: sim.nameplate_configuration.size,
            interface: f64::from(interface),
            selected_scale: cvar_number(sim, "nameplateSelectedScale"),
            drift: [30.0 * (moved * 0.6).sin(), 10.0 * (moved * 0.9).sin()],
        }
    }

    fn center(&self, unit: &PlateUnit) -> [f64; 2] {
        let largest = self.interface * self.selected_scale.max(1.0);
        let step = (
            self.size[0] * largest + GAP.0,
            self.size[1] * largest + GAP.1,
        );
        let columns = (self.screen[0] * ROW_WIDTH / step.0)
            .floor()
            .clamp(1.0, MOST_COLUMNS);
        let (row, column) = (unit.place / columns as usize, unit.place % columns as usize);
        // 0, -1, 1, -2, 2: the first one stands in the middle.
        let side = if column % 2 == 1 { -1.0 } else { 1.0 };
        let column = side * column.div_ceil(2) as f64;
        let height = self.screen[1];
        let (first, step_up) = if unit.friendly {
            (GROUP_ROW, -step.1)
        } else {
            let rows = (PLACES / columns).ceil();
            let room = height * (LAST_ROW - FIRST_ROW) / (rows - 1.0).max(1.0);
            (FIRST_ROW, step.1.min(room))
        };
        let nearness = (NEAREST / unit.distance.max(1.0)).min(1.0);
        [
            self.screen[0] / 2.0 + column * step.0 + self.drift[0] * nearness,
            height * first + row as f64 * step_up + self.drift[1] * nearness,
        ]
    }
}

/// `from` at `near` yards, `to` at `far` yards.
fn by_distance(distance: f64, (near, from): (f64, f64), (far, to): (f64, f64)) -> f64 {
    let share = ((distance - near) / (far - near).max(f64::EPSILON)).clamp(0.0, 1.0);
    from + (to - from) * share
}

fn geometry(sim: &SimState, view: &View, unit: &PlateUnit) -> Geometry {
    let cvar = |name| cvar_number(sim, name);
    let reach = cvar("nameplateMaxDistance");
    let target = sim.current_target.as_ref();
    let (mut scale, alpha) = if target.is_some_and(|target| target.guid == unit.guid) {
        (view.selected_scale, cvar("nameplateSelectedAlpha"))
    } else {
        let scale = by_distance(
            unit.distance,
            (cvar("nameplateMaxScaleDistance"), cvar("nameplateMaxScale")),
            (
                reach - cvar("nameplateMinScaleDistance"),
                cvar("nameplateMinScale"),
            ),
        );
        let alpha = by_distance(
            unit.distance,
            (cvar("nameplateMaxAlphaDistance"), cvar("nameplateMaxAlpha")),
            (
                reach - cvar("nameplateMinAlphaDistance"),
                cvar("nameplateMinAlpha"),
            ),
        );
        // A negative value turns the CVar off.
        let beside_target = cvar("nameplateNotSelectedAlpha");
        let dimmed = target.is_some() && beside_target >= 0.0;
        (scale, if dimmed { beside_target } else { alpha })
    };
    if (sim.nameplate_configuration.simplified).contains(&token_name(unit.token)) {
        scale *= cvar("nameplateSimplifiedScale");
    }
    Geometry {
        size: view.size,
        center: view.center(unit),
        scale: (view.interface * scale).max(0.01),
        alpha: alpha.clamp(0.0, 1.0),
        // Set by `levels`, which needs all plates.
        level: LOWEST_LEVEL,
    }
}

/// MEASURED: the shown plates have the levels 100, 101... without gaps, and the target had the
/// highest. INFERRED: of the others, the nearer one is higher.
fn levels<'a>(sim: &SimState, units: impl Iterator<Item = &'a PlateUnit>) -> Vec<(usize, i32)> {
    let target = sim.current_target.as_ref().map(|unit| &unit.guid);
    let mut units: Vec<_> = units.collect();
    units.sort_by(|a, b| {
        (target == Some(&a.guid))
            .cmp(&(target == Some(&b.guid)))
            .then(b.distance.total_cmp(&a.distance))
            .then(b.token.cmp(&a.token))
    });
    let tokens = units.iter().map(|unit| unit.token);
    tokens.zip(LOWEST_LEVEL..).collect()
}

/// Bring the frames up to date. Only what changed is written, so an addon that dims a plate is
/// not overruled in every frame.
pub(super) fn apply(state: &mut LuaState) -> LuaResult<()> {
    let changed: Vec<_> = {
        let mut sim = borrow_state_mut(state)?;
        advance_drift(&mut sim);
        let view = View::of(&sim);
        let levels = levels(&sim, sim.nameplates.in_use().map(|(_, unit)| unit));
        let level = |unit: &PlateUnit| {
            let found = levels.iter().find(|(token, _)| *token == unit.token);
            found.map_or(LOWEST_LEVEL, |(_, level)| *level)
        };
        let new: Vec<_> = (sim.nameplates.plates.iter())
            .map(|plate| {
                let unit = plate.unit.as_ref()?;
                Some(Geometry {
                    level: level(unit),
                    ..geometry(&sim, &view, unit)
                })
            })
            .collect();
        (sim.nameplates.plates.iter_mut().zip(new))
            .filter_map(|(plate, new)| note_change(plate, new?))
            .collect()
    };
    for (frame, old, new) in changed {
        write(state, frame, old, new)?;
    }
    Ok(())
}

fn note_change(plate: &mut Plate, new: Geometry) -> Option<(u64, Option<Geometry>, Geometry)> {
    let old = plate.geometry.replace(new);
    (old != Some(new)).then_some((plate.frame, old, new))
}

fn advance_drift(sim: &mut SimState) {
    let now = sim.clock_elapsed().as_secs_f64();
    let before = sim.nameplates.drift.seen.replace(now);
    if sim.player.movement.moving {
        sim.nameplates.drift.seconds += now - before.unwrap_or(now);
    }
}

fn write(state: &mut LuaState, frame: u64, old: Option<Geometry>, new: Geometry) -> LuaResult<()> {
    let differs = |part: fn(&Geometry) -> [f64; 2]| old.is_none_or(|old| part(&old) != part(&new));
    let numbers = |[x, y]: [f64; 2]| [Val::Num(x), Val::Num(y)];
    if differs(|geometry| geometry.size) {
        call(state, frame, "SetSize", &numbers(new.size))?;
    }
    if differs(|geometry| [geometry.scale, 0.0]) {
        call(state, frame, "SetScale", &[Val::Num(new.scale)])?;
    }
    if differs(|geometry| [f64::from(geometry.level), 0.0]) {
        let level = Val::Num(f64::from(new.level));
        call(state, frame, "SetFrameLevel", &[level])?;
    }
    if differs(|geometry| [geometry.alpha, 0.0]) {
        call(state, frame, "SetAlpha", &[Val::Num(new.alpha)])?;
    }
    // The offsets are in units of the plate, which its scale changes.
    if differs(|geometry| geometry.center.map(|along| along / geometry.scale)) {
        let world = borrow_state(state)?.widgets.get_id_by_name("WorldFrame");
        let world = world.map_or(Ok(Val::Nil), |world| frame_ref(state, world))?;
        let [x, y] = numbers(new.center.map(|along| along / new.scale));
        let point = create_string(state, "CENTER");
        let corner = create_string(state, "BOTTOMLEFT");
        call(state, frame, "SetPoint", &[point, world, corner, x, y])?;
    }
    Ok(())
}

/// Call the client's own method, not one that an addon put on the frame, and without taint.
fn call(state: &mut LuaState, frame: u64, method: &'static str, args: &[Val]) -> LuaResult<()> {
    let function = native_method(state, frame, method)?;
    let receiver = frame_ref(state, frame)?;
    let args: Vec<_> = std::iter::once(receiver)
        .chain(args.iter().copied())
        .collect();
    let taints = clear_active_stack_taint(state);
    let result = call_function_state(state, function, &args);
    restore_active_stack_taint(state, taints);
    result.map(drop)
}
