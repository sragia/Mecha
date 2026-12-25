//! Key binding globals, backed by `SimState.keybindings`.

mod actions;
mod default_keys;
#[path = "keybindings_c_api.rs"]
mod keybindings_c_api;
#[path = "keybindings_named_actions.rs"]
mod named_actions;
mod press;
mod text;

pub(crate) use default_keys::default_keys;
pub(crate) use press::{execute_binding_body, press_chord, press_simulator_key, release};
pub(crate) use text::publish_key_names;

use crate::logging::eprintln_elapsed;
use crate::lua_api::methods::{borrow_state, borrow_state_mut, create_string, extract_frame_id};
use crate::lua_api::script_helpers::fire_named_event_state;
use crate::lua_api::sim_substates::{Keybindings, NO_CONTEXT};
use crate::lua_bridge::{FromStack, IntoStack, stack_val};
use rilua::vm::state::LuaState;
use rilua::{LuaApiMut, LuaResult, Val};

/// Start with the keys that the session saved, or with the default keys.
pub fn init_keybindings(state: &mut crate::lua_api::SimState) {
    let bindings = &mut state.keybindings;
    bindings.replace_base(default_keys());
    bindings.save_account();
    bindings.clear_all_overrides();
    bindings.held_keys.clear();
    let loaded = crate::keybinding_cache::load_session(bindings, &state.session_wtf_path);
    if let Err(error) = loaded {
        eprintln_elapsed(&format!("The saved key bindings do not load: {error}"));
    }
}

/// The rows of `GetBinding`: a command or a header, and its category.
// INFERRED: use the category and order in the pinned Blizzard_FrameXML/Bindings_Standard.xml.
fn binding_rows(bindings: &Keybindings) -> Vec<(&str, Option<&str>)> {
    let declared: Vec<_> = if cfg!(feature = "retail-12-2-0") {
        let rows = bindings.declared_rows.iter();
        rows.map(|row| (row.name.as_str(), row.category.as_deref()))
            .collect()
    } else {
        Vec::new()
    };
    // Blizzard's file declares every row of the client.
    if declared.iter().any(|(action, _)| *action == "MOVEFORWARD") {
        return declared;
    }
    let mut rows: Vec<_> = actions::BINDING_ACTIONS
        .iter()
        .map(|binding| (binding.action, Some(binding.category)))
        .collect();
    for entry in bindings.base() {
        if !rows.iter().any(|(known, _)| *known == entry.action) {
            rows.push((&entry.action, Some("BINDING_HEADER_OTHER")));
        }
    }
    rows.extend(declared);
    rows
}

/// The keys of a command in the order of binding.
/// INFERRED: those of a gamepad count only on demand while no gamepad is in use.
fn keys_of<'a>(
    bindings: &'a Keybindings,
    action: &'a str,
    with_gamepad: bool,
) -> impl Iterator<Item = &'a str> {
    let keys = bindings.keys_for_action(action);
    keys.filter(move |key| with_gamepad || !is_gamepad_key(key))
}

fn is_gamepad_key(key: &str) -> bool {
    let key = crate::key_names::KeyChord::parse(key).key;
    key.starts_with("PAD")
}

fn push_keys(state: &mut LuaState, action: &str, with_gamepad: bool) -> LuaResult<u32> {
    let keys: Vec<_> = {
        let sim = borrow_state(state)?;
        let keys = keys_of(&sim.keybindings, action, with_gamepad);
        keys.map(str::to_string).collect()
    };
    for key in &keys {
        push_opt_string(state, Some(key));
    }
    Ok(keys.len() as u32)
}

fn push_opt_string(state: &mut LuaState, text: Option<&str>) {
    let value = text.map_or(Val::Nil, |text| create_string(state, text));
    state.push(value);
}

fn string_argument(state: &LuaState, index: i32) -> LuaResult<String> {
    Ok(Option::<String>::from_stack(state, index)?.unwrap_or_default())
}

