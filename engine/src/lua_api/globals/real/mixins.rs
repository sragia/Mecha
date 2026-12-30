//! Retail native mixin globals.

use crate::client_profile::ACTIVE;
use crate::lua_api::globals::security::{named_view_target, register_native_function_with_flags};
use crate::lua_api::methods::create_table;
use crate::lua_api::taint::taint_from_slot;
use crate::lua_bridge::stack_val;
use rilua::stdlib::taint::record_slot_write;
use rilua::vm::state::LuaState;
use rilua::vm::table::Table;
use rilua::{LuaResult, Val};

mod secure_registry;
use secure_registry::resolve_mixin_methods;

/// Earlier Retail builds keep their existing flag route; R88y supplies the current flag. Evidence: pr46-49-decomp-answers.md, sections R88y.
const LEGACY_RETAIL_MIXIN_FLAGS: u8 = 7;

/// Register the verified Retail native entries. Bootstrap fallbacks stay ordinary-only. Evidence: pr46-49-decomp-answers.md, sections R88g.2.
pub(crate) fn register(lua: &mut rilua::Lua) -> LuaResult<()> {
    if !ACTIVE.uses_retail_model() {
        return Ok(());
    }
    if crate::client_profile::is_active_retail_12_1_5() {
        crate::c_api::register_global_function_from_r88y(lua, "Mixin", mixin)?;
        crate::c_api::register_global_function_from_r88y(
            lua,
            "CreateFromMixins",
            create_from_mixins,
        )?;
    } else {
        register_native_function_with_flags(lua, "Mixin", mixin, LEGACY_RETAIL_MIXIN_FLAGS)?;
        register_native_function_with_flags(
            lua,
            "CreateFromMixins",
            create_from_mixins,
            LEGACY_RETAIL_MIXIN_FLAGS,
        )?;
    }
    Ok(())
}

fn mixin(state: &mut LuaState) -> LuaResult<u32> {
    let argument_count = state.top.saturating_sub(state.base);
    let object = stack_val(state, 1);
    if !matches!(object, Val::Table(_) | Val::Userdata(_)) {
        // MEASURED on 12.2.0.71601 for nil.
        let taint = crate::lua_api::taint::taint_line(state);
        return Err(rilua::error_without_position(format!(
            "Usage: local outObject = Mixin(object, ...){taint}"
        )));
    }
    apply_mixins(state, object, 2, argument_count)?;
    state.push(object);
    Ok(1)
}

/// `Mixin` for a mixin that a template declares: the fields do not take the source of the
/// code that uses the template.
pub(crate) fn mixin_of_template(state: &mut LuaState) -> LuaResult<u32> {
    crate::loader::stack_taint::with_source(state, None, mixin)
}

fn create_from_mixins(state: &mut LuaState) -> LuaResult<u32> {
    let argument_count = state.top.saturating_sub(state.base);
    let object = create_table(state);
    state.push(object);
    apply_mixins(state, object, 1, argument_count)?;
    Ok(1)
}

fn apply_mixins(
    state: &mut LuaState,
    object: Val,
    first_mixin_index: usize,
    argument_count: usize,
) -> LuaResult<()> {
    for index in first_mixin_index..=argument_count {
        let mixin = stack_val(state, index as i32);
        apply_mixin(state, object, mixin)?;
    }
    Ok(())
}

/// The client's loop is `lua_next` plus `rawset` under the caller's source.
/// Reading a tagged field taints this call, so the tag spreads to later fields.
fn apply_mixin(state: &mut LuaState, object: Val, mixin: Val) -> LuaResult<()> {
    let object = mixin_target(state, object);
    let Val::Table(methods_ref) = resolve_mixin_methods(state, mixin) else {
        return Ok(());
    };
    let Some(methods) = state.gc.tables.get(methods_ref) else {
        return Ok(());
    };

    for (key, value) in collect_mixin_entries(methods) {
        taint_from_slot(state, methods_ref, key);
        rawset_for_caller(state, object, key, value)?;
    }
    Ok(())
}

/// `rawset` with its checks and the taint that the caller's own `rawset` would leave.
fn rawset_for_caller(state: &mut LuaState, object: Val, key: Val, value: Val) -> LuaResult<()> {
    let Val::Table(object_ref) = object else {
        return Err(rilua::stdlib::type_error(state, 0, "table"));
    };
    rilua::Table::from_gc_ref(object_ref).raw_set(state, key, value)?;
    record_slot_write(state, object_ref, key);
    Ok(())
}

fn mixin_target(state: &mut LuaState, object: Val) -> Val {
    match object {
        Val::Table(table_ref) => named_view_target(state, table_ref).map_or(object, Val::Table),
        _ => object,
    }
}

fn collect_mixin_entries(methods: &Table) -> Vec<(Val, Val)> {
    let array_entries = methods
        .array_slice()
        .iter()
        .copied()
        .enumerate()
        .filter_map(|(index, value)| {
            (!matches!(value, Val::Nil)).then_some((Val::Num((index + 1) as f64), value))
        });
    let hash_entries = methods
        .hash_entries()
        .into_iter()
        .filter(|(_, value)| !matches!(value, Val::Nil));
    array_entries.chain(hash_entries).collect()
}
