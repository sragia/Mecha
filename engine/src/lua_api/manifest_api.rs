//! The API manifest of the emulated build in the Lua environment.
//!
//! The manifest decides which enums, constants and functions exist. A documented
//! function without an implementation gets a stub: it returns values of the
//! documented types and records the call. A function with a fixed answer of the
//! simulator records its calls too. `A_Admin.GetUnmodelledCalls()` and the command
//! summaries list the recorded calls, and `[unmodelled]` lines on stderr name each
//! place in an addon that made one, so a stub never passes for behavior.

use crate::api_manifest::{ApiManifest, FunctionDoc, Members, ValueDoc, active};
use crate::lua_api::callstack::is_host_chunk;
use crate::lua_api::globals::real::protected_globals::protected_original;
use crate::lua_api::globals::security::secure_env_table;
use crate::lua_api::methods::{
    borrow_state_mut, call_function_state, continue_as, create_string, create_table,
    frame_id_from_stack, registry_get, registry_set, registry_table_or_create, running_native_name,
    table_get, table_set, val_to_string,
};
use crate::lua_api::state::SimState;
use rilua::vm::closure::{Closure, RustClosure, RustFn};
use rilua::vm::state::LuaState;
use rilua::{LuaApiMut, LuaResult, Val};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

/// Structures contain structures; the documentation has no deeper real nesting.
const MAX_STRUCTURE_DEPTH: u32 = 6;

/// Calls of functions the engine has no behavior for, by API name.
#[derive(Clone, Debug, Default)]
pub struct UnmodelledCalls {
    calls: BTreeMap<String, UnmodelledCall>,
    /// API names and callers whose `[unmodelled]` line is on stderr already.
    reported: BTreeSet<(String, String)>,
}

#[derive(Clone, Debug)]
pub struct UnmodelledCall {
    pub count: u64,
    /// `file:line` of the first call from Lua.
    pub first_caller: String,
    pub last_caller: String,
}

impl UnmodelledCalls {
    fn record(&mut self, name: &str, caller: Option<Caller>) {
        let place = caller.map_or_else(|| "the engine".to_owned(), |caller| caller.to_string());
        if caller.is_some_and(|caller| !caller.is_client_code())
            && self.reported.insert((name.to_owned(), place.clone()))
        {
            eprintln!("[unmodelled] {name} called from {place}");
        }
        if let Some(call) = self.calls.get_mut(name) {
            call.count += 1;
            call.last_caller = place;
            return;
        }
        self.calls.insert(
            name.to_owned(),
            UnmodelledCall {
                count: 1,
                first_caller: place.clone(),
                last_caller: place,
            },
        );
    }

    /// Print the `[unmodelled]` lines again, so that each test names the calls it depends on.
    pub fn report_again(&mut self) {
        self.reported.clear();
    }

    pub fn iter(&self) -> impl Iterator<Item = (&str, &UnmodelledCall)> {
        self.calls.iter().map(|(name, call)| (name.as_str(), call))
    }
}

/// Lines for the stderr summary of a command. Empty if every call was modelled.
pub fn unmodelled_summary_lines(state: &SimState) -> Vec<String> {
    let mut calls: Vec<_> = state.unmodelled_calls.iter().collect();
    if calls.is_empty() {
        return Vec::new();
    }
    calls.sort_by_key(|(name, call)| (std::cmp::Reverse(call.count), *name));
    let total: u64 = calls.iter().map(|(_, call)| call.count).sum();
    let mut lines = vec![format!(
        "Unmodelled API: {} function(s) returned documented default values in {total} call(s)",
        calls.len()
    )];
    lines.extend(calls.into_iter().map(|(name, call)| {
        format!(
            "  {name}: {} call(s), first from {}",
            call.count, call.first_caller
        )
    }));
    lines
}

