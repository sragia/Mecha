//! Named color constants for Rust producers.
//!
//! Text that native code makes, `|cnNAME:` markup included, uses
//! [`client_color_rgba`]: the GlobalColor row of the client, so a changed Lua
//! global has no effect. A name that the client does not define is nil.

use crate::client_profile::ACTIVE;
use crate::lua_api::methods::table_get;
use crate::lua_api::script_helpers::collect_lua_error;
use rilua::Val;
use rilua::vm::state::LuaState;

/// `_G[name]` with Lua `__index` semantics.
pub(crate) fn global_value(state: &mut LuaState, name: &str) -> Val {
    let key = Val::Str(state.gc.intern_string(name.as_bytes()));
    let globals = Val::Table(state.global);
    match state.gettable(globals, key) {
        Ok(value) => value,
        Err(error) => {
            collect_lua_error(state, &format!("global lookup of {name} failed: {error}"));
            Val::Nil
        }
    }
}

/// RGBA of a color constant for text that native code makes. Wrath has no
/// GlobalColor rows, so there the FrameXML constant is read from `_G`.
pub(crate) fn client_color_rgba(state: &mut LuaState, name: &str) -> Option<(f64, f64, f64, f64)> {
    if !ACTIVE.publishes_global_color_rows() {
        return global_color_rgba(state, name);
    }
    let [r, g, b, a] = crate::c_api::c_ui_color::client_row(state, name)?;
    Some((r, g, b, a))
}

/// [`client_color_rgba`] as one ARGB word.
pub(crate) fn client_color_argb(state: &mut LuaState, name: &str) -> Option<u32> {
    let (r, g, b, a) = client_color_rgba(state, name)?;
    Some(u32::from_be_bytes(
        [a, r, g, b].map(|channel| (channel * 255.0).round() as u8),
    ))
}

/// RGB channels of [`client_color_rgba`].
pub(crate) fn client_color_rgb(state: &mut LuaState, name: &str) -> Option<(f64, f64, f64)> {
    client_color_rgba(state, name).map(|(r, g, b, _)| (r, g, b))
}

/// RGBA channels of a named color constant; a missing alpha reads as 1.
pub(crate) fn global_color_rgba(state: &mut LuaState, name: &str) -> Option<(f64, f64, f64, f64)> {
    let color = global_value(state, name);
    let (r, g, b) = (
        color_component(state, color, "r")?,
        color_component(state, color, "g")?,
        color_component(state, color, "b")?,
    );
    Some((r, g, b, color_component(state, color, "a").unwrap_or(1.0)))
}

/// The values of a `<Color>`: its own ones, then those of the color that it names, then the defaults of the schema.
/// `ColorXml::lua_values` is the same rule for generated Lua.
pub(crate) fn xml_color_rgba(state: &mut LuaState, color: &crate::xml::ColorXml) -> [f64; 4] {
    let named = match color.color.as_deref() {
        Some(name) => global_value(state, name),
        None => Val::Nil,
    };
    let own = [color.r, color.g, color.b, color.a];
    let mut values = color.rgba().map(f64::from);
    for (index, field) in ["r", "g", "b", "a"].into_iter().enumerate() {
        if own[index].is_none()
            && let Some(value) = color_component(state, named, field)
        {
            values[index] = value;
        }
    }
    values
}

/// `text` with each `|cnNAME:` of a known color as `|cffRRGGBB`, when it has one.
pub(crate) fn write_out_named_colors(state: &mut LuaState, text: &str) -> Option<String> {
    let mut written = String::new();
    let mut rest = text;
    while let Some(start) = rest.find("|cn") {
        let name = &rest[start + 3..];
        let named = name
            .split_once(':')
            .and_then(|(name, after)| Some((global_color_rgb(state, name)?, after)));
        written.push_str(&rest[..start]);
        if let Some(((r, g, b), after)) = named {
            let [r, g, b] =
                [r, g, b].map(|channel| (channel.clamp(0.0, 1.0) * 255.0).round() as u8);
            written.push_str(&format!("|cff{r:02x}{g:02x}{b:02x}"));
            rest = after;
        } else {
            written.push_str("|cn");
            rest = name;
        }
    }
    (rest.len() != text.len()).then(|| written + rest)
}

fn color_component(state: &mut LuaState, color: Val, channel: &str) -> Option<f64> {
    match table_get(state, color, channel) {
        Val::Num(value) => Some(value),
        _ => None,
    }
}
