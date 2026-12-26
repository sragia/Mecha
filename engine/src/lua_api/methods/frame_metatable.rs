use super::{
    FRAME_MT_CACHE_KEY, create_table, registry_get, registry_table_or_create, table_get_static,
    table_set_static,
};
use crate::api_manifest::{ClientWidget, widget};
use crate::widget::WidgetType;
use rilua::Val;
use rilua::vm::gc::arena::GcRef;
use rilua::vm::state::LuaState;
use rilua::vm::table::Table;

/// Object types that share a `WidgetType` with another type but have their own methods.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum MethodVariant {
    Standard,
    WrathMessageFrame,
    CinematicModel,
    ModelSceneActor,
    Browser,
    Checkout,
    #[cfg(feature = "retail-12-2-0")]
    NamePlate,
}

impl MethodVariant {
    fn of(frame: &crate::widget::Frame) -> Self {
        if crate::lua_api::message_frame::uses_wrath_row_lifecycle(frame) {
            return Self::WrathMessageFrame;
        }
        let Some(name) = frame.object_type_name.as_deref() else {
            return Self::Standard;
        };
        let is_wrath = crate::client_profile::ACTIVE == crate::client_profile::ClientProfile::Wrath;
        match frame.widget_type {
            WidgetType::PlayerModel if !is_wrath && name.eq_ignore_ascii_case("CinematicModel") => {
                Self::CinematicModel
            }
            WidgetType::Frame if !is_wrath && name == "ModelSceneActor" => Self::ModelSceneActor,
            WidgetType::Frame if name.eq_ignore_ascii_case("Browser") => Self::Browser,
            WidgetType::Frame if name.eq_ignore_ascii_case("Checkout") => Self::Checkout,
            #[cfg(feature = "retail-12-2-0")]
            WidgetType::Frame if name == crate::lua_api::nameplates::hit_test::OBJECT_TYPE => {
                Self::NamePlate
            }
            _ => Self::Standard,
        }
    }

    fn cache_key(self, widget_type: WidgetType) -> &'static str {
        match self {
            Self::Standard => widget_type.as_str(),
            Self::WrathMessageFrame => "WrathMessageFrame",
            Self::CinematicModel => "CinematicModel",
            Self::ModelSceneActor => "ModelSceneActor",
            Self::Browser => "Browser",
            Self::Checkout => "Checkout",
            #[cfg(feature = "retail-12-2-0")]
            Self::NamePlate => crate::lua_api::nameplates::hit_test::OBJECT_TYPE,
        }
    }
}

/// What decides the methods of a widget.
#[derive(Clone, Copy)]
pub(super) struct MethodSource {
    widget_type: WidgetType,
    variant: MethodVariant,
    /// Its method list replaces the rules of `hidden_method_for_widget`.
    client_type: Option<&'static ClientWidget>,
}

impl MethodSource {
    pub(super) fn of(frame: &crate::widget::Frame) -> Self {
        Self {
            widget_type: effective_frame_widget_type(frame.widget_type),
            variant: MethodVariant::of(frame),
            client_type: frame.client_type(),
        }
    }

    pub(super) fn standard(widget_type: WidgetType) -> Self {
        Self {
            widget_type: effective_frame_widget_type(widget_type),
            variant: MethodVariant::Standard,
            client_type: widget(widget_type.as_str()),
        }
    }

    fn cache_key(self) -> &'static str {
        match self.client_type {
            // `CreateFrame` does not know this type, so it is missing in the client's list.
            #[cfg(feature = "retail-12-2-0")]
            Some(_) if self.variant == MethodVariant::NamePlate => {
                self.variant.cache_key(self.widget_type)
            }
            Some(client_type) => client_type.name,
            None => self.variant.cache_key(self.widget_type),
        }
    }

    fn has_method(self, name: &str) -> bool {
        match self.client_type {
            Some(client_type) => client_type.methods.contains_key(name),
            None => !hidden_method_for_widget(self.widget_type, self.variant, name),
        }
    }
}

pub(super) fn frame_metatable_for(
    state: &mut LuaState,
    base_mt_ref: GcRef<Table>,
    source: MethodSource,
) -> Val {
    let key = source.cache_key();
    let cache = registry_table_or_create(state, FRAME_MT_CACHE_KEY);
    if let cached @ Val::Table(_) = table_get_static(state, cache, key) {
        return cached;
    }
    let Some(mt) = build_widget_metatable(state, base_mt_ref, source) else {
        return Val::Table(base_mt_ref);
    };
    table_set_static(state, cache, key, mt);
    mt
}

fn effective_frame_widget_type(widget_type: WidgetType) -> WidgetType {
    if widget_type == WidgetType::WorldFrame {
        WidgetType::Frame
    } else {
        widget_type
    }
}