/// `A_Admin.GetUnmodelledCalls()`: `{ [name] = { count, caller, lastCaller } }`.
pub(crate) fn get_unmodelled_calls(state: &mut LuaState) -> LuaResult<u32> {
    let calls: Vec<_> = borrow_state_mut(state)?
        .unmodelled_calls
        .iter()
        .map(|(name, call)| (name.to_owned(), call.clone()))
        .collect();
    let result = create_table(state);
    for (name, call) in calls {
        let entry = create_table(state);
        let caller = create_string(state, &call.first_caller);
        let last_caller = create_string(state, &call.last_caller);
        table_set(state, entry, "count", Val::Num(call.count as f64));
        table_set(state, entry, "caller", caller);
        table_set(state, entry, "lastCaller", last_caller);
        table_set(state, result, &name, entry);
    }
    state.push(result);
    Ok(1)
}

/// `A_Admin.GetUnmodelledFunctions()`: `{ [name] = true }` for every documented or observed
/// function whose result does not come from a model, called or not.
pub(crate) fn get_unmodelled_functions(state: &mut LuaState) -> LuaResult<u32> {
    let result = create_table(state);
    if let Some(manifest) = active() {
        let global = Val::Table(state.global);
        for name in manifest
            .functions
            .keys()
            .chain(&manifest.undocumented_functions)
        {
            let (namespace, member) = split_name(name);
            let function = parent_table(state, global, namespace)
                .map_or(Val::Nil, |parent| table_get(state, parent, member));
            let unmodelled = records_calls(state, function);
            if unmodelled {
                table_set(state, result, name, Val::Bool(true));
            }
        }
    }
    state.push(result);
    Ok(1)
}

/// `A_Admin.ReportUnmodelledCallsAgain()`: see [`UnmodelledCalls::report_again`].
pub(crate) fn report_unmodelled_calls_again(state: &mut LuaState) -> LuaResult<u32> {
    borrow_state_mut(state)?.unmodelled_calls.report_again();
    Ok(0)
}

/// Whether calls of `function` are recorded, also behind the check of a protected function.
fn records_calls(state: &mut LuaState, function: Val) -> bool {
    let function = protected_original(state, function).unwrap_or(function);
    let Val::Function(reference) = function else {
        return false;
    };
    let Some(Closure::Rust(closure)) = state.gc.closures.get(reference) else {
        return false;
    };
    [call_stub as RustFn, call_fixed_answer]
        .into_iter()
        .any(|recording| std::ptr::fn_addr_eq(closure.func, recording))
}

// ── Enums and constants ─────────────────────────────────────────────────────

/// Make every documented enum and constant group exactly the documented one, and
/// remove those the previous client had. Table identities stay, because the
/// secure environment and engine code hold references to them.
const APPLY_VALUES_LUA: &str = r#"
    local enums, constants, removed = ...
    local next, rawget, rawset = next, rawget, rawset
    local function apply(target, groups, exact)
        for name, members in next, groups do
            local group = rawget(target, name)
            if group == nil then
                group = {}
                rawset(target, name, group)
            elseif exact then
                for key in next, group do
                    if members[key] == nil then
                        rawset(group, key, nil)
                    end
                end
            end
            for key, value in next, members do
                rawset(group, key, value)
            end
        end
    end
    apply(Enum, enums, true)
    apply(Constants, constants, false)
    for _, name in next, removed do
        if name.enum then
            rawset(Enum, name.enum, nil)
        elseif name.member then
            local group = rawget(Constants, name.group)
            if group then
                rawset(group, name.member, nil)
            end
        else
            rawset(Constants, name.group, nil)
        end
    end
"#;

pub(crate) fn apply_values(lua: &mut rilua::Lua) -> crate::Result<()> {
    let Some(manifest) = active() else {
        return Ok(());
    };
    let chunk = LuaApiMut::load(lua, APPLY_VALUES_LUA)?;
    let state = lua.state_mut();
    let enums = groups_table(state, &manifest.enums)?;
    let constants = groups_table(state, &manifest.constants)?;
    let removed = removed_table(state, manifest);
    let arguments = [enums, constants, removed];
    lua.call_function(&chunk, &arguments)?;
    crate::lua_api::globals::security::mark_secure(lua, &chunk)?;
    lua.call_function(&chunk, &arguments)?;
    Ok(())
}

