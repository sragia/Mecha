//! XML attributes that have the effect of one setter method, such as `movable`.

use super::input_switches::apply_input_switches;
use crate::lua_api::methods::{
    borrow_state_mut, call_function_state, create_string, frame_ref, native_method, table_get,
};
use crate::xml::{AttributeArgs, AttributeCall, ColorXml, FrameXml, get_template_chain};
use rilua::vm::state::LuaState;
use rilua::{LuaResult, Val};

/// Apply the attributes of a template chain, base first.
pub(crate) fn apply_template_attributes(
    state: &mut LuaState,
    frame_id: u64,
    inherits: &str,
) -> LuaResult<()> {
    for entry in &*get_template_chain(inherits) {
        apply_element_attributes(state, frame_id, &entry.frame)?;
    }
    Ok(())
}

/// Apply the attributes that the element itself declares.
pub(crate) fn apply_element_attributes(
    state: &mut LuaState,
    frame_id: u64,
    frame: &FrameXml,
) -> LuaResult<()> {
    apply_input_switches(&mut *borrow_state_mut(state)?, frame_id, frame);
    // The only one without a setter method.
    if let Some(prevent) = frame.prevent_secret_values
        && let Some(widget) = borrow_state_mut(state)?.widgets.get_mut(frame_id)
    {
        widget.prevent_secret_values = prevent;
    }
    let calls = frame.attribute_calls();
    if calls.is_empty() {
        return Ok(());
    }
    // The client sets attributes itself, whichever code creates the frame.
    crate::loader::stack_taint::with_secure_stack(state, |state| {
        for call in calls {
            apply_call(state, frame_id, call)?;
        }
        Ok(())
    })
}

/// Attributes that the type of the widget does not know have no effect.
fn apply_call(state: &mut LuaState, frame_id: u64, call: AttributeCall) -> LuaResult<()> {
    let method = native_method(state, frame_id, call.method)?;
    if !matches!(method, Val::Function(_)) {
        return Ok(());
    }
    let mut args = vec![frame_ref(state, frame_id)?];
    match call.args {
        AttributeArgs::Boolean(value) => args.push(Val::Bool(value)),
        AttributeArgs::Number(value) => args.push(Val::Num(value)),
        AttributeArgs::Text(text) => args.push(create_string(state, &text)),
        AttributeArgs::List(names) => {
            args.extend(names.iter().map(|name| create_string(state, name)));
        }
        AttributeArgs::Texture(file, color) => {
            args.push(create_string(state, &file));
            args.extend(color_values(state, color.as_ref()));
        }
        AttributeArgs::None => {}
    }
    call_function_state(state, method, &args).map(|_| ())
}

/// The values of a `<Color>`: its own ones, then those of the colour that it names. A texture
/// without a colour is white.
fn color_values(state: &mut LuaState, color: Option<&ColorXml>) -> [Val; 4] {
    let named = match color.and_then(|color| color.color.as_deref()) {
        Some(name) => table_get(state, Val::Table(state.global), name),
        None => Val::Nil,
    };
    let own = color.map_or([None; 4], |color| [color.r, color.g, color.b, color.a]);
    let mut values = ["r", "g", "b", "a"].map(|key| table_get(state, named, key));
    for (value, own) in values.iter_mut().zip(own) {
        if let Some(own) = own {
            *value = Val::Num(f64::from(own));
        } else if !matches!(value, Val::Num(_)) {
            *value = Val::Num(1.0);
        }
    }
    values
}
