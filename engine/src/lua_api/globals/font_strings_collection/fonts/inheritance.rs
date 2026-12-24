//! Fonts that follow another Font.
//!
//! A Font takes every property that it does not set itself from its source, and later changes
//! of the source reach it too (measured, probe6: font and colour; INFERRED for the others).
//! The link and the set of own properties are fields of the font table, which has no widget ID.

use super::shared_font_metatable;
use crate::lua_api::frame::methods::button_anchor_hierarchy::update_font_dependents;
use crate::lua_api::methods::{
    create_table, table_get, table_get_static, table_set, table_set_static, val_to_string,
};
use crate::widget::FontProperties;
use rilua::vm::state::LuaState;
use rilua::{LuaResult, Val, runtime_error};

use std::collections::HashSet;

const SOURCE: &str = "__fontObject";
const FOLLOWERS: &str = "__fontFollowers";
const OWN_PROPERTIES: &str = "__ownFontProperties";

/// A setter changed `properties` of `font`: it now owns them.
pub(super) fn font_properties_set(
    state: &mut LuaState,
    font: Val,
    properties: FontProperties,
) -> LuaResult<()> {
    let mut own = own_properties(state, font);
    own.insert(properties);
    set_own_properties(state, font, own);
    pass_on(state, font, properties)
}

/// `SetToDefaults`: the font owns nothing and has no source.
#[cfg(feature = "forbidden-aspects")]
pub(super) fn font_was_reset(state: &mut LuaState, font: Val) -> LuaResult<()> {
    set_source(state, font, Val::Nil);
    set_own_properties(state, font, FontProperties::default());
    pass_on(state, font, FontProperties::ALL)
}

/// Let `font` follow `source`.
pub(crate) fn link_font_source(state: &mut LuaState, font: Val, source: Val) -> LuaResult<()> {
    if contains_cycle(state, font, source) {
        let name = table_get_static(state, font, "__name");
        let name = val_to_string(state, name).unwrap_or_default();
        return Err(runtime_error(format!(
            "{name}:SetFontObject(): Can't create a font object loop"
        )));
    }
    set_source(state, font, source);
    let inherited = own_properties(state, font).complement();
    copy_font_properties(state, font, source, inherited);
    pass_on(state, font, inherited)
}

/// Finish a Font from XML. Its fields already hold the values of `inherits` and its own
/// attributes; `own` names the latter.
pub(crate) fn set_xml_font_source(
    state: &mut LuaState,
    font: Val,
    source: Option<Val>,
    own: FontProperties,
) -> LuaResult<()> {
    let source = source.filter(|&source| !contains_cycle(state, font, source));
    set_source(state, font, source.unwrap_or(Val::Nil));
    set_own_properties(state, font, own);
    pass_on(state, font, FontProperties::ALL)
}

fn pass_on(state: &mut LuaState, font: Val, properties: FontProperties) -> LuaResult<()> {
    update_font_dependents(state, font, properties)?;
    let followers = table_get_static(state, font, FOLLOWERS);
    for follower in list_values(state, followers) {
        let inherited = properties.without(own_properties(state, follower));
        if !inherited.is_empty() {
            copy_font_properties(state, follower, font, inherited);
            pass_on(state, follower, inherited)?;
        }
    }
    Ok(())
}

fn own_properties(state: &mut LuaState, font: Val) -> FontProperties {
    match table_get_static(state, font, OWN_PROPERTIES) {
        Val::Num(bits) => FontProperties::from_bits(bits as u16),
        _ => FontProperties::default(),
    }
}

fn set_own_properties(state: &mut LuaState, font: Val, own: FontProperties) {
    table_set_static(state, font, OWN_PROPERTIES, Val::Num(f64::from(own.bits())));
}

fn set_source(state: &mut LuaState, font: Val, source: Val) {
    let previous = table_get_static(state, font, SOURCE);
    if previous == source {
        return;
    }
    if let Val::Table(_) = previous {
        let followers = table_get_static(state, previous, FOLLOWERS);
        let mut followers = list_values(state, followers);
        followers.retain(|&follower| follower != font);
        store_followers(state, previous, &followers);
    }
    if let Val::Table(_) = source {
        let followers = table_get_static(state, source, FOLLOWERS);
        let mut followers = list_values(state, followers);
        followers.push(font);
        store_followers(state, source, &followers);
    }
    table_set_static(state, font, SOURCE, source);
}

fn list_values(state: &LuaState, list: Val) -> Vec<Val> {
    let Val::Table(list) = list else {
        return Vec::new();
    };
    let Some(list) = state.gc.tables.get(list) else {
        return Vec::new();
    };
    (1..)
        .map(|index| list.get_int(index))
        .take_while(|value| matches!(value, Val::Table(_)))
        .collect()
}

fn store_followers(state: &mut LuaState, source: Val, followers: &[Val]) {
    let list = create_table(state);
    // Anchor the list first: filling it may collect garbage.
    table_set_static(state, source, FOLLOWERS, list);
    let Val::Table(list) = list else {
        return;
    };
    for (index, &follower) in followers.iter().enumerate() {
        crate::lua_api::methods::table_set_num(state, list, (index + 1) as f64, follower);
    }
}