/// Listed by the documentation, but absent from the client (12.2.0.71601).
const ENUMS_NOT_IN_CLIENT: &[&str] = &["SecretTag"];

fn groups_table(state: &mut LuaState, groups: &BTreeMap<String, Members>) -> LuaResult<Val> {
    let table = create_table(state);
    for (name, members) in groups {
        let group = create_table(state);
        for (member, value) in members {
            let value = json_scalar(state, value).ok_or_else(|| {
                rilua::runtime_error(format!("API manifest: {name}.{member} is not a scalar"))
            })?;
            table_set(state, group, member, value);
        }
        table_set(state, table, name, group);
    }
    Ok(table)
}

fn json_scalar(state: &mut LuaState, value: &Value) -> Option<Val> {
    match value {
        Value::Bool(value) => Some(Val::Bool(*value)),
        Value::Number(number) => number.as_f64().map(Val::Num),
        Value::String(text) => Some(create_string(state, text)),
        _ => None,
    }
}

fn removed_table(state: &mut LuaState, manifest: &ApiManifest) -> Val {
    let list = create_table(state);
    let mut index = 0;
    let mut push = |state: &mut LuaState, fields: &[(&'static str, &str)]| {
        let entry = create_table(state);
        for (key, value) in fields {
            let value = create_string(state, value);
            table_set(state, entry, key, value);
        }
        index += 1;
        crate::c_api::helpers::set_table_array(state, list, index, entry);
    };
    let measured = crate::client_profile::is_active_retail_12_2_0();
    let absent = ENUMS_NOT_IN_CLIENT.iter().copied().filter(|_| measured);
    for name in manifest
        .removed
        .enums
        .iter()
        .map(String::as_str)
        .chain(absent)
    {
        push(state, &[("enum", name)]);
    }
    for name in &manifest.removed.constants {
        match name.split_once('.') {
            Some((group, member)) => push(state, &[("group", group), ("member", member)]),
            None => push(state, &[("group", name)]),
        }
    }
    list
}

// ── Functions ───────────────────────────────────────────────────────────────

fn split_name(name: &str) -> (Option<&str>, &str) {
    match name.split_once('.') {
        Some((namespace, member)) => (Some(namespace), member),
        None => (None, name),
    }
}

/// Remove functions the client no longer has. Runs before the stubs are installed.
fn remove_retired_functions(state: &mut LuaState, manifest: &ApiManifest) -> LuaResult<()> {
    let environments = [
        Val::Table(state.global),
        Val::Table(secure_env_table(state)?),
    ];
    for name in &manifest.removed.functions {
        let (namespace, member) = split_name(name);
        for environment in environments {
            let parent = match namespace {
                Some(namespace) => table_get(state, environment, namespace),
                None => environment,
            };
            if matches!(parent, Val::Table(_)) {
                table_set(state, parent, member, Val::Nil);
            }
        }
    }
    Ok(())
}

/// Install a stub for each documented function that no other code registered.
/// Must run after all native registrations and before client Lua.
pub(crate) fn install_stubs(lua: &mut rilua::Lua) -> crate::Result<()> {
    let Some(manifest) = active() else {
        return Ok(());
    };
    let state = lua.state_mut();
    remove_retired_functions(state, manifest)?;
    let global = Val::Table(state.global);
    let secure = Val::Table(secure_env_table(state)?);
    for (name, function) in &manifest.functions {
        let (namespace, member) = split_name(name);
        let implemented = is_function(state, global, namespace, member)
            || is_function(state, secure, namespace, member);
        // The verified publication tables decide where an implemented function is
        // visible, so a function that only the secure environment has stays there.
        if implemented {
            continue;
        }
        if !function.is_secure_only() {
            install_stub(state, global, namespace, member, name);
        }
        install_stub(state, secure, namespace, member, name);
    }
    install_undocumented_stubs(state, manifest, [global, secure]);
    publish_new_functions(state, manifest)?;
    publish_unhookable_functions(state, manifest)?;
    Ok(())
}

/// The client has functions its documentation does not mention.
fn install_undocumented_stubs(
    state: &mut LuaState,
    manifest: &ApiManifest,
    environments: [Val; 2],
) {
    for name in &manifest.undocumented_functions {
        let (namespace, member) = split_name(name);
        let mut exists = |environment| {
            parent_table(state, environment, namespace)
                .is_some_and(|parent| table_get(state, parent, member) != Val::Nil)
        };
        if environments.into_iter().any(&mut exists) {
            continue;
        }
        let [global, secure] = environments;
        if !manifest.undocumented_secure_functions.contains(name) {
            install_stub(state, global, namespace, member, name);
        }
        install_stub(state, secure, namespace, member, name);
    }
}

/// `{ [function] = true, [namespace] = { [function] = true } }` for `hooksecurefunc`.
fn publish_unhookable_functions(state: &mut LuaState, manifest: &ApiManifest) -> LuaResult<()> {
    let names = create_table(state);
    registry_set(state, "__wow_functions_without_secure_hooks", names);
    for (name, function) in &manifest.functions {
        if function.secure_hooks_allowed {
            continue;
        }
        let (namespace, member) = split_name(name);
        let mut group = names;
        if let Some(namespace) = namespace {
            group = table_get(state, names, namespace);
            if !matches!(group, Val::Table(_)) {
                group = create_table(state);
                table_set(state, names, namespace, group);
            }
        }
        table_set(state, group, member, Val::Bool(true));
    }
    Ok(())
}

/// The verified publication table describes 12.1.5. Every documented function in it
/// without an `Environment` exists in both environments, and so do nearly all
/// undocumented ones, so the functions of later versions get the same treatment.
fn publish_new_functions(state: &mut LuaState, manifest: &ApiManifest) -> LuaResult<()> {
    let global = Val::Table(state.global);
    let secure = Val::Table(secure_env_table(state)?);
    let documented = manifest
        .functions
        .iter()
        .filter(|(_, function)| !function.is_secure_only())
        .map(|(name, _)| name);
    for name in documented.chain(&manifest.undocumented_functions) {
        let (namespace, member) = split_name(name);
        if crate::c_api::verified_r88y_flag(namespace.unwrap_or("_G"), member).is_some()
            || is_function(state, secure, namespace, member)
        {
            continue;
        }
        let Some(parent) = parent_table(state, global, namespace) else {
            continue;
        };
        let Val::Function(function) = table_get(state, parent, member) else {
            continue;
        };
        let copy = match state.gc.closures.get(function) {
            Some(Closure::Rust(closure)) if closure.upvalues.is_empty() => {
                let copy = Closure::Rust(RustClosure::new(closure.func, &closure.name));
                Val::Function(state.gc.alloc_closure(copy))
            }
            _ => Val::Function(function),
        };
        set_function(state, secure, namespace, member, copy);
    }
    Ok(())
}

/// Functions of namespaces that neither the documentation nor the observed client names.
/// INFERRED: Blizzard_Game/Mainline/Game.lua calls this one each time Escape reaches the
/// world, before it clears the target, and it does not ask whether the function exists.
const USED_BY_THE_UI: &[&str] = &["C_SpectatingUI.IsSpectating"];

/// Remove `C_` functions that the observed client does not have, so that
/// `if C_Foo.Bar then` checks take the same branch as in the client. The observed
/// client was in game; the glue screens keep their functions.
pub(crate) fn prune_absent_functions(lua: &mut rilua::Lua) -> crate::Result<()> {
    let Some(manifest) = active() else {
        return Ok(());
    };
    let state = lua.state_mut();
    let environments = [
        (Val::Table(state.global), false),
        (Val::Table(secure_env_table(state)?), true),
    ];
    for (environment, secure) in environments {
        for (namespace, table) in client_namespaces(state, environment) {
            let members = function_names(state, table);
            let mut kept = members.len();
            for member in &members {
                let name = format!("{namespace}.{member}");
                // The observation does not cover the secure environment.
                let verified = USED_BY_THE_UI.contains(&name.as_str())
                    || (secure && crate::c_api::verified_r88y_flag(&namespace, member).is_some());
                if manifest.has_function(&name) == Some(false) && !verified {
                    table_set(state, table, member, Val::Nil);
                    kept -= 1;
                }
            }
            if kept == 0 && !members.is_empty() {
                table_set(state, environment, &namespace, Val::Nil);
            }
        }
    }
    Ok(())
}

fn client_namespaces(state: &mut LuaState, environment: Val) -> Vec<(String, Val)> {
    string_entries(state, environment)
        .into_iter()
        .filter(|(name, value)| name.starts_with("C_") && matches!(value, Val::Table(_)))
        .collect()
}

fn function_names(state: &mut LuaState, table: Val) -> Vec<String> {
    string_entries(state, table)
        .into_iter()
        .filter(|(_, value)| matches!(value, Val::Function(_)))
        .map(|(name, _)| name)
        .collect()
}

pub(super) fn string_entries(state: &LuaState, table: Val) -> Vec<(String, Val)> {
    let Val::Table(reference) = table else {
        return Vec::new();
    };
    let Some(table) = state.gc.tables.get(reference) else {
        return Vec::new();
    };
    let mut entries = Vec::new();
    let mut key = Val::Nil;
    while let Ok(Some((next, value))) = table.next(key, &state.gc.string_arena) {
        if matches!(next, Val::Str(_))
            && let Some(name) = val_to_string(state, next)
        {
            entries.push((name, value));
        }
        key = next;
    }
    entries
}

fn parent_table(state: &mut LuaState, environment: Val, namespace: Option<&str>) -> Option<Val> {
    let parent = match namespace {
        Some(namespace) => table_get(state, environment, namespace),
        None => environment,
    };
    matches!(parent, Val::Table(_)).then_some(parent)
}

fn is_function(
    state: &mut LuaState,
    environment: Val,
    namespace: Option<&str>,
    member: &str,
) -> bool {
    parent_table(state, environment, namespace)
        .is_some_and(|parent| matches!(table_get(state, parent, member), Val::Function(_)))
}

/// Functions whose default is the true answer here, because the simulated character has nothing
/// that they could tell about: no garrison followers, no quest with a time limit, no unit that a
/// quest names as its boss, no battle pets, no war games, no cinematics, no voice chat and no
/// lines from communities. Others only act outside of the interface, such as on the sound.
/// Their calls do not count as unmodelled.
const RIGHT_BY_DEFAULT: &[&str] = &[
    "BNRequestInviteFriend",
    "C_Club.GetInfoFromLastCommunityChatLine",
    "C_Garrison.GetFollowerAbilities",
    "C_Garrison.GetFollowerAbilityInfo",
    "C_Garrison.GetFollowerInfo",
    "C_Garrison.IsFollowerCollected",
    "C_QuestLog.GetQuestTimers",
    "C_TrainingRoom.IsInTrainingRoom",
    "C_VoiceChat.SetPortraitTexture",
    "FlashClientIcon",
    "GetEvictionTimeRemaining",
    "GetRewardSkillLineID",
    "InCinematic",
    "IsWargame",
    "PlayAutoAcceptQuestSound",
    "Sound_GameSystem_RestartSoundSystem",
    "UnitBattlePetType",
    "UnitDefenseSkill",
    "UnitIsQuestBoss",
];

pub(crate) fn is_right_by_default(name: &str) -> bool {
    RIGHT_BY_DEFAULT.contains(&name)
}

fn install_stub(
    state: &mut LuaState,
    environment: Val,
    namespace: Option<&str>,
    member: &str,
    name: &str,
) {
    let answer = if is_right_by_default(name) {
        call_right_default
    } else {
        call_stub
    };
    let closure = Closure::Rust(RustClosure::new(answer, name));
    let function = Val::Function(state.gc.alloc_closure(closure));
    set_function(state, environment, namespace, member, function);
}

fn set_function(
    state: &mut LuaState,
    environment: Val,
    namespace: Option<&str>,
    member: &str,
    function: Val,
) {
    let parent = match namespace {
        Some(namespace) => match table_get(state, environment, namespace) {
            table @ Val::Table(_) => table,
            _ => {
                let table = create_table(state);
                table_set(state, environment, namespace, table);
                table
            }
        },
        None => environment,
    };
    table_set(state, parent, member, function);
}

/// The API name of a stub is the name of its closure.
fn call_stub(state: &mut LuaState) -> LuaResult<u32> {
    let name = running_native_name(state);
    push_unmodelled_default(state, &name)
}

fn call_right_default(state: &mut LuaState) -> LuaResult<u32> {
    let name = running_native_name(state);
    push_default(state, &name)
}

fn push_unmodelled_default(state: &mut LuaState, name: &str) -> LuaResult<u32> {
    record_unmodelled(state, name)?;
    push_default(state, name)
}

fn push_default(state: &mut LuaState, name: &str) -> LuaResult<u32> {
    match active().and_then(|manifest| manifest.functions.get(name)) {
        Some(function) => push_default_returns(state, function),
        None => push_undocumented_default(state, split_name(name).1),
    }
}

/// The answer of a function that the engine implements but has no data for. With the
/// manifest of 12.2 it is the documented default and counts as unmodelled, so that an
/// addon does not get an error that the client does not raise. Else it is that error.
pub(crate) fn unknown_answer(state: &mut LuaState, name: &str, error: &str) -> LuaResult<u32> {
    if !crate::client_profile::has_api_manifest() {
        return Err(rilua::runtime_error(error));
    }
    push_unmodelled_default(state, name)
}

/// INFERRED from the documented functions: of 1060 that ask a question by their name nearly
/// all return a boolean, and every `GetNum` function returns a number.
fn push_undocumented_default(state: &mut LuaState, member: &str) -> LuaResult<u32> {
    const QUESTIONS: [&str; 6] = ["Is", "Has", "Can", "Are", "Does", "Should"];
    let asks = |prefix: &&str| {
        member
            .strip_prefix(prefix)
            .is_some_and(|rest| rest.starts_with(|first: char| first.is_ascii_uppercase()))
    };
    let value = if member.starts_with("GetNum") {
        Val::Num(0.0)
    } else if QUESTIONS.iter().any(asks) {
        Val::Bool(false)
    } else {
        return Ok(0);
    };
    state.push(value);
    Ok(1)
}

/// The method of a widget type that the client has and this engine does not implement.
pub(crate) fn method_stub(state: &mut LuaState, widget: &str, method: &str) -> Val {
    let name = format!("{widget}:{method}");
    let closure = Closure::Rust(RustClosure::new(call_method_stub, &name));
    Val::Function(state.gc.alloc_closure(closure))
}

fn call_method_stub(state: &mut LuaState) -> LuaResult<u32> {
    frame_id_from_stack(state, 1)?;
    let name = running_native_name(state);
    record_unmodelled(state, &name)?;
    let documentation = name
        .split_once(':')
        .and_then(|(widget, method)| crate::api_manifest::widget(widget)?.documentation(method));
    match documentation {
        Some(function) => push_default_returns(state, function),
        None => Ok(0),
    }
}

/// Record a call whose result does not come from a model. Real functions that
/// ignore part of their contract may call this too.
pub(crate) fn record_unmodelled(state: &LuaState, name: &str) -> LuaResult<()> {
    borrow_state_mut(state)?
        .unmodelled_calls
        .record(name, lua_caller(state));
    Ok(())
}

/// What computes the fixed answers, by API name.
const FIXED_ANSWERS_KEY: &str = "__wow_fixed_answers";

/// A function that gives an answer of the simulator's own instead of one from a model,
/// and records its calls. `original` is what computes the answer. It is found by name,
/// because the secure environment gets copies of native functions without their upvalues.
pub(crate) fn fixed_answer(state: &mut LuaState, name: &str, original: Val) -> Val {
    let originals = registry_table_or_create(state, FIXED_ANSWERS_KEY);
    table_set(state, originals, name, original);
    let closure = Closure::Rust(RustClosure::new(call_fixed_answer, name));
    Val::Function(state.gc.alloc_closure(closure))
}

fn call_fixed_answer(state: &mut LuaState) -> LuaResult<u32> {
    let name = running_native_name(state);
    record_unmodelled(state, &name)?;
    let originals = registry_get(state, FIXED_ANSWERS_KEY);
    let original = table_get(state, originals, &name);
    continue_as(state, original)
}

/// The Lua code that called a native function.
#[derive(Clone, Copy)]
struct Caller<'a> {
    source: &'a str,
    line: u32,
}

