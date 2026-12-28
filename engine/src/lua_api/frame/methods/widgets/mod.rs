//! rilua RustFn equivalents of widget-specific frame methods.
//!
//! Covers: Texture/DrawLayer, Cooldown, EditBox, Slider/CheckButton/StatusBar
//! shared value, StatusBar, ScrollFrame, Model/ModelScene, and GameTooltip
//! widget methods.
//!
//! Each method is a plain `fn(&mut LuaState) -> LuaResult<u32>` (i.e. a
//! `RustFn`) that uses the helpers in `methods` to extract the frame
//! ID from the first stack argument and borrow `SimState`.

mod browser;
mod checkout;
mod cooldown;
pub(crate) use cooldown::tick_cooldowns;
<<<<<<< ce63f9166c312ce47db5a1c9aeb37959fedffe5d
mod editbox;
pub(crate) use editbox::{
    acquire_editbox_focus, auto_focus_new_editboxes, auto_focus_shown_editbox, release_focus,
    release_invisible_focus,
=======
#[cfg(feature = "retail-12-0-5")]
pub(crate) use cooldown::tick_countdown_formatters;
mod editbox;
pub(crate) use editbox::{
    auto_focus_shown_editbox, ensure_lua_text_allowed, release_invisible_focus,
>>>>>>> 93e99daa8cfe8803d7dfdef9794b9b8b6307e151
};
pub mod message_frame;
mod model;
pub(crate) use model::{
    MAP_SCENE_METHODS, MODEL_FFX_METHODS, register_cinematic_methods,
    register_model_scene_actor_methods,
};
mod movie;
mod scroll_range;
pub(crate) mod simple_html;
pub(crate) use scroll_range::{tick_editor_scroll_range, tick_scroll_ranges};
pub(super) mod shared;
mod slider;
<<<<<<< ce63f9166c312ce47db5a1c9aeb37959fedffe5d
pub(crate) use slider::ensure_named_child_texture;
#[cfg(feature = "gui")]
=======
>>>>>>> 93e99daa8cfe8803d7dfdef9794b9b8b6307e151
pub use slider::set_slider_value_from_drag;
mod statusbar;
pub(crate) use statusbar::tick_moving_status_bars;
pub(super) mod texture;
<<<<<<< ce63f9166c312ce47db5a1c9aeb37959fedffe5d
pub(super) use texture::FILE_DIMENSION_METHODS;
pub(crate) use texture::resolve_texture_source_path;
=======
pub(crate) use texture::texture_file_size;
>>>>>>> 93e99daa8cfe8803d7dfdef9794b9b8b6307e151
pub(crate) mod tooltip;
pub(crate) use tooltip::{
    clear_tooltip_for_hide, release_tooltip_attachments, size_tooltip_on_native_trigger,
    size_wrath_tooltip_on_show,
};

use crate::lua_api::methods::{borrow_state, frame_id_from_stack};
use crate::lua_bridge::table_set_rust_fn_static;
use crate::widget::WidgetType;
use rilua::LuaResult;
use rilua::vm::gc::arena::GcRef;
use rilua::vm::state::LuaState;
use rilua::vm::table::Table;

/// The function behind a special-texture method of a StatusBar, Slider or ColorSelect.
pub(super) fn special_texture_methods()
-> impl Iterator<Item = &'static (&'static str, rilua::vm::closure::RustFn)> {
    statusbar::STATUSBAR_METHODS
        .iter()
        .chain(slider::THUMB_TEXTURE_METHODS)
        .chain(slider::COLORSELECT_TEXTURE_METHODS)
}

pub(crate) fn toggle_checkbutton_for_click(state: &mut LuaState, id: u64) -> LuaResult<()> {
    slider::toggle_checkbutton_for_click(state, id)
}

pub(crate) fn set_statusbar_rotation(sim: &mut crate::lua_api::SimState, id: u64, rotates: bool) {
    statusbar::set_statusbar_rotation(sim, id, rotates);
}

/// Dispatch the shared Clear name without overwriting either widget's handler.
fn clear(state: &mut LuaState) -> LuaResult<u32> {
    let id = frame_id_from_stack(state, 1)?;
    let widget_type = borrow_state(state)?
        .widgets
        .get(id)
        .map(|frame| frame.widget_type);
    match widget_type {
        Some(WidgetType::Cooldown) => cooldown::clear(state),
        Some(WidgetType::MessageFrame) => message_frame::clear(state),
        _ => Err(rilua::runtime_error(
            "Clear is unsupported for this widget type",
        )),
    }
}

/// Dispatch the shared SetUnit name: model widgets bind a unit, tooltips show one.
fn set_unit(state: &mut LuaState) -> LuaResult<u32> {
    let id = frame_id_from_stack(state, 1)?;
    let widget_type = borrow_state(state)?
        .widgets
        .get(id)
        .map(|frame| frame.widget_type);
    match widget_type {
        Some(WidgetType::Model | WidgetType::ModelScene | WidgetType::PlayerModel) => {
            model::set_model_unit(state)
        }
        _ => tooltip::set_tooltip_unit(state),
    }
}

/// Register all widget-specific methods on the frame metatable.
///
/// Call this after the standard frame metatable has been created,
/// passing its `GcRef<Table>` as `metatable`.
pub fn register_all(state: &mut LuaState, metatable: GcRef<Table>) -> LuaResult<()> {
    browser::register_browser(state, metatable)?;
    texture::register_texture(state, metatable)?;
    cooldown::register_cooldown(state, metatable)?;
    checkout::register_checkout(state, metatable)?;
    editbox::register_editbox(state, metatable)?;
    slider::register_slider(state, metatable)?;
    slider::register_shared_value(state, metatable)?;
    slider::register_checkbutton(state, metatable)?;
    slider::register_colorselect(state, metatable)?;
    slider::register_scrollframe(state, metatable)?;
    statusbar::register_statusbar(state, metatable)?;
    model::register_model(state, metatable)?;
    movie::register_movie(state, metatable)?;
    tooltip::register_tooltip(state, metatable)?;
    message_frame::register_message_frame(state, metatable)?;
    table_set_rust_fn_static(state, metatable, "SetUnit", set_unit)?;
    table_set_rust_fn_static(state, metatable, "Clear", clear)
}