/// `GetBindingKey(command [, alwaysIncludeGamepad, context])`: every key of the command, or
/// nothing.
pub fn get_binding_key(state: &mut LuaState) -> LuaResult<u32> {
    let action = string_argument(state, 1)?;
    let with_gamepad = bool::from_stack(state, 2)?;
    push_keys(state, &action, with_gamepad)
}

/// Blizzard_SharedXML replaces this one by its own.
fn get_binding_key_for_action(state: &mut LuaState) -> LuaResult<u32> {
    let action = string_argument(state, 1)?;
    let key = keys_of(&borrow_state(state)?.keybindings, &action, false)
        .next()
        .map(str::to_string);
    push_opt_string(state, key.as_deref());
    Ok(1)
}

/// `GetBindingAction(key [, checkOverride, context])`: an empty string for a key without a
/// command. Only the boolean `true` as `checkOverride` includes overrides (VERIFIED on Retail,
/// docs/specs/override-bindings.md). INFERRED: without a context, the bindings that work
/// everywhere.
pub fn get_binding_action(state: &mut LuaState) -> LuaResult<u32> {
    let key = string_argument(state, 1)?;
    let check_override = matches!(stack_val(state, 2), Val::Bool(true));
    let context = Option::<i32>::from_stack(state, 3)?.unwrap_or(NO_CONTEXT);
    let action = {
        let sim = borrow_state(state)?;
        let bindings = &sim.keybindings;
        let action = if check_override {
            bindings.effective_action(&key, Some(context))
        } else {
            bindings.base_action(&key, context)
        };
        action.unwrap_or_default().to_string()
    };
    create_string(state, &action).into_stack(state)
}

/// `GetBinding(index [, alwaysIncludeGamepad])`: command, category and every key.
pub fn get_binding(state: &mut LuaState) -> LuaResult<u32> {
    let index = i32::from_stack(state, 1).unwrap_or(0);
    let with_gamepad = bool::from_stack(state, 2)?;
    let row = {
        let sim = borrow_state(state)?;
        let row = binding_rows(&sim.keybindings)
            .get(index.wrapping_sub(1) as usize)
            .map(|(action, category)| (action.to_string(), category.map(str::to_owned)));
        row
    };
    let (action, category) =
        row.map_or((None, None), |(action, category)| (Some(action), category));
    push_opt_string(state, action.as_deref());
    push_opt_string(state, category.as_deref());
    let keys = push_keys(state, &action.unwrap_or_default(), with_gamepad)?;
    Ok(2 + keys)
}

pub fn get_num_bindings(state: &mut LuaState) -> LuaResult<u32> {
    let n = binding_rows(&borrow_state(state)?.keybindings).len() as i32;
    n.into_stack(state)
}

fn is_binding_for_game_pad(state: &mut LuaState) -> LuaResult<u32> {
    let key = string_argument(state, 1)?;
    is_gamepad_key(&key).into_stack(state)
}

/// After a change of the keys: the names in texts and the event.
pub(crate) fn bindings_changed(state: &mut LuaState) -> LuaResult<()> {
    publish_key_names(state)?;
    fire_named_event_state(state, "UPDATE_BINDINGS", &[]);
    Ok(())
}

/// `SetBinding(key [, command [, context]])`
pub fn set_binding(state: &mut LuaState) -> LuaResult<u32> {
    let action = string_argument(state, 2)?;
    let context = Option::<i32>::from_stack(state, 3)?;
    bind_key(state, &action, context)
}

/// Bind the key of the first argument.
fn bind_key(state: &mut LuaState, action: &str, context: Option<i32>) -> LuaResult<u32> {
    let key = string_argument(state, 1)?;
    if key.is_empty() {
        return false.into_stack(state);
    }
    (borrow_state_mut(state)?.keybindings).set(&key, action, context);
    bindings_changed(state)?;
    true.into_stack(state)
}

