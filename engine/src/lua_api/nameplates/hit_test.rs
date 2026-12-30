//! The mouse on nameplates, and the methods that only nameplates have (`FrameAPINamePlate`).
//!
//! What is inferred here stands in the list of the parent module.

use super::{Plate, PlateUnit};
use crate::LayoutRect;
use crate::lua_api::frame::methods::core_state::identity::object_label;
use crate::lua_api::layout::anchor_position;
use crate::lua_api::methods::{
    borrow_state, borrow_state_mut, create_string, create_table, extract_frame_id,
    frame_id_from_stack, frame_ref, table_get, table_set, table_set_num, val_to_string,
};
use crate::lua_api::state::SimState;
use crate::lua_bridge::{stack_val, table_set_rust_fn};
use crate::widget::AnchorPoint;
use rilua::table_security::unwrap_secret;
use rilua::vm::gc::arena::GcRef;
use rilua::vm::state::LuaState;
use rilua::vm::table::Table;
use rilua::{LuaResult, Val, runtime_error};

pub(crate) use crate::lua_api::nameplate_rules::OBJECT_TYPE;

#[derive(Default)]
pub(super) struct HitTest {
    points: Vec<Binding>,
    /// In this frame, on the clock of `GetTime`, addons may change the points also in combat.
    open_at: Option<f64>,
}

/// `AnchorBinding`
#[derive(Clone, Copy)]
struct Binding {
    point: AnchorPoint,
    relative_to: u64,
    relative_point: AnchorPoint,
    offset: [f32; 2],
}

impl HitTest {
    pub(super) fn open_for_addons(&mut self, now: f64) {
        self.open_at = Some(now);
    }
}

pub(crate) fn register_methods(state: &mut LuaState, index: GcRef<Table>) -> LuaResult<()> {
    for (name, method) in [
        ("CanChangeHitTestPoints", can_change as rilua::RustFn),
        ("ClearAllHitTestPoints", clear_all),
        ("GetHitTestPoints", get_points),
        ("SetAllHitTestPoints", set_all),
        ("SetHitTestPoints", set_points),
    ] {
        table_set_rust_fn(state, index, name, method)?;
    }
    // Plates never overlap here, so what an addon says about their stacking has no effect.
    let name = "SetStackingBoundsFrame";
    let stub = crate::lua_api::manifest_api::method_stub(state, OBJECT_TYPE, name);
    table_set(state, Val::Table(index), name, stub);
    Ok(())
}

fn plate(sim: &SimState, frame: u64) -> LuaResult<&Plate> {
    let plate = sim
        .nameplates
        .plates
        .iter()
        .find(|plate| plate.frame == frame);
    plate.ok_or_else(|| runtime_error("expected a nameplate"))
}

/// "Updates are normally blocked for tainted code during combat, except on the tick a unit is
/// first assigned or when untainted code updates hit-test points on the same tick."
fn is_open(state: &LuaState, frame: u64) -> LuaResult<bool> {
    let sim = borrow_state(state)?;
    let now = sim.clock_elapsed().as_secs_f64();
    let open = plate(&sim, frame)?.hit_test.open_at == Some(now);
    Ok(open || !sim.in_combat_lockdown() || rilua::api::state_is_secure(state))
}

fn can_change(state: &mut LuaState) -> LuaResult<u32> {
    let open = is_open(state, frame_id_from_stack(state, 1)?)?;
    state.push(Val::Bool(open));
    Ok(1)
}

fn store(state: &mut LuaState, frame: u64, points: Vec<Binding>) -> LuaResult<u32> {
    let secure = rilua::api::state_is_secure(state);
    let mut sim = borrow_state_mut(state)?;
    let now = sim.clock_elapsed().as_secs_f64();
    let plate = sim
        .nameplates
        .plates
        .iter_mut()
        .find(|plate| plate.frame == frame);
    if let Some(plate) = plate {
        plate.hit_test.points = points;
        if secure {
            plate.hit_test.open_for_addons(now);
        }
    }
    Ok(0)
}

