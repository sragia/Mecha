//! `GetUICameraInfo`: the cameras of the client's own table, `UiCamera`.
//!
//! MEASURED on 12.2.0.71601 (`default.GetUICameraInfo.*` in tests/conformance/client): cameras 82
//! and 238 are their rows, the last result is the first flag, and an unknown camera is all zeros.

use crate::lua_bridge::FromStack;
use rilua::vm::state::LuaState;
use rilua::{LuaApiMut, LuaResult, Val};
use std::collections::HashMap;
use std::sync::OnceLock;

#[cfg(feature = "client-wowforever")]
const TABLE: &str = include_str!("../../../../data/db2/wowforever-1.60.1.71139/UiCamera.csv");
#[cfg(not(feature = "client-wowforever"))]
const TABLE: &str = include_str!("../../../../data/db2/xptr-12.2.0.71601/UiCamera.csv");

/// Position, what it looks at, animation, its variation and its frame.
const NUMBERS: usize = 9;
const USES_MODEL_CENTER: u32 = 1;

type Camera = ([f64; NUMBERS], bool);

fn cameras() -> &'static HashMap<i64, Camera> {
    static CAMERAS: OnceLock<HashMap<i64, Camera>> = OnceLock::new();
    CAMERAS.get_or_init(|| TABLE.lines().skip(1).filter_map(read_row).collect())
}

fn read_row(line: &str) -> Option<(i64, Camera)> {
    let mut columns = line.split(',');
    let id = columns.next()?.parse().ok()?;
    let mut numbers = [0.0; NUMBERS];
    for number in &mut numbers {
        // The client keeps them in single precision.
        *number = f64::from(columns.next()?.parse::<f32>().ok()?);
    }
    let flags: u32 = columns.next()?.parse().ok()?;
    Some((id, (numbers, flags & USES_MODEL_CENTER != 0)))
}

pub(crate) fn register(lua: &mut rilua::Lua) -> LuaResult<()> {
    LuaApiMut::register_function(lua, "GetUICameraInfo", get_ui_camera_info)
}

fn get_ui_camera_info(state: &mut LuaState) -> LuaResult<u32> {
    let id = f64::from_stack(state, 1)? as i64;
    let (numbers, uses_model_center) = cameras().get(&id).copied().unwrap_or_default();
    for number in numbers {
        state.push(Val::Num(number));
    }
    state.push(Val::Bool(uses_model_center));
    Ok(NUMBERS as u32 + 1)
}

#[cfg(test)]
mod tests {
    use super::{TABLE, cameras};

    #[test]
    fn every_row_of_the_table_is_read() {
        assert_eq!(cameras().len(), TABLE.lines().count() - 1);
    }
}