/// The target argument of the spell, item and macro setters: a number is stored as its
/// "%.14g" text.
fn binding_target(state: &LuaState, index: i32) -> LuaResult<String> {
    let value = stack_val(state, index);
    if matches!(value, Val::Num(_)) {
        // `Val`'s Display uses Lua's %.14g number formatting.
        return Ok(value.to_string());
    }
    string_argument(state, index)
}

/// The command of a binding that names its target, such as `SPELL Fireball`, from the
/// arguments at `index`.
fn target_command(state: &LuaState, kind: &str, index: i32) -> LuaResult<Option<String>> {
    let target = binding_target(state, index)?;
    if target.is_empty() {
        return Ok(None);
    }
    if kind != "CLICK" {
        return Ok(Some(format!("{kind} {target}")));
    }
    let button = string_argument(state, index + 1)?;
    let button = if button.is_empty() {
        "LeftButton"
    } else {
        &button
    };
    Ok(Some(format!("CLICK {target}:{button}")))
}

/// `SetBindingClick(key, buttonName [, mouseButton])` and `SetBinding<Kind>(key, name)`
fn bind_target(state: &mut LuaState, kind: &str) -> LuaResult<u32> {
    match target_command(state, kind, 2)? {
        Some(command) => bind_key(state, &command, None),
        None => false.into_stack(state),
    }
}

fn set_binding_click(state: &mut LuaState) -> LuaResult<u32> {
    bind_target(state, "CLICK")
}

fn set_binding_spell(state: &mut LuaState) -> LuaResult<u32> {
    bind_target(state, "SPELL")
}

fn set_binding_item(state: &mut LuaState) -> LuaResult<u32> {
    bind_target(state, "ITEM")
}

fn set_binding_macro(state: &mut LuaState) -> LuaResult<u32> {
    bind_target(state, "MACRO")
}

/// `SetOverrideBinding(owner, isPriority, key [, command])`. No event: action bar addons set
/// their overrides in a handler of `UPDATE_BINDINGS`.
pub fn set_override_binding(state: &mut LuaState) -> LuaResult<u32> {
    let action = Option::<String>::from_stack(state, 4)?;
    override_key(state, action)
}

fn override_key(state: &mut LuaState, action: Option<String>) -> LuaResult<u32> {
    let owner = extract_frame_id(state, stack_val(state, 1));
    let priority = bool::from_stack(state, 2)?;
    let key = string_argument(state, 3)?;
    if !key.is_empty() {
        let bindings = &mut borrow_state_mut(state)?.keybindings;
        bindings.set_override(owner, priority, &key, action);
    }
    Ok(0)
}

/// `SetOverrideBindingClick(owner, isPriority, key, buttonName [, mouseButton])` and
/// `SetOverrideBinding<Kind>(owner, isPriority, key, name)`
fn override_target(state: &mut LuaState, kind: &str) -> LuaResult<u32> {
    match target_command(state, kind, 4)? {
        Some(command) => override_key(state, Some(command)),
        None => Ok(0),
    }
}

fn set_override_binding_click(state: &mut LuaState) -> LuaResult<u32> {
    override_target(state, "CLICK")
}

fn set_override_binding_spell(state: &mut LuaState) -> LuaResult<u32> {
    override_target(state, "SPELL")
}

fn set_override_binding_item(state: &mut LuaState) -> LuaResult<u32> {
    override_target(state, "ITEM")
}

fn set_override_binding_macro(state: &mut LuaState) -> LuaResult<u32> {
    override_target(state, "MACRO")
}

fn clear_override_bindings(state: &mut LuaState) -> LuaResult<u32> {
    let owner = extract_frame_id(state, stack_val(state, 1));
    borrow_state_mut(state)?.keybindings.clear_overrides(owner);
    Ok(0)
}