fn changeable_plate(state: &LuaState, method: &str) -> LuaResult<u64> {
    let frame = frame_id_from_stack(state, 1)?;
    if is_open(state, frame)? {
        return Ok(frame);
    }
    Err(runtime_error(format!(
        "{method}(): Hit test points of a nameplate cannot be changed by tainted code in combat"
    )))
}

fn clear_all(state: &mut LuaState) -> LuaResult<u32> {
    let frame = changeable_plate(state, "ClearAllHitTestPoints")?;
    store(state, frame, Vec::new())
}

fn set_all(state: &mut LuaState) -> LuaResult<u32> {
    let frame = changeable_plate(state, "SetAllHitTestPoints")?;
    let region = unwrap_secret(state, stack_val(state, 2))?;
    let relative_to = extract_frame_id(state, region)
        .ok_or_else(|| runtime_error("Usage: self:SetAllHitTestPoints(relativeTo)"))?;
    let corner = |point| Binding {
        point,
        relative_to,
        relative_point: point,
        offset: [0.0; 2],
    };
    store(
        state,
        frame,
        [AnchorPoint::TopLeft, AnchorPoint::BottomRight]
            .map(corner)
            .into(),
    )
}

fn set_points(state: &mut LuaState) -> LuaResult<u32> {
    let frame = changeable_plate(state, "SetHitTestPoints")?;
    let usage = || runtime_error("Usage: self:SetHitTestPoints(anchors)");
    let Val::Table(list) = unwrap_secret(state, stack_val(state, 2))? else {
        return Err(usage());
    };
    let mut points = Vec::new();
    for index in 1.. {
        let entry = state
            .gc
            .tables
            .get(list)
            .map_or(Val::Nil, |list| list.get_int(index));
        let entry = unwrap_secret(state, entry)?;
        if entry == Val::Nil {
            break;
        }
        points.push(read_binding(state, entry)?.ok_or_else(usage)?);
    }
    store(state, frame, points)
}

fn read_binding(state: &mut LuaState, entry: Val) -> LuaResult<Option<Binding>> {
    if !matches!(entry, Val::Table(_)) {
        return Ok(None);
    }
    let mut field = |name| {
        let value = table_get(state, entry, name);
        unwrap_secret(state, value)
    };
    let point = [field("point")?, field("relativePoint")?];
    let relative_to = field("relativeTo")?;
    let offset = [field("offsetX")?, field("offsetY")?];
    let [Some(point), Some(relative_point)] =
        point.map(|name| val_to_string(state, name).and_then(|name| AnchorPoint::from_str(&name)))
    else {
        return Ok(None);
    };
    let [Val::Num(x), Val::Num(y)] = offset else {
        return Ok(None);
    };
    Ok(
        extract_frame_id(state, relative_to).map(|relative_to| Binding {
            point,
            relative_to,
            relative_point,
            offset: [x as f32, y as f32],
        }),
    )
}

/// MEASURED: tainted code may not read the points, in combat or not.
fn refuse_tainted(state: &LuaState, frame: u64) -> LuaResult<()> {
    if rilua::api::stack_taint_origin(state).is_none() {
        return Ok(());
    }
    let label = object_label(&*borrow_state(state)?, frame);
    let method = "GetHitTestPoints";
    let reason = format!(
        "Action[FrameMeasurement] failed because[Can't measure restricted regions]: attempted from: Frame:{method}()."
    );
    Err(crate::lua_api::taint::method_error(
        state, &label, method, &reason,
    ))
}