impl Caller<'_> {
    /// Blizzard's interface code, whose calls the author of an addon cannot change.
    fn is_client_code(&self) -> bool {
        const BLIZZARD: &[u8] = b"interface/addons/blizzard_";
        self.source.len() >= BLIZZARD.len()
            && self.source.bytes().zip(BLIZZARD).all(|(byte, expected)| {
                byte.to_ascii_lowercase() == *expected || (byte == b'\\' && *expected == b'/')
            })
    }
}

impl std::fmt::Display for Caller<'_> {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "{}:{}", self.source, self.line)
    }
}

/// The nearest script below the running native function.
fn lua_caller(state: &LuaState) -> Option<Caller<'_>> {
    for frame in (0..state.ci).rev() {
        let info = &state.call_stack[frame];
        let Val::Function(reference) = state.stack_get(info.func) else {
            continue;
        };
        let Some(Closure::Lua(closure)) = state.gc.closures.get(reference) else {
            continue;
        };
        if is_host_chunk(&closure.proto.source) {
            continue;
        }
        let line = closure
            .proto
            .line_info
            .get(info.saved_pc.saturating_sub(1))
            .copied()
            .unwrap_or_default();
        let source = closure.proto.source.trim_start_matches(['@', '=']);
        let source = source.split('\n').next().unwrap_or_default();
        return Some(Caller { source, line });
    }
    None
}