/// `Enum.BindingSet` (KeyBindingsDocumentation.lua).
#[derive(Clone, Copy, PartialEq, Eq)]
enum BindingSet {
    Default = 0,
    Account = 1,
    Character = 2,
}

fn current_set(bindings: &Keybindings) -> BindingSet {
    if bindings.has_character_set() {
        BindingSet::Character
    } else {
        BindingSet::Account
    }
}

fn set_argument(state: &LuaState) -> LuaResult<Option<BindingSet>> {
    const CURRENT: i32 = 3;
    Ok(match Option::<i32>::from_stack(state, 1)? {
        Some(0) => Some(BindingSet::Default),
        Some(1) => Some(BindingSet::Account),
        Some(2) => Some(BindingSet::Character),
        Some(CURRENT) => Some(current_set(&borrow_state(state)?.keybindings)),
        _ => None,
    })
}

fn get_current_binding_set(state: &mut LuaState) -> LuaResult<u32> {
    let set = current_set(&borrow_state(state)?.keybindings);
    (set as i32).into_stack(state)
}

/// The saved set becomes the current one: Settings loads the other set, then saves it
/// (Blizzard_Settings.lua, `Settings.SafeLoadBindings` and the character specific setting).
fn save_bindings(state: &mut LuaState) -> LuaResult<u32> {
    let set = set_argument(state)?;
    {
        let sim = &mut *borrow_state_mut(state)?;
        match set {
            Some(BindingSet::Account) => sim.keybindings.save_account(),
            Some(BindingSet::Character) => sim.keybindings.save_character(),
            Some(BindingSet::Default) | None => return Ok(0),
        }
        let saved = crate::keybinding_cache::save_session(&sim.keybindings, &sim.session_wtf_path);
        if let Err(error) = saved {
            eprintln_elapsed(&format!("The key bindings are not saved: {error}"));
        }
    }
    bindings_changed(state)?;
    Ok(0)
}

fn load_bindings(state: &mut LuaState) -> LuaResult<u32> {
    let Some(set) = set_argument(state)? else {
        return Ok(0);
    };
    {
        let bindings = &mut borrow_state_mut(state)?.keybindings;
        match set {
            BindingSet::Default => bindings.replace_base(default_keys()),
            BindingSet::Account => bindings.load_account(),
            BindingSet::Character => bindings.load_character(),
        }
    }
    bindings_changed(state)?;
    Ok(0)
}

const FUNCTIONS: &[(&str, rilua::RustFn)] = &[
    ("GetBindingKey", get_binding_key),
    ("GetBindingKeyForAction", get_binding_key_for_action),
    ("GetBindingAction", get_binding_action),
    ("GetBinding", get_binding),
    ("GetNumBindings", get_num_bindings),
    ("GetBindingText", text::get_binding_text),
    ("IsBindingForGamePad", is_binding_for_game_pad),
    ("SetBinding", set_binding),
    ("SetBindingClick", set_binding_click),
    ("SetBindingSpell", set_binding_spell),
    ("SetBindingItem", set_binding_item),
    ("SetBindingMacro", set_binding_macro),
    ("SetOverrideBinding", set_override_binding),
    ("SetOverrideBindingClick", set_override_binding_click),
    ("SetOverrideBindingSpell", set_override_binding_spell),
    ("SetOverrideBindingItem", set_override_binding_item),
    ("SetOverrideBindingMacro", set_override_binding_macro),
    ("ClearOverrideBindings", clear_override_bindings),
    ("GetCurrentBindingSet", get_current_binding_set),
    ("SaveBindings", save_bindings),
    ("LoadBindings", load_bindings),
];

/// Register all binding-related global functions on the rilua VM.
pub fn register_all(lua: &mut rilua::Lua) -> LuaResult<()> {
    for (name, function) in FUNCTIONS {
        LuaApiMut::register_function(lua, name, *function)?;
    }
    keybindings_c_api::register_c_keybindings_namespace(lua)
}
