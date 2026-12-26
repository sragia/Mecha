//! A SimpleHTML frame has a Font for each kind of text, and the methods of a Font for them, with
//! the kind in front of the other arguments.

use crate::lua_api::frame::methods::core_state::identity::object_label;
use crate::lua_api::frame::methods::secret_origin::authenticate_retail_arguments;
use crate::lua_api::globals::font_strings_collection::fonts::{
    self, check_font, create_font_object,
};
use crate::lua_api::methods::{
    borrow_state, frame_id_from_stack, registry_table_or_create, table_get, table_get_static,
    table_set, val_to_string,
};
use crate::lua_api::simple_html::HtmlTextType;
use crate::lua_bridge::stack_val;
use rilua::vm::closure::RustFn;
use rilua::vm::state::LuaState;
use rilua::{LuaResult, Val};

pub(super) const METHODS: &[(&str, RustFn)] = &[
    ("SetFont", set_font),
    ("GetFont", |state| on_font(state, fonts::font_get_font)),
    ("SetFontObject", |state| {
        on_font(state, fonts::font_set_font_object)
    }),
    ("GetFontObject", |state| on_font(state, get_font_itself)),
    ("SetTextColor", |state| {
        on_font(state, fonts::font_set_text_color)
    }),
    ("GetTextColor", |state| {
        on_font(state, fonts::font_get_text_color)
    }),
    ("SetShadowColor", |state| {
        on_font(state, fonts::font_set_shadow_color)
    }),
    ("GetShadowColor", |state| {
        on_font(state, fonts::font_get_shadow_color)
    }),
    ("SetShadowOffset", |state| {
        on_font(state, fonts::font_set_shadow_offset)
    }),
    ("GetShadowOffset", |state| {
        on_font(state, fonts::font_get_shadow_offset)
    }),
    ("SetSpacing", |state| {
        on_font(state, fonts::font_set_spacing)
    }),
    ("GetSpacing", |state| {
        on_font(state, fonts::font_get_spacing)
    }),
    ("SetJustifyH", |state| {
        on_font(state, fonts::font_set_justify_h)
    }),
    ("GetJustifyH", |state| {
        on_font(state, fonts::font_get_justify_h)
    }),
    ("SetJustifyV", |state| {
        on_font(state, fonts::font_set_justify_v)
    }),
    ("GetJustifyV", |state| {
        on_font(state, fonts::font_get_justify_v)
    }),
    ("SetIndentedWordWrap", |state| {
        on_font(state, fonts::font_set_indented_word_wrap)
    }),
    ("GetIndentedWordWrap", |state| {
        on_font(state, fonts::font_get_indented_word_wrap)
    }),
];

/// The Font for a kind of text. It starts without a file, like the one of an edit box.
fn own_font(state: &mut LuaState, id: u64, text_type: HtmlTextType) -> Val {
    let store = registry_table_or_create(state, "__simple_html_fonts");
    let key = format!("{id}:{}", text_type.name());
    let font = table_get(state, store, &key);
    if font != Val::Nil {
        return font;
    }
    let font = create_font_object(state, None);
    table_set(state, store, &key, font);
    font
}

/// The Font for a new text: a heading without a file takes that of the paragraphs (3.3.5: whoa,
/// `CSimpleHTML::AddText`).
pub(super) fn font_of_new_text(state: &mut LuaState, id: u64, text_type: HtmlTextType) -> Val {
    let font = own_font(state, id, text_type);
    if table_get_static(state, font, "__fontPath") != Val::Nil {
        return font;
    }
    own_font(state, id, HtmlTextType::P)
}

/// Put the Font in the place of the frame and of the kind of text, so that the functions of Fonts
/// find their arguments. The 3.3.5 client takes the paragraphs if no kind is given; in 12.2 the
/// API boundary asks for it.
fn select_font(state: &mut LuaState) -> LuaResult<u64> {
    let id = frame_id_from_stack(state, 1)?;
    let name = val_to_string(state, stack_val(state, 2));
    let text_type = name.and_then(|name| HtmlTextType::from_name(&name));
    let font = own_font(state, id, text_type.unwrap_or(HtmlTextType::P));
    if text_type.is_some() {
        for slot in state.base + 1..state.top - 1 {
            let argument = state.stack_get(slot + 1);
            state.stack_set(slot, argument);
        }
        state.top -= 1;
    }
    state.stack_set(state.base, font);
    Ok(id)
}

fn on_font(state: &mut LuaState, function: RustFn) -> LuaResult<u32> {
    select_font(state)?;
    function(state)
}

/// SetFont(textType, fontFile, height, flags). Its errors name the frame.
fn set_font(state: &mut LuaState) -> LuaResult<u32> {
    authenticate_retail_arguments(state)?;
    let id = select_font(state)?;
    let path = val_to_string(state, stack_val(state, 2)).unwrap_or_default();
    let height = match stack_val(state, 3) {
        Val::Num(height) => Some(height),
        _ => None,
    };
    let label = object_label(&*borrow_state(state)?, id);
    check_font(state, &label, &path, height)?;
    fonts::font_set_font(state)
}

/// INFERRED from edit boxes: the frame gives its own Font, not the one that this follows.
fn get_font_itself(state: &mut LuaState) -> LuaResult<u32> {
    let font = stack_val(state, 1);
    state.push(font);
    Ok(1)
}
