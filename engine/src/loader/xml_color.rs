//! The one resolver of XML `<Color>` elements.
//!
//! The native XML parser looks `color="NAME"` up in the GlobalColor table of the
//! client and copies the channels. It never reads the Lua environment. Wrath has
//! no such table in our data, so its names stay Lua globals.

use crate::client_profile::ACTIVE;
use crate::xml::ColorXml;
use rilua::vm::state::LuaState;

/// The Lua global that a colour name reads on Wrath.
pub(crate) fn lua_color_name(color: &ColorXml) -> Option<&str> {
    color
        .color
        .as_deref()
        .filter(|_| !ACTIVE.publishes_global_color_rows())
}

/// RGBA of a named colour from the client's rows. An unknown name is opaque
/// black, and `a` replaces the alpha. The numeric `r`, `g`, `b` do not count.
/// `None` for a numeric element, and on Wrath.
fn native_channels(color: &ColorXml) -> Option<[f64; 4]> {
    if !ACTIVE.publishes_global_color_rows() {
        return None;
    }
    let name = color.color.as_deref()?;
    let [r, g, b, a] = crate::c_api::c_ui_color::native_color(name).unwrap_or([0.0, 0.0, 0.0, 1.0]);
    Some([r, g, b, color.a.map_or(a, f64::from)])
}

/// `r`, `g`, `b`, `a` as Lua arguments, to hand to a method such as `SetTextColor`.
pub(crate) fn lua_values(color: &ColorXml) -> String {
    if let Some(name) = lua_color_name(color) {
        let [r, g, b, a] = numeric_channels(color);
        return format!(
            "(function(c) if type(c) ~= 'table' then c = {{}} end return c.r or {r}, c.g or {g}, c.b or {b}, c.a or {a} end)(_G[{name:?}])"
        );
    }
    match native_channels(color) {
        Some(channels) => channels.map(|channel| channel.to_string()).join(", "),
        None => numeric_channels(color)
            .map(|channel| channel.to_string())
            .join(", "),
    }
}

/// The colour for Rust widget state.
pub(crate) fn widget_color(color: &ColorXml) -> crate::widget::Color {
    let [r, g, b, a] = match native_channels(color) {
        Some(channels) => channels.map(|channel| channel as f32),
        None => numeric_channels(color),
    };
    crate::widget::Color::new(r, g, b, a)
}

/// The channels for a caller with a Lua state: on Wrath a name reads its Lua global.
pub(crate) fn channels(state: &mut LuaState, color: &ColorXml) -> [f64; 4] {
    if let Some((r, g, b, a)) = lua_color_name(color)
        .and_then(|name| crate::lua_api::global_colors::global_color_rgba(state, name))
    {
        return [r, g, b, a];
    }
    let color = widget_color(color);
    [color.r, color.g, color.b, color.a].map(f64::from)
}

/// The defaults of `ColorType` in Blizzard's UI.xsd: black and opaque.
fn numeric_channels(color: &ColorXml) -> [f32; 4] {
    [
        color.r.unwrap_or(0.0),
        color.g.unwrap_or(0.0),
        color.b.unwrap_or(0.0),
        color.a.unwrap_or(1.0),
    ]
}
