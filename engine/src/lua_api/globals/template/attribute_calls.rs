//! XML attributes that have the effect of one setter method, such as `movable`.

use super::input_switches::apply_input_switches;
use crate::lua_api::global_colors::{global_value, xml_color_rgba};
use crate::lua_api::methods::{
    borrow_state, borrow_state_mut, call_function_state, create_string, frame_ref, native_method,
};
use crate::lua_api::simple_html::HtmlTextType;
use crate::widget::WidgetType;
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
        AttributeArgs::Color(color) => args.extend(color_values(state, Some(&color))),
        AttributeArgs::Font(name) => {
            let font = global_value(state, &name);
            // The client only writes a warning into a log about a missing font.
            if !matches!(font, Val::Table(_)) {
                return Ok(());
            }
            if is_simple_html(state, frame_id)? {
                return set_fonts_of_page(state, method, args[0], font);
            }
            args.push(font);
        }
        AttributeArgs::None => {}
    }
    call_function_state(state, method, &args).map(|_| ())
}

/// The attribute sets the fonts of all kinds of text (3.3.5: whoa, `CSimpleHTML::LoadXML`).
fn set_fonts_of_page(state: &mut LuaState, method: Val, page: Val, font: Val) -> LuaResult<()> {
    for text_type in HtmlTextType::ALL {
        let text_type = create_string(state, text_type.name());
        call_function_state(state, method, &[page, text_type, font])?;
    }
    Ok(())
}

fn is_simple_html(state: &LuaState, frame_id: u64) -> LuaResult<bool> {
    let sim = borrow_state(state)?;
    let frame = sim.widgets.get(frame_id);
    Ok(frame.is_some_and(|frame| frame.widget_type == WidgetType::SimpleHTML))
}

/// A texture without a colour is white.
fn color_values(state: &mut LuaState, color: Option<&ColorXml>) -> [Val; 4] {
    let values = color.map_or([1.0; 4], |color| xml_color_rgba(state, color));
    values.map(Val::Num)
}
