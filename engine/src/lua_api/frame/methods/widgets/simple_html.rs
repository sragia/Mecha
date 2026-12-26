//! The methods of SimpleHTML frames. See docs/specs/simple-html.md.

mod fonts;
mod page;

pub(crate) use page::{fit_contents, rewrap, show_waiting_text};

use super::super::secret_origin::{require_text_readable, unwrap_input};
use super::super::text_attribute_event::mark_secret_text;
use crate::lua_api::methods::{
    borrow_state, borrow_state_mut, create_string, create_table, frame_id_from_stack,
    table_set_num, table_set_static, val_to_string,
};
use crate::lua_api::simple_html::SimpleHtmlData;
use crate::lua_bridge::{stack_val, table_set_rust_fn_static};
use rilua::vm::closure::RustFn;
use rilua::vm::gc::arena::GcRef;
use rilua::vm::state::LuaState;
use rilua::vm::table::Table;
use rilua::{LuaResult, Val};

const METHODS: &[(&str, RustFn)] = &[
    ("SetText", set_text),
    ("GetTextData", get_text_data),
    ("GetContentHeight", get_content_height),
    ("SetHyperlinkFormat", set_hyperlink_format),
    ("GetHyperlinkFormat", get_hyperlink_format),
];

/// They take the place of the methods with the same names that other widgets have.
pub(crate) fn register(state: &mut LuaState, methods: GcRef<Table>) -> LuaResult<()> {
    for &(name, method) in METHODS.iter().chain(fonts::METHODS) {
        table_set_rust_fn_static(state, methods, name, method)?;
    }
    Ok(())
}

/// Run `change` on the page of a SimpleHTML frame.
fn with_page<R>(
    state: &LuaState,
    id: u64,
    change: impl FnOnce(&mut SimpleHtmlData) -> R,
) -> LuaResult<Option<R>> {
    let mut sim = borrow_state_mut(state)?;
    let frame = sim.widgets.get_mut(id);
    Ok(frame.map(|frame| change(frame.simple_html.get_or_insert_default())))
}

/// SetText(text [, ignoreMarkup])
fn set_text(state: &mut LuaState) -> LuaResult<u32> {
    let id = frame_id_from_stack(state, 1)?;
    let (text, secret) = unwrap_input(state, stack_val(state, 2))?;
    let ignore_markup = stack_val(state, 3) == Val::Bool(true);
    let source = match text {
        Val::Num(_) => format!("{text}"),
        text => val_to_string(state, text).unwrap_or_default(),
    };
    mark_secret_text(state, id, secret)?;
    page::show(state, id, &source, ignore_markup, secret)?;
    Ok(0)
}

/// The texts of the page. INFERRED from `CreditsFrame` and `NarrationHTMLMixin`, which go through
/// all of them: pictures are not in the list, and the texts are those of the FontStrings.
fn get_text_data(state: &mut LuaState) -> LuaResult<u32> {
    let id = frame_id_from_stack(state, 1)?;
    require_text_readable(state, id)?;
    let nodes = page::text_nodes(&*borrow_state(state)?, id);
    let list = create_table(state);
    state.push(list);
    let Val::Table(list) = list else {
        return Ok(1);
    };
    for (index, node) in nodes.into_iter().enumerate() {
        let entry = create_table(state);
        table_set_num(state, list, (index + 1) as f64, entry);
        let fields = [
            ("text", node.text.as_str()),
            ("type", node.text_type.name()),
            ("align", node.align.as_h_str()),
        ];
        for (name, value) in fields {
            let value = create_string(state, value);
            table_set_static(state, entry, name, value);
        }
    }
    Ok(1)
}

fn get_content_height(state: &mut LuaState) -> LuaResult<u32> {
    let id = frame_id_from_stack(state, 1)?;
    let height = page::content_height(&*borrow_state(state)?, id);
    state.push(Val::Num(f64::from(height)));
    Ok(1)
}

/// It is for the texts that come after it.
fn set_hyperlink_format(state: &mut LuaState) -> LuaResult<u32> {
    let id = frame_id_from_stack(state, 1)?;
    let format = val_to_string(state, stack_val(state, 2)).unwrap_or_default();
    with_page(state, id, |page| page.hyperlink_format = format)?;
    Ok(0)
}

fn get_hyperlink_format(state: &mut LuaState) -> LuaResult<u32> {
    let id = frame_id_from_stack(state, 1)?;
    let format = with_page(state, id, |page| page.hyperlink_format.clone())?;
    let format = create_string(state, &format.unwrap_or_default());
    state.push(format);
    Ok(1)
}