fn contains_cycle(state: &mut LuaState, font: Val, mut source: Val) -> bool {
    let mut visited = HashSet::new();
    while let Val::Table(source_ref) = source {
        if source == font || !visited.insert(source_ref) {
            return true;
        }
        source = table_get_static(state, source, SOURCE);
    }
    false
}

/// Copy the groups in `properties`. A plain table may stand in for a Font; what it lacks
/// leaves `dest` unchanged. What a real Font lacks is that Font's default.
pub(super) fn copy_font_properties(
    state: &mut LuaState,
    dest: Val,
    src: Val,
    properties: FontProperties,
) {
    let font = is_font(state, src);
    if properties.contains(FontProperties::FONT_FILE) {
        copy_font_string_alias(state, dest, src, "__fontPath", "__font");
    }
    if properties.contains(FontProperties::FONT_HEIGHT) {
        copy_font_number_alias(state, dest, src, "__fontHeight", "__height");
    }
    if properties.contains(FontProperties::FONT_FLAGS) {
        copy_font_string_alias(state, dest, src, "__fontFlags", "__outline");
    }
    if properties.contains(FontProperties::TEXT_COLOR) {
        copy_color_components(state, dest, src, "__textColor");
        copy_xml_text_color_components(state, dest, src);
        copy_field(state, dest, src, "__wow_named_color");
    }
    if properties.contains(FontProperties::SHADOW) {
        copy_color_components(state, dest, src, "__shadowColor");
        copy_font_number(state, dest, src, "__shadowOffsetX");
        copy_font_number(state, dest, src, "__shadowOffsetY");
    }
    if properties.contains(FontProperties::JUSTIFY_H) {
        copy_font_string(state, dest, src, "__justifyH");
    }
    if properties.contains(FontProperties::JUSTIFY_V) {
        copy_font_string(state, dest, src, "__justifyV");
    }
    if properties.contains(FontProperties::SPACING) {
        copy_optional_field(state, dest, src, "__spacing", font);
    }
    if properties.contains(FontProperties::INDENTED_WORD_WRAP) {
        copy_optional_field(state, dest, src, "__indentedWordWrap", font);
    }
}

fn is_font(state: &mut LuaState, value: Val) -> bool {
    let Val::Table(table) = value else {
        return false;
    };
    let shared = shared_font_metatable(state);
    state
        .gc
        .tables
        .get(table)
        .and_then(|table| table.metatable())
        .is_some_and(|metatable| Val::Table(metatable) == shared)
}

fn copy_field(state: &mut LuaState, dest: Val, src: Val, key: &'static str) {
    let value = table_get_static(state, src, key);
    table_set_static(state, dest, key, value);
}

fn copy_optional_field(
    state: &mut LuaState,
    dest: Val,
    src: Val,
    key: &'static str,
    copy_nil: bool,
) {
    let value = table_get_static(state, src, key);
    if copy_nil || value != Val::Nil {
        table_set_static(state, dest, key, value);
    }
}

fn copy_font_string(state: &mut LuaState, dest: Val, src: Val, key: &'static str) {
    let value = table_get_static(state, src, key);
    if matches!(value, Val::Str(_)) {
        table_set_static(state, dest, key, value);
    }
}

fn copy_font_string_alias(
    state: &mut LuaState,
    dest: Val,
    src: Val,
    dest_key: &'static str,
    source_alias: &'static str,
) {
    let canonical_value = table_get_static(state, src, dest_key);
    let value = match canonical_value {
        Val::Str(_) => canonical_value,
        _ => table_get_static(state, src, source_alias),
    };
    if matches!(value, Val::Str(_)) {
        table_set_static(state, dest, dest_key, value);
    }
}

pub(super) fn copy_font_number(state: &mut LuaState, dest: Val, src: Val, key: &'static str) {
    let value = table_get_static(state, src, key);
    if matches!(value, Val::Num(_)) {
        table_set_static(state, dest, key, value);
    }
}

fn copy_font_number_alias(
    state: &mut LuaState,
    dest: Val,
    src: Val,
    dest_key: &'static str,
    source_alias: &'static str,
) {
    let canonical_value = table_get_static(state, src, dest_key);
    let value = match canonical_value {
        Val::Num(_) => canonical_value,
        _ => table_get_static(state, src, source_alias),
    };
    if matches!(value, Val::Num(_)) {
        table_set_static(state, dest, dest_key, value);
    }
}

fn copy_color_components(state: &mut LuaState, dest: Val, src: Val, prefix: &'static str) {
    for suffix in ["R", "G", "B", "A"] {
        let key = format!("{prefix}{suffix}");
        let value = table_get(state, src, &key);
        if matches!(value, Val::Num(_)) {
            table_set(state, dest, &key, value);
        }
    }
}

fn copy_xml_text_color_components(state: &mut LuaState, dest: Val, src: Val) {
    for (dest_key, source_key) in [
        ("__textColorR", "__r"),
        ("__textColorG", "__g"),
        ("__textColorB", "__b"),
    ] {
        let already_copied = table_get(state, dest, dest_key);
        if matches!(already_copied, Val::Num(_)) {
            continue;
        }
        let value = table_get(state, src, source_key);
        if matches!(value, Val::Num(_)) {
            table_set(state, dest, dest_key, value);
        }
    }
}