// ── Documented default values ───────────────────────────────────────────────

fn push_default_returns(state: &mut LuaState, function: &FunctionDoc) -> LuaResult<u32> {
    if function.may_return_nothing {
        return Ok(0);
    }
    let mut count = 0;
    for value in &function.returns {
        // A variable-length list of a function without a model is empty.
        if value.stride_index.is_some() {
            break;
        }
        let value = default_value(state, value, 0)?;
        state.push(value);
        count += 1;
    }
    Ok(count)
}

pub(super) fn default_value(state: &mut LuaState, value: &ValueDoc, depth: u32) -> LuaResult<Val> {
    if let Some(default) = &value.default
        && let Some(default) = json_scalar(state, default)
    {
        if !is_symbol(value, default) {
            return Ok(default);
        }
        if let Some(member) = enum_member(state, &value.kind, default) {
            return Ok(Val::Num(member));
        }
    }
    if value.nilable || depth > MAX_STRUCTURE_DEPTH {
        return Ok(Val::Nil);
    }
    if let Some(mixin) = &value.mixin {
        return mixin_value(state, &value.kind, mixin);
    }
    scalar_or_table(state, &value.kind, depth)
}

fn enum_member(state: &LuaState, kind: &str, name: Val) -> Option<f64> {
    let name = val_to_string(state, name)?;
    active()?.enums.get(kind)?.get(&name)?.as_f64()
}