pub(super) fn seed_world_frame_methods(state: &mut LuaState, table_ref: GcRef<Table>, id: u64) {
    let is_world = super::borrow_state(state).ok().is_some_and(|sim| {
        sim.widgets.get(id).is_some_and(|frame| {
            frame.widget_type == WidgetType::WorldFrame && frame.client_type().is_none()
        })
    });
    if !is_world {
        return;
    }
    let Val::Table(base_ref) = registry_get(state, "__rilua_frame_mt") else {
        return;
    };
    let Some(source_index) = metatable_index_table(state, base_ref) else {
        return;
    };
    copy_world_frame_methods(state, table_ref, source_index);
}

fn copy_world_frame_methods(
    state: &mut LuaState,
    table_ref: GcRef<Table>,
    source_index: GcRef<Table>,
) {
    for (key, value) in table_entries(state, source_index) {
        let Some(name) = string_key_name(state, key) else {
            continue;
        };
        if hidden_method_for_widget(WidgetType::Frame, MethodVariant::Standard, name)
            && !hidden_method_for_widget(WidgetType::WorldFrame, MethodVariant::Standard, name)
        {
            raw_set(state, table_ref, key, value);
        }
    }
    state.gc.barrier_back(table_ref);
}

fn build_widget_metatable(
    state: &mut LuaState,
    base_mt_ref: GcRef<Table>,
    source: MethodSource,
) -> Option<Val> {
    use crate::lua_api::frame::methods::widgets;

    let source_index = metatable_index_table(state, base_mt_ref)?;
    let index_clone = clone_index_for_widget(state, source_index, source)?;
    match source.variant {
        MethodVariant::WrathMessageFrame => {
            widgets::message_frame::retain_plain_message_frame_methods(state, index_clone);
        }
        MethodVariant::CinematicModel => widgets::register_cinematic_methods(state, index_clone)
            .expect("register CinematicModel methods"),
        MethodVariant::ModelSceneActor => {
            widgets::register_model_scene_actor_methods(state, index_clone)
                .expect("register ModelSceneActor methods");
        }
        _ => {}
    }
    if source.widget_type == WidgetType::SimpleHTML {
        widgets::simple_html::register(state, index_clone).expect("register SimpleHTML methods");
    }
    if let Some(client_type) = source.client_type {
        complete_client_methods(state, index_clone, client_type);
    }
    #[cfg(feature = "retail-12-2-0")]
    if source.variant == MethodVariant::NamePlate {
        crate::lua_api::nameplates::hit_test::register_methods(state, index_clone)
            .expect("register nameplate methods");
    }
    #[cfg(feature = "retail-12-2-0")]
    crate::lua_api::secret_boundary::guard_methods(state, Val::Table(index_clone), None);
    let mt_clone = clone_metatable_with_index(state, base_mt_ref, index_clone)?;
    Some(Val::Table(mt_clone))
}

/// Make the method table exactly that of the client: add the implementations that only
/// this type has, drop what the client lacks, and report calls of what is missing here.
fn complete_client_methods(
    state: &mut LuaState,
    index: GcRef<Table>,
    client_type: &'static ClientWidget,
) {
    crate::lua_api::frame::methods::button_anchor_hierarchy::register_animation_type_methods(
        state,
        Val::Table(index),
        client_type.name,
    )
    .expect("register animation methods");
    let mut present = std::collections::HashSet::new();
    for (key, _) in table_entries(state, index) {
        let Some(name) = string_key_name(state, key) else {
            continue;
        };
        match client_type.methods.get_key_value(name) {
            Some((name, _)) => _ = present.insert(*name),
            None => raw_set(state, index, key, Val::Nil),
        }
    }
    let missing = client_type
        .methods
        .iter()
        .filter(|(name, _)| !present.contains(*name));
    for (name, declared_by) in missing {
        let stub = crate::lua_api::manifest_api::method_stub(state, declared_by, name);
        table_set_static(state, Val::Table(index), name, stub);
    }
}

fn metatable_index_table(state: &mut LuaState, mt_ref: GcRef<Table>) -> Option<GcRef<Table>> {
    let index_key = state.gc.intern_string_static(b"__index");
    match table_str_value(state, mt_ref, index_key) {
        Val::Table(index_ref) => Some(index_ref),
        _ => None,
    }
}

fn hidden_scroll_frame_method(name: &str) -> bool {
    matches!(
        name,
        "GetVerticalScroll"
            | "SetVerticalScroll"
            | "GetVerticalScrollRange"
            | "GetScrollChild"
            | "SetScrollChild"
            | "UpdateScrollChildRect"
    )
}

