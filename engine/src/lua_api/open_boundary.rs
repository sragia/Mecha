//! Stands in for `secret_boundary` in clients before 12.2: they have no secret values, and
//! the usage texts of their functions are not known.

use crate::widget::Frame;
use rilua::LuaError;
#[cfg(feature = "retail-12-1-0")]
use rilua::LuaResult;
use rilua::stdlib::arg_error;
use rilua::vm::state::LuaState;

/// The client's error for a wrong argument of the running function, whose own code found it.
/// Arguments count from 1, with the object of a method.
pub(crate) fn usage_error(state: &LuaState, argument: usize) -> LuaError {
    arg_error(state, argument, "invalid value")
}

pub(crate) fn bar_value_is_secret(_bar: &Frame) -> bool {
    false
}

#[cfg(feature = "retail-12-1-0")]
pub(crate) fn has_secret_bar_value(_state: &LuaState, _id: u64) -> LuaResult<bool> {
    Ok(false)
}