/// The documentation writes some defaults as the name of an enum member.
fn is_symbol(value: &ValueDoc, default: Val) -> bool {
    matches!(default, Val::Str(_)) && !is_text(&value.kind)
}

fn is_text(kind: &str) -> bool {
    matches!(
        kind,
        "string" | "cstring" | "stringView" | "textureKit" | "textureAtlas" | "WOWGUID"
    ) || kind.to_ascii_lowercase().starts_with("kstring")
}

fn scalar_or_table(state: &mut LuaState, kind: &str, depth: u32) -> LuaResult<Val> {
    if is_text(kind) {
        return Ok(create_string(state, ""));
    }
    match kind {
        "bool" => return Ok(Val::Bool(false)),
        "luaIndex" => return Ok(Val::Num(1.0)),
        "number"
        | "fileID"
        | "BigUInteger"
        | "BigInteger"
        | "time_t"
        | "WOWMONEY"
        | "uiUnit"
        | "Seconds"
        | "SoundHandle"
        | "UnitCastBarID"
        | "SingleColorValue"
        | "uiFontHeight"
        | "FrameTime"
        | "EncounterTimelineEventID" => return Ok(Val::Num(0.0)),
        "table" | "TooltipData" => return Ok(create_table(state)),
        "LuaDurationObject" => return zero_duration(state),
        _ => {}
    }
    let Some(manifest) = active() else {
        return Ok(Val::Nil);
    };
    if let Some(members) = manifest.enums.get(kind) {
        return Ok(Val::Num(enum_default(members)));
    }
    let Some(fields) = manifest.structures.get(kind) else {
        // Script objects and callbacks have no neutral value.
        return Ok(Val::Nil);
    };
    let table = create_table(state);
    for field in fields {
        let value = default_value(state, field, depth + 1)?;
        table_set(state, table, &field.name, value);
    }
    Ok(table)
}