fn hidden_message_frame_method(name: &str) -> bool {
    matches!(
        name,
        "RemoveMessagesByAccessID"
            | "ScrollUp"
            | "ScrollDown"
            | "PageUp"
            | "PageDown"
            | "ScrollToTop"
            | "ScrollToBottom"
            | "AtTop"
            | "AtBottom"
            | "GetMaxScrollRange"
            | "SetScrollOffset"
            | "GetScrollOffset"
            | "SetScrollAllowed"
            | "IsScrollAllowed"
    )
}

/// Regions have no frame-only methods.
fn is_region(widget_type: WidgetType) -> bool {
    matches!(
        widget_type,
        WidgetType::Texture | WidgetType::FontString | WidgetType::Line
    )
}

fn hidden_method_for_widget(widget_type: WidgetType, variant: MethodVariant, name: &str) -> bool {
    if matches!(name, "NavigateHome" | "NavigateTo") {
        return variant != MethodVariant::Browser;
    }
    if name == "SetFocus" {
        return widget_type != WidgetType::EditBox
            && !matches!(variant, MethodVariant::Browser | MethodVariant::Checkout);
    }
    if let Some(hidden) = hidden_type_specific_method(widget_type, name) {
        return hidden;
    }
    match widget_type {
        WidgetType::WorldFrame => false,
        WidgetType::MessageFrame => hidden_scroll_frame_method(name),
        WidgetType::ScrollFrame => name == "SetMaxLines" || hidden_message_frame_method(name),
        WidgetType::StatusBar => {
            hidden_scroll_frame_method(name)
                || matches!(name, "SetStatusBarAtlas" | "RemoveMessagesByAccessID")
        }
        _ => hidden_scroll_frame_method(name) || hidden_message_frame_method(name),
    }
}

/// Methods whose visibility depends only on the widget type.
fn hidden_type_specific_method(widget_type: WidgetType, name: &str) -> Option<bool> {
    match name {
        "GetFileWidth" | "GetFileHeight" => Some(widget_type != WidgetType::Texture),
        "AllowAttributeChanges" => Some(is_region(widget_type)),
        "GetHitRectThickness" | "SetHitRectThickness" => Some(widget_type != WidgetType::Line),
        "GetScaleAnimationMode" | "SetScaleAnimationMode" => {
            Some(widget_type != WidgetType::FontString)
        }
        _ => None,
    }
}

fn clone_index_for_widget(
    state: &mut LuaState,
    source_index: GcRef<Table>,
    source: MethodSource,
) -> Option<GcRef<Table>> {
    let Val::Table(index_clone) = create_table(state) else {
        return None;
    };

    for (entry_key, entry_value) in table_entries(state, source_index) {
        if string_key_name(state, entry_key).is_none_or(|name| source.has_method(name)) {
            raw_set(state, index_clone, entry_key, entry_value);
        }
    }
    state.gc.barrier_back(index_clone);
    Some(index_clone)
}

fn clone_metatable_with_index(
    state: &mut LuaState,
    base_mt_ref: GcRef<Table>,
    index_clone: GcRef<Table>,
) -> Option<GcRef<Table>> {
    let Val::Table(mt_clone) = create_table(state) else {
        return None;
    };

    for (entry_key, entry_value) in table_entries(state, base_mt_ref) {
        // The base table also registers the methods; the client has them in `__index` only.
        let value = match string_key_name(state, entry_key) {
            Some("__index") => Val::Table(index_clone),
            Some(name) if name.starts_with("__") => entry_value,
            _ => continue,
        };
        raw_set(state, mt_clone, entry_key, value);
    }
    state.gc.barrier_back(mt_clone);
    Some(mt_clone)
}

fn table_entries(state: &LuaState, table_ref: GcRef<Table>) -> Vec<(Val, Val)> {
    state
        .gc
        .tables
        .get(table_ref)
        .map(Table::hash_entries)
        .unwrap_or_default()
}

fn table_str_value(
    state: &LuaState,
    table_ref: GcRef<Table>,
    key_ref: GcRef<rilua::vm::string::LuaString>,
) -> Val {
    state
        .gc
        .tables
        .get(table_ref)
        .map(|table| table.get_str(key_ref, &state.gc.string_arena))
        .unwrap_or(Val::Nil)
}

fn string_key_name(state: &LuaState, key: Val) -> Option<&str> {
    let Val::Str(str_ref) = key else {
        return None;
    };

    state
        .gc
        .string_arena
        .get(str_ref)
        .and_then(|name| std::str::from_utf8(name.data()).ok())
}

fn raw_set(state: &mut LuaState, table_ref: GcRef<Table>, key: Val, value: Val) {
    if let Some(table) = state.gc.tables.get_mut(table_ref) {
        let _ = table.raw_set(key, value, &state.gc.string_arena);
    }
}
