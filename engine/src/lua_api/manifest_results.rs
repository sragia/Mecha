//! Results of native functions, completed after the documentation of 12.2.
//!
//! The documentation names the results and the fields of a structure that are never nil.
//! The data of the engine is partly older and has fewer fields, and an addon that relies on
//! the documentation would fail on a nil that the client does not return. Such a value gets
//! its documented default here, and the call counts as unmodelled. A file that the engine
//! knows by its path becomes the file ID that the documentation names. A color, a position or
//! an item location gets the methods of the mixin that the documentation names.

use crate::api_manifest::{ApiManifest, FunctionDoc, ValueDoc, active};
use crate::lua_api::manifest_api::{default_value, record_unmodelled};
use crate::lua_api::methods::{table_get, table_get_static, table_set, val_to_string};
use rilua::vm::closure::Closure;
use rilua::vm::gc::arena::GcRef;
use rilua::vm::state::LuaState;
use rilua::vm::table::Table;
use rilua::{LuaResult, Val};

/// Structures contain structures; the documentation has no deeper real nesting.
const MAX_DEPTH: u32 = 4;

/// Results that the client leaves nil although the documentation says never (measured):
/// only an alternate power has a color.
const NIL_IN_THE_CLIENT: [(&str, &[&str]); 4] = [
    ("UnitPowerType", &["rgbX", "rgbY", "rgbZ"]),
    ("UnitPosition", &["positionX", "positionY", "positionZ"]),
    ("GetTitleName", &["titleString"]),
    ("C_PvP.GetOutdoorPvPWaitTime", &["pvpWaitTime"]),
];

/// Functions whose model answers nil for "none", where the client returns the empty value of
/// the documented type. The default is the answer there, not a gap.
const NIL_MEANS_EMPTY: [&str; 2] = ["C_ActionBar.GetActionCharges", "C_Spell.GetTargetSpellID"];

/// Whether `complete` can find anything to do for these results.
pub(crate) fn needs_completion(returns: &[ValueDoc]) -> bool {
    returns.iter().any(|value| {
        value.stride_index.is_none()
            && (is_required(value) || is_nested(value) || is_file(value) || value.mixin.is_some())
    })
}

/// Whether nils stand for the results of a function that may return nothing: the
/// documentation has a value there that is never nil, so the client returned no values.
pub(crate) fn returned_nothing(state: &LuaState, doc: &FunctionDoc, count: usize) -> bool {
    let first = state.top - count;
    doc.may_return_nothing
        && (first..state.top).all(|slot| matches!(state.stack_get(slot), Val::Nil))
        && doc.returns.iter().take(count).any(is_never_nil)
}

/// Complete the `count` results on top of the stack, and return their new number.
pub(crate) fn complete(
    state: &mut LuaState,
    name: &str,
    returns: &'static [ValueDoc],
    count: usize,
) -> LuaResult<usize> {
    let Some(manifest) = active() else {
        return Ok(count);
    };
    let first = state.top - count;
    let mut missing = Vec::new();
    for (index, value) in returns.iter().take(count).enumerate() {
        if value.stride_index.is_some() {
            break;
        }
        match state.stack_get(first + index) {
            Val::Nil if is_never_nil(value) && !is_nil_in_the_client(name, value) => {
                let default = default_value(state, value, 0)?;
                if !matches!(default, Val::Nil) {
                    state.stack_set(first + index, default);
                    if !NIL_MEANS_EMPTY.contains(&name) {
                        missing.push(value.name.as_str());
                    }
                }
            }
            Val::Table(table) if value.mixin.is_some() || is_nested(value) => {
                complete_table(state, manifest, value, table, 0, &mut missing)?;
            }
            path @ Val::Str(_) if is_file(value) => {
                if let Some(id) = file_id(state, path) {
                    state.stack_set(first + index, id);
                }
            }
            _ => {}
        }
    }
    let count = count + push_rest(state, returns, count, &mut missing)?;
    if !missing.is_empty() {
        record_unmodelled(state, &format!("{name}: {}", missing.join(", ")))?;
    }
    Ok(count)
}

/// The client returns all documented results together. An older function of the engine
/// may give only the first ones.
fn push_rest(
    state: &mut LuaState,
    returns: &'static [ValueDoc],
    count: usize,
    missing: &mut Vec<&'static str>,
) -> LuaResult<usize> {
    let answered =
        (state.top - count..state.top).any(|slot| !matches!(state.stack_get(slot), Val::Nil));
    let Some(rest) = returns.get(count..) else {
        return Ok(0);
    };
    if !answered || returns.iter().any(|value| value.stride_index.is_some()) {
        return Ok(0);
    }
    let needed = rest
        .iter()
        .rposition(is_never_nil)
        .map_or(0, |last| last + 1);
    for value in &rest[..needed] {
        let default = if is_never_nil(value) {
            missing.push(value.name.as_str());
            default_value(state, value, 0)?
        } else {
            Val::Nil
        };
        state.push(default);
    }
    Ok(needed)
}