fn enum_default(members: &Members) -> f64 {
    let values = || members.values().filter_map(Value::as_f64);
    if values().any(|value| value == 0.0) {
        return 0.0;
    }
    values().reduce(f64::min).unwrap_or_default()
}

fn mixin_value(state: &mut LuaState, kind: &str, mixin: &str) -> LuaResult<Val> {
    let table = create_table(state);
    let fields: &[&str] = match kind {
        "vector2" => &["x", "y"],
        "vector3" => &["x", "y", "z"],
        "colorRGB" => &["r", "g", "b"],
        "colorRGBA" => &["r", "g", "b", "a"],
        _ => &[],
    };
    for field in fields {
        table_set(state, table, field, Val::Num(0.0));
    }
    let global = Val::Table(state.global);
    let methods = table_get(state, global, mixin);
    let apply = table_get(state, global, "Mixin");
    if matches!(methods, Val::Table(_)) && matches!(apply, Val::Function(_)) {
        call_function_state(state, apply, &[table, methods])?;
    }
    Ok(table)
}

fn zero_duration(state: &mut LuaState) -> LuaResult<Val> {
    let global = Val::Table(state.global);
    let namespace = table_get(state, global, "C_DurationUtil");
    if !matches!(namespace, Val::Table(_)) {
        return Ok(Val::Nil);
    }
    match table_get(state, namespace, "CreateDuration") {
        create @ Val::Function(_) => call_function_state(state, create, &[]),
        _ => Ok(Val::Nil),
    }
}

#[cfg(all(test, feature = "retail-12-2-0"))]
#[path = "manifest_api_tests.rs"]
mod tests;