fn get_points(state: &mut LuaState) -> LuaResult<u32> {
    let frame = frame_id_from_stack(state, 1)?;
    let points = plate(&*borrow_state(state)?, frame)?
        .hit_test
        .points
        .clone();
    refuse_tainted(state, frame)?;
    let list = create_table(state);
    state.push(list);
    let Val::Table(list) = list else { return Ok(1) };
    for (index, binding) in points.into_iter().enumerate() {
        let entry = create_table(state);
        table_set_num(state, list, (index + 1) as f64, entry);
        for (name, point) in [
            ("point", binding.point),
            ("relativePoint", binding.relative_point),
        ] {
            let point = create_string(state, point.as_str());
            table_set(state, entry, name, point);
        }
        let relative_to = frame_ref(state, binding.relative_to)?;
        table_set(state, entry, "relativeTo", relative_to);
        for (name, offset) in ["offsetX", "offsetY"].into_iter().zip(binding.offset) {
            table_set(state, entry, name, Val::Num(f64::from(offset)));
        }
    }
    Ok(1)
}

// ── The mouse ────────────────────────────────────────────────────────────────

/// The plate at a point in the coordinates of `Frame::layout_rect`; the target's is on top.
pub(crate) fn plate_at(sim: &SimState, x: f32, y: f32) -> Option<u64> {
    let target = sim.current_target.as_ref().map(|unit| &unit.guid);
    (sim.nameplates.in_use())
        .filter(|(plate, unit)| {
            area(sim, plate, unit).is_some_and(|area| {
                (area.x..area.x + area.width).contains(&x)
                    && (area.y..area.y + area.height).contains(&y)
            })
        })
        .max_by_key(|(_, unit)| (target == Some(&unit.guid), std::cmp::Reverse(unit.place)))
        .map(|(plate, _)| plate.frame)
}

/// Whether a click can hit the plate.
pub(crate) fn takes_mouse(sim: &SimState, frame: u64) -> bool {
    (sim.nameplates.in_use())
        .any(|(plate, unit)| plate.frame == frame && area(sim, plate, unit).is_some())
}

fn area(sim: &SimState, plate: &Plate, unit: &PlateUnit) -> Option<LayoutRect> {
    let frame = sim.widgets.get(plate.frame)?;
    let bounds = frame.layout_rect?;
    let scale = frame.effective_scale;
    let [mut left, mut right, mut top, mut bottom] = [None; 4];
    for binding in &plate.hit_test.points {
        use AnchorPoint::{
            Bottom, BottomLeft, BottomRight, Center, Left, Right, Top, TopLeft, TopRight,
        };
        let rect = sim.widgets.get(binding.relative_to)?.layout_rect?;
        let (x, y) = anchor_position(
            binding.relative_point,
            rect.x,
            rect.y,
            rect.width,
            rect.height,
        );
        let (x, y) = (x + binding.offset[0] * scale, y - binding.offset[1] * scale);
        let (on_x, on_y) = match binding.point {
            TopLeft => (Some(&mut left), Some(&mut top)),
            TopRight => (Some(&mut right), Some(&mut top)),
            BottomLeft => (Some(&mut left), Some(&mut bottom)),
            BottomRight => (Some(&mut right), Some(&mut bottom)),
            Left => (Some(&mut left), None),
            Right => (Some(&mut right), None),
            Top => (None, Some(&mut top)),
            Bottom => (None, Some(&mut bottom)),
            Center => (None, None),
        };
        _ = on_x.map(|edge| edge.insert(x));
        _ = on_y.map(|edge| edge.insert(y));
    }
    let insets = (sim.nameplate_hit_test_insets.of(!unit.friendly)).map(|inset| inset * scale);
    let left = (left? + insets[0]).max(bounds.x);
    let right = (right? - insets[1]).min(bounds.x + bounds.width);
    let top = (top? + insets[2]).max(bounds.y);
    let bottom = (bottom? - insets[3]).min(bounds.y + bounds.height);
    (left < right && top < bottom).then(|| LayoutRect {
        x: left,
        y: top,
        width: right - left,
        height: bottom - top,
    })
}