fn is_required(value: &ValueDoc) -> bool {
    !value.nilable
}

/// The client pushes nil for a C string that is a null pointer (`C_AddOns.IsAddOnLoadable`
/// and the reason why an addon does not load) and for a file that it does not know
/// (`GetFileIDFromPath`), whatever the documentation says.
fn is_never_nil(result: &ValueDoc) -> bool {
    is_required(result) && result.kind != "cstring" && !is_file(result)
}

fn is_nil_in_the_client(function: &str, result: &ValueDoc) -> bool {
    NIL_IN_THE_CLIENT
        .iter()
        .any(|(name, results)| *name == function && results.contains(&result.name.as_str()))
}

fn is_file(value: &ValueDoc) -> bool {
    value.kind == "fileID"
}

/// The number that the client returns for a file that the engine knows by its path.
fn file_id(state: &LuaState, path: Val) -> Option<Val> {
    let path = val_to_string(state, path)?;
    crate::limited_listfile::lookup_as_blp(&path).map(|id| Val::Num(f64::from(id)))
}

fn is_nested(value: &ValueDoc) -> bool {
    let kind = value.inner_type.as_deref().unwrap_or(&value.kind);
    active().is_some_and(|manifest| manifest.structures.contains_key(kind))
}

fn complete_table(
    state: &mut LuaState,
    manifest: &'static ApiManifest,
    value: &'static ValueDoc,
    table: GcRef<Table>,
    depth: u32,
    missing: &mut Vec<&'static str>,
) -> LuaResult<()> {
    if depth > MAX_DEPTH {
        return Ok(());
    }
    if let Some(mixin) = &value.mixin {
        add_mixin(state, table, mixin)?;
    }
    let Some(inner) = value.inner_type.as_deref() else {
        return match manifest.structures.get(&value.kind) {
            Some(fields) => complete_fields(state, manifest, fields, table, depth, missing),
            None => Ok(()),
        };
    };
    let Some(fields) = manifest.structures.get(inner) else {
        return Ok(());
    };
    for element in elements(state, table) {
        complete_fields(state, manifest, fields, element, depth, missing)?;
    }
    Ok(())
}

fn complete_fields(
    state: &mut LuaState,
    manifest: &'static ApiManifest,
    fields: &'static [ValueDoc],
    table: GcRef<Table>,
    depth: u32,
    missing: &mut Vec<&'static str>,
) -> LuaResult<()> {
    // An object of Lua code answers for itself.
    if state
        .gc
        .tables
        .get(table)
        .is_none_or(|table| table.metatable().is_some())
    {
        return Ok(());
    }
    for field in fields {
        match table_get_static(state, Val::Table(table), &field.name) {
            Val::Nil if is_required(field) => {
                let default = default_value(state, field, 0)?;
                if !matches!(default, Val::Nil) {
                    table_set(state, Val::Table(table), &field.name, default);
                    if !missing.contains(&field.name.as_str()) {
                        missing.push(&field.name);
                    }
                }
            }
            Val::Table(inner) if field.mixin.is_some() || is_nested(field) => {
                complete_table(state, manifest, field, inner, depth + 1, missing)?;
            }
            path @ Val::Str(_) if is_file(field) => {
                if let Some(id) = file_id(state, path) {
                    table_set(state, Val::Table(table), &field.name, id);
                }
            }
            _ => {}
        }
    }
    Ok(())
}

/// Give an object the methods of Blizzard's Lua mixin, as the client does. Otherwise
/// `C_ClassColor.GetClassColor(class):WrapTextInColorCode(name)` would not take the secret name
/// that the Lua method takes. Native stand-ins of the engine make way; methods in Lua stay.
fn add_mixin(state: &mut LuaState, object: GcRef<Table>, mixin: &str) -> LuaResult<()> {
    let Val::Table(mixin) = table_get(state, Val::Table(state.global), mixin) else {
        return Ok(());
    };
    let methods = state.gc.tables.get(mixin).map(Table::hash_entries);
    for (name, method) in methods.unwrap_or_default() {
        let own = (state.gc.tables.get(object))
            .map_or(Val::Nil, |object| object.get(name, &state.gc.string_arena));
        if own != method && (matches!(own, Val::Nil) || is_native(state, own)) {
            state.settable(Val::Table(object), name, method)?;
        }
    }
    Ok(())
}

fn is_native(state: &LuaState, function: Val) -> bool {
    matches!(function, Val::Function(function)
        if matches!(state.gc.closures.get(function), Some(Closure::Rust(_))))
}

fn elements(state: &LuaState, table: GcRef<Table>) -> Vec<GcRef<Table>> {
    let Some(table) = state.gc.tables.get(table) else {
        return Vec::new();
    };
    (1..)
        .map(|index| table.get_int(index))
        .map_while(|value| match value {
            Val::Table(element) => Some(element),
            _ => None,
        })
        .collect()
}
