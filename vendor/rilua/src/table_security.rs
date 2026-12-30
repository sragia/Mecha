//! Opt-in table-access policy and opaque secret keys for WoW consumers.
//!
//! This is not a general secret-value VM: wrappers cannot participate in Lua
//! arithmetic. Secret booleans support guarded control-flow and comparisons;
//! secret numbers support guarded ordering. Other wrapped payloads remain opaque.
//! The private payload is GC-traced and never stored in fenv.
//! Access-boundary callers must invoke `check_table_access` before reading or
//! mutating a table. Low-level arena/table operations remain trusted host APIs.

use crate::api::{LuaApiMut, stack_taint_origin, state_is_secure};
use crate::vm::gc::arena::GcRef;
use crate::vm::metatable::val_raw_equal;
use crate::vm::proto::Proto;
use crate::vm::state::LuaState;
use crate::vm::table::Table;
use crate::vm::value::Userdata;
use crate::{Lua, LuaError, LuaResult, Val, runtime_error};

#[cfg(test)]
#[path = "table_security_tests.rs"]
mod tests;

const DISALLOW_TAINTED_ACCESS: u8 = 1;
const DISALLOW_SECRET_KEYS: u8 = 2;
const SECRET_WRAP_CONTENTS: u8 = 4;

/// Secret capability bits, matching WoW 12.2 `Enum.SecretCapability`.
pub mod secret_caps {
    pub const NONE: u32 = 0;
    pub const SCALAR: u32 = 2;
    pub const INDEX: u32 = 4;
    pub const FORMAT: u32 = 8;
    pub const TOGGLE: u32 = 16;
    pub const COLOR: u32 = 32;
    pub const ASSET: u32 = 64;

    /// Capabilities a payload type can carry, from the enum's own field
    /// documentation: numbers for Scalar/Index/Color, numbers and strings for
    /// Format/Asset, booleans for Toggle. Other types carry none.
    pub const fn valid_for(kind: super::SecretPayloadKind) -> u32 {
        match kind {
            super::SecretPayloadKind::Number => SCALAR | INDEX | FORMAT | COLOR | ASSET,
            super::SecretPayloadKind::String => FORMAT | ASSET,
            super::SecretPayloadKind::Boolean => TOGGLE,
            _ => NONE,
        }
    }
}

/// Host policy run around `RustClosure`s that carry a boundary tag.
#[derive(Clone, Copy)]
pub struct ApiBoundary {
    /// Runs in the callee's frame before the function, with arguments at
    /// `base..top`. An error rejects the call before it has any effect.
    pub enter: fn(&mut LuaState, u32) -> LuaResult<BoundaryCall>,
    /// Runs in the callee's frame with the given number of results on top of
    /// the stack. It may replace results in place, and returns how many of the
    /// values on top of the stack are the results.
    pub exit: fn(&mut LuaState, u32, BoundaryCall, u32) -> LuaResult<u32>,
    /// Turns an error of the function into the one that its caller gets.
    pub fail: fn(&LuaState, u32, LuaError) -> LuaError,
}

/// What the entry hook decided for one call.
#[derive(Clone, Copy, Debug, Default)]
pub struct BoundaryCall {
    /// Let this frame, and only this frame, read secrets for a tainted caller.
    pub grant: bool,
    /// Always run the exit hook, even when no result is secret.
    pub inspect_results: bool,
    /// Host-defined data passed through to the exit hook.
    pub data: u64,
}

/// Call a tagged function. The untagged path never reaches this.
#[inline]
pub(crate) fn call_at_boundary(
    state: &mut LuaState,
    func: crate::vm::closure::RustFn,
    boundary: u32,
) -> LuaResult<u32> {
    let guarded = boundary & crate::vm::closure::BOUNDARY_ALWAYS_ENTER != 0
        || has_secret(state, state.base, state.top);
    if !guarded && boundary & crate::vm::closure::BOUNDARY_SECRET_RESULTS == 0 {
        return func(state);
    }
    call_with_boundary_hooks(state, func, boundary, guarded)
}

#[inline]
fn has_secret(state: &LuaState, start: usize, end: usize) -> bool {
    state.stack[start..end]
        .iter()
        .any(|value| matches!(value, Val::Userdata(_)) && is_secret_value(state, *value))
}

fn call_with_boundary_hooks(
    state: &mut LuaState,
    func: crate::vm::closure::RustFn,
    boundary: u32,
    enter: bool,
) -> LuaResult<u32> {
    let Some(hooks) = state.api_boundary else {
        return func(state);
    };
    let call = if enter {
        (hooks.enter)(state, boundary)?
    } else {
        BoundaryCall::default()
    };
    let grant = call.grant.then_some((state.current_thread, state.ci));
    let previous = std::mem::replace(&mut state.secret_grant, grant);
    let outcome = func(state);
    state.secret_grant = previous;
    let count = outcome.map_err(|error| (hooks.fail)(state, boundary, error))?;
    if call.inspect_results
        || (boundary & crate::vm::closure::BOUNDARY_SECRET_RESULTS != 0
            && has_secret(state, state.top - count as usize, state.top))
    {
        return (hooks.exit)(state, boundary, call, count);
    }
    Ok(count)
}

/// Only a secret's payload tag, never its bytes, identity, or contents.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SecretPayloadKind {
    Nil,
    Boolean,
    Number,
    String,
    Table,
    Function,
    Userdata,
    Thread,
    LightUserdata,
}

/// Inspect an authentic live wrapper's payload kind, independent of caller
/// taint or revocation. Ordinary values/collected wrappers return None.
pub fn secret_payload_kind(state: &LuaState, value: Val) -> Option<SecretPayloadKind> {
    let Val::Userdata(reference) = value else {
        return None;
    };
    let payload = state.gc.userdata.get(reference)?.secret_value()?;
    Some(match payload {
        Val::Nil => SecretPayloadKind::Nil,
        Val::Bool(_) => SecretPayloadKind::Boolean,
        Val::Num(_) => SecretPayloadKind::Number,
        Val::Str(_) => SecretPayloadKind::String,
        Val::Table(_) => SecretPayloadKind::Table,
        Val::Function(_) => SecretPayloadKind::Function,
        Val::Userdata(_) => SecretPayloadKind::Userdata,
        Val::Thread(_) => SecretPayloadKind::Thread,
        Val::LightUserdata(_) => SecretPayloadKind::LightUserdata,
    })
}

/// Metadata-only test for a wrapped table or a table with SecretWrapContents.
/// A plain table merely containing wrappers is not a secret table.
pub fn is_secret_table(state: &LuaState, value: Val) -> bool {
    secret_payload_kind(state, value) == Some(SecretPayloadKind::Table)
        || matches!(value, Val::Table(table) if table_wraps_contents(state, table))
}

#[inline]
pub(crate) fn table_wraps_contents(state: &LuaState, table: GcRef<Table>) -> bool {
    if !state.has_secret_contents_policy {
        return false;
    }
    state
        .gc
        .tables
        .get(table)
        .is_some_and(|table| table.security_flags & SECRET_WRAP_CONTENTS != 0)
}

/// Apply the flagged table's shallow storage/result policy. Missing nil remains
/// public; existing wrappers are preserved. Below Lua-value wrap permission.
#[inline]
pub(crate) fn wrap_table_value(state: &mut LuaState, table: GcRef<Table>, value: Val) -> Val {
    wrap_contents_result(state, value, table_wraps_contents(state, table))
}

#[inline]
pub(crate) fn wrap_contents_result(state: &mut LuaState, value: Val, contents_secret: bool) -> Val {
    if contents_secret && !value.is_nil() && !is_secret_value(state, value) {
        Val::Userdata(state.gc.alloc_userdata(Userdata::secret(value)))
    } else {
        value
    }
}

fn enable_secret_contents(state: &mut LuaState, table: GcRef<Table>) -> LuaResult<()> {
    let target = state
        .gc
        .tables
        .get(table)
        .ok_or_else(|| runtime_error("table has been collected"))?;
    if state.gc.tables.is_frozen(table) || target.is_read_only() {
        return Err(runtime_error(
            "cannot secure contents of an immutable table",
        ));
    }
    if table_wraps_contents(state, table) {
        return Ok(());
    }
    let entries = collect_table_entries(target);
    state.has_secret_contents_policy = true;
    // No GC safe point occurs between wrapper allocation and table rooting.
    state
        .gc
        .tables
        .get_mut(table)
        .ok_or_else(|| runtime_error("table has been collected"))?
        .security_flags |= SECRET_WRAP_CONTENTS;
    wrap_existing_table_entries(state, table, entries)
}

fn collect_table_entries(table: &Table) -> Vec<(Val, Val)> {
    table
        .array_slice()
        .iter()
        .copied()
        .enumerate()
        .filter(|(_, value)| !value.is_nil())
        .map(|(index, value)| (Val::Num((index + 1) as f64), value))
        .chain(table.hash_entries())
        .collect()
}

fn wrap_existing_table_entries(
    state: &mut LuaState,
    table: GcRef<Table>,
    entries: Vec<(Val, Val)>,
) -> LuaResult<()> {
    for (key, value) in entries {
        let value = wrap_table_value(state, table, value);
        state
            .gc
            .tables
            .get_mut(table)
            .ok_or_else(|| runtime_error("table has been collected"))?
            .raw_set(key, value, &state.gc.string_arena)?;
    }
    state.gc.barrier_back(table);
    Ok(())
}

/// Register `settablesecurity` alone, for hosts with their own secret globals.
pub fn register_set_table_security(lua: &mut Lua) -> LuaResult<()> {
    lua.register_function("settablesecurity", lua_set_table_security)
}

/// Register the optional globals. Ordinary Lua states retain their default API.
pub fn register_table_security(lua: &mut Lua) -> LuaResult<()> {
    register_set_table_security(lua)?;
    lua.register_function("secretwrap", lua_secret_wrap)?;
    lua.register_function("secretunwrap", lua_secret_unwrap)?;
    lua.register_function("issecretvalue", lua_is_secret_value)?;
    Ok(())
}

/// Table operation a guard reports. The client's tainted-table guard sites pass
/// `index`, `get length of`, `iterate` and `perform indexed assignment on`
/// (S9 §10.1); which simulator site maps to which word is best-guess beyond
/// reads, writes, length and iteration.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TableAccess {
    Index,
    IndexedAssignment,
    GetLength,
    Iterate,
}

impl TableAccess {
    const fn word(self) -> &'static str {
        match self {
            Self::Index => "index",
            Self::IndexedAssignment => "perform indexed assignment on",
            Self::GetLength => "get length of",
            Self::Iterate => "iterate",
        }
    }
}

/// Reject forbidden caller/key access. `None` covers keyless operations.
pub fn check_table_access(
    state: &LuaState,
    table: GcRef<Table>,
    key: Option<Val>,
    access: TableAccess,
) -> LuaResult<()> {
    let flags = state
        .gc
        .tables
        .get(table)
        .ok_or_else(|| runtime_error("table has been collected"))?
        .security_flags;
    if flags & DISALLOW_TAINTED_ACCESS != 0 && !state_is_secure(state) {
        let origin = stack_taint_origin(state).unwrap_or_default();
        return Err(runtime_error(format!(
            "attempted to {} a table that cannot be accessed while tainted (execution tainted by '{origin}')",
            access.word()
        )));
    }
    // A tainted caller may not use a secret as a key of any table (warcraft.wiki.gg
    // "Secret Values"); sharing the flagged table's message is best-guess.
    if key.is_some_and(|key| {
        is_secret_value(state, key)
            && (flags & DISALLOW_SECRET_KEYS != 0 || !can_access_secrets(state))
    }) {
        return Err(runtime_error(format!(
            "attempted to {} a table that cannot be indexed with secret keys",
            access.word()
        )));
    }
    Ok(())
}

/// Add a restriction; options accumulate.
///
/// Option 2 shallowly wraps stored
/// values and future checked writes/results. Keys and absent nil remain public.
/// INFERRED: eager wrapper storage makes raw/retained-iterator reads secret too.
pub fn set_table_security(state: &mut LuaState, table: GcRef<Table>, option: u32) -> LuaResult<()> {
    let flag = match option {
        0 => DISALLOW_TAINTED_ACCESS,
        1 => DISALLOW_SECRET_KEYS,
        2 => return enable_secret_contents(state, table),
        _ => return Err(runtime_error("invalid TableSecurityOption")),
    };
    let target = state
        .gc
        .tables
        .get_mut(table)
        .ok_or_else(|| runtime_error("table has been collected"))?;
    target.security_flags |= flag;
    Ok(())
}

/// Inspect only VM-owned wrappers, not arbitrary host userdata.
pub fn is_secret_value(state: &LuaState, value: Val) -> bool {
    let Val::Userdata(reference) = value else {
        return false;
    };
    state
        .gc
        .userdata
        .get(reference)
        .is_some_and(|value| value.secret_value().is_some())
}

/// Capability mask of an authentic wrapper; `None` for ordinary values.
/// Metadata only, so it needs no access to the payload.
pub fn secret_value_caps(state: &LuaState, value: Val) -> Option<u32> {
    let Val::Userdata(reference) = value else {
        return None;
    };
    let userdata = state.gc.userdata.get(reference)?;
    userdata.secret_value().map(|_| userdata.secret_caps())
}

const fn payload_kind(payload: Val) -> SecretPayloadKind {
    match payload {
        Val::Nil => SecretPayloadKind::Nil,
        Val::Bool(_) => SecretPayloadKind::Boolean,
        Val::Num(_) => SecretPayloadKind::Number,
        Val::Str(_) => SecretPayloadKind::String,
        Val::Table(_) => SecretPayloadKind::Table,
        Val::Function(_) => SecretPayloadKind::Function,
        Val::Userdata(_) => SecretPayloadKind::Userdata,
        Val::Thread(_) => SecretPayloadKind::Thread,
        Val::LightUserdata(_) => SecretPayloadKind::LightUserdata,
    }
}

/// Wrap with the type-valid subset of `caps`; existing secrets are returned
/// unchanged and never gain or lose capabilities.
pub fn wrap_secret_with_caps(state: &mut LuaState, value: Val, caps: u32) -> Val {
    if is_secret_value(state, value) {
        return value;
    }
    let caps = caps & secret_caps::valid_for(payload_kind(value));
    Val::Userdata(
        state
            .gc
            .alloc_userdata(Userdata::secret_with_caps(value, caps)),
    )
}

/// Trusted host code only: wrap, or copy an existing wrapper, so that the
/// result carries exactly the type-valid subset of `caps`. The original
/// wrapper keeps its own mask.
pub fn host_secret_with_exact_caps(state: &mut LuaState, value: Val, caps: u32) -> Val {
    let payload = secret_payload(state, value).unwrap_or(value);
    let caps = caps & secret_caps::valid_for(payload_kind(payload));
    if secret_value_caps(state, value) == Some(caps) {
        return value;
    }
    Val::Userdata(
        state
            .gc
            .alloc_userdata(Userdata::secret_with_caps(payload, caps)),
    )
}

/// Trusted host code only: the payload of a secret, or the value itself.
/// Never hand the result to a tainted caller.
pub fn host_secret_payload(state: &LuaState, value: Val) -> Val {
    secret_payload(state, value).unwrap_or(value)
}

/// Payload of a secret operand when the running code may read it.
#[inline(always)]
pub(crate) fn secure_secret_payload(state: &LuaState, value: Val) -> Val {
    if !matches!(value, Val::Userdata(_)) {
        return value;
    }
    match secret_payload(state, value) {
        Some(payload) if can_access_secrets(state) => payload,
        _ => value,
    }
}

/// Storing under a secret key makes the whole table secret (warcraft.wiki.gg
/// "Secret Values"): tainted code cannot access it, and its values read as secrets.
#[inline]
pub(crate) fn mark_secret_key(
    state: &mut LuaState,
    table: GcRef<Table>,
    key: Val,
) -> LuaResult<()> {
    if matches!(key, Val::Userdata(_)) && is_secret_value(state, key) {
        enable_secret_contents(state, table)?;
        set_table_security(state, table, 0)?;
    }
    Ok(())
}

/// Whether the running code may read or write this table's fields.
pub fn can_access_table(state: &LuaState, table: GcRef<Table>) -> bool {
    can_access_secrets(state)
        || state
            .gc
            .tables
            .get(table)
            .is_some_and(|table| table.security_flags & DISALLOW_TAINTED_ACCESS == 0)
}

/// Arithmetic on secrets by code that may read them. `None` defers to the
/// ordinary metamethod and error path. INFERRED: the result stays secret and
/// carries no capability, because no annotation describes derived arithmetic.
#[cold]
pub(crate) fn secure_secret_arith(
    state: &mut LuaState,
    left: Val,
    right: Val,
    operation: impl FnOnce(f64, f64) -> f64,
) -> Option<Val> {
    if secret_payload(state, left).is_none() && secret_payload(state, right).is_none()
        || !can_access_secrets(state)
    {
        return None;
    }
    let left = crate::vm::execute::coerce_to_number(host_secret_payload(state, left), &state.gc)?;
    let right = crate::vm::execute::coerce_to_number(host_secret_payload(state, right), &state.gc)?;
    Some(wrap_host_secret_number(state, operation(left, right)))
}

/// Join a pair with at least one secret string or number. Tainted code may do
/// this (warcraft.wiki.gg "Secret Values"). The result is a secret string with
/// no capability, matching the documented string formatters, whose secret
/// results have no `SecretCaps`.
#[cold]
pub(crate) fn concat_secrets(state: &mut LuaState, left: Val, right: Val) -> Option<Val> {
    if secret_payload(state, left).is_none() && secret_payload(state, right).is_none() {
        return None;
    }
    let mut bytes = Vec::new();
    for value in [left, right] {
        match host_secret_payload(state, value) {
            Val::Str(string) => bytes.extend_from_slice(state.gc.string_arena.get(string)?.data()),
            Val::Num(number) => crate::vm::value::append_lua_number_bytes(&mut bytes, number),
            _ => return None,
        }
    }
    let joined = Val::Str(state.gc.intern_string(&bytes));
    Some(Val::Userdata(
        state.gc.alloc_userdata(Userdata::secret(joined)),
    ))
}

/// Wrap without changing an already wrapped value. Returned values must be
/// rooted by the caller before any subsequent GC safe point.
///
/// A plain wrap carries no capability. INFERRED: the PTR documentation of the
/// function that preceded `secretwrapwithcaps` calls values that cannot carry
/// its tag "regular secret values", and untagged secrets are the ones that
/// tainted code can no longer pass to restricted sinks.
pub fn wrap_secret(state: &mut LuaState, value: Val) -> LuaResult<Val> {
    if is_secret_value(state, value) {
        return Ok(value);
    }
    Ok(Val::Userdata(
        state.gc.alloc_userdata(Userdata::secret(value)),
    ))
}

/// Create a secret result from a boolean computed by trusted Rust host code.
/// Unlike `wrap_secret`, this does not accept a Lua value or change caller taint.
/// The caller must root the result (for example, push it) before another GC safe point.
pub fn wrap_host_secret_bool(state: &mut LuaState, value: bool) -> Val {
    Val::Userdata(state.gc.alloc_userdata(Userdata::secret(Val::Bool(value))))
}

/// Create a secret result from a number computed by trusted Rust host code.
/// Unlike `wrap_secret`, this does not accept a Lua value or change caller taint.
/// The caller must root the result before another GC safe point.
pub fn wrap_host_secret_number(state: &mut LuaState, value: f64) -> Val {
    Val::Userdata(state.gc.alloc_userdata(Userdata::secret(Val::Num(value))))
}

/// Inspect an authentic live secret number using trusted Rust host code.
///
/// Permitted even for tainted or access-revoked callers; no Lua callback is invoked.
/// Input, caller taint, revocation, and guarded `unwrap_secret` remain unchanged.
/// Ordinary values, nonnumeric wrappers, and stale userdata are rejected before
/// invoking the closure. Closure errors propagate unchanged.
///
/// The result is host-side: this API does not push a public Lua value or mint a
/// wrapper. Trusted callers must not publish or log plaintext, including through
/// closure errors. Generic `T` does not prevent a caller from choosing `Val`;
/// maintaining the host-only boundary is the embedder's responsibility.
pub fn inspect_host_secret_number<T>(
    state: &LuaState,
    value: Val,
    inspect: impl FnOnce(f64) -> LuaResult<T>,
) -> LuaResult<T> {
    let Val::Userdata(reference) = value else {
        return Err(runtime_error("secret number expected"));
    };
    let Some(Val::Num(number)) = state
        .gc
        .userdata
        .get(reference)
        .and_then(Userdata::secret_value)
    else {
        return Err(runtime_error("secret number expected"));
    };
    inspect(number)
}

/// Copy a string computed by trusted Rust host code into a VM-owned secret result.
/// Unlike `wrap_secret`, this does not accept a Lua value or change caller taint.
/// The caller must root the result before another GC safe point.
pub fn wrap_host_secret_string(state: &mut LuaState, value: &str) -> Val {
    let payload = Val::Str(state.gc.intern_string(value.as_bytes()));
    Val::Userdata(state.gc.alloc_userdata(Userdata::secret(payload)))
}

/// Transform an authentic secret string using trusted host code.
///
/// Allowed even for a tainted or access-revoked caller. Never passes plaintext to a Lua callback.
/// INFERRED: the output is always secret; other payload kinds are rejected.
/// Accepts arbitrary bytes (including NUL and non-UTF-8). Closure errors leave
/// the input unchanged. Root the returned value before another GC safe point.
/// The closure must not publish plaintext or include it in error messages.
pub fn transform_host_secret_string(
    state: &mut LuaState,
    value: Val,
    transform: impl FnOnce(&[u8]) -> LuaResult<Vec<u8>>,
) -> LuaResult<Val> {
    let Val::Userdata(reference) = value else {
        return Err(runtime_error("secret string expected"));
    };
    let Some(Val::Str(string)) = state
        .gc
        .userdata
        .get(reference)
        .and_then(Userdata::secret_value)
    else {
        return Err(runtime_error("secret string expected"));
    };
    let bytes = state
        .gc
        .string_arena
        .get(string)
        .ok_or_else(|| runtime_error("secret string has been collected"))?
        .data();
    let output = transform(bytes)?;
    let payload = Val::Str(state.gc.intern_string(&output));
    Ok(Val::Userdata(
        state.gc.alloc_userdata(Userdata::secret(payload)),
    ))
}

/// Operation words for the client's secret-value formatter (S9 §11).
/// `perform boolean test on`, `negate`, `index` and `perform indexed assignment on`
/// are observed at native call sites; the opcode each one maps to is best-guess.
pub(crate) const BOOLEAN_TEST: &str = "perform boolean test on";
pub(crate) const NEGATE: &str = "negate";
pub(crate) const INDEX: &str = "index";
pub(crate) const INDEXED_ASSIGNMENT: &str = "perform indexed assignment on";
/// Best-guess: no native comparison call site was observed.
pub(crate) const COMPARE: &str = "compare";

/// Where the VM read an operand: the position prefix and, for a register, the
/// variable name of the native named form.
#[derive(Clone, Copy)]
pub(crate) struct OperandSite<'a> {
    pub(crate) proto: &'a Proto,
    pub(crate) pc: usize,
    pub(crate) reg: Option<usize>,
}

fn secret_payload(state: &LuaState, value: Val) -> Option<Val> {
    let Val::Userdata(reference) = value else {
        return None;
    };
    state.gc.userdata.get(reference)?.secret_value()
}

/// Raise the native secret-value violation for `value` (S9 §12). The named
/// form needs a resolved variable name; the taint clause needs a taint origin.
pub(crate) fn secret_violation(
    state: &LuaState,
    op: &str,
    value: Val,
    site: Option<OperandSite<'_>>,
) -> crate::LuaError {
    let type_name = secret_payload(state, value).map_or("userdata", Val::type_name);
    let name = site.and_then(|site| {
        crate::vm::debug_info::getobjname(
            site.proto,
            site.pc.saturating_sub(1),
            u32::try_from(site.reg?).ok()?,
            &state.gc.string_arena,
        )
    });
    let message = match (name, stack_taint_origin(state)) {
        (Some((kind, name)), Some(origin)) => format!(
            "attempt to {op} {kind} '{name}' (a secret {type_name} value, while execution tainted by '{origin}')"
        ),
        (Some((kind, name)), None) => {
            format!("attempt to {op} {kind} '{name}' (a secret {type_name} value)")
        }
        (None, Some(origin)) => {
            format!("attempt to {op} a secret {type_name} value (execution tainted by '{origin}')")
        }
        (None, None) => format!("attempt to {op} a secret {type_name} value"),
    };
    match site {
        Some(site) => crate::vm::execute::runtime_error(site.proto, site.pc, &message),
        None => crate::error::error_without_position(message),
    }
}

/// The violation of a library function that needs the plain value of a secret argument,
/// such as `perform numeric conversion on`. It has no position: the running function is
/// not a Lua function.
pub fn secret_operation_error(state: &LuaState, operation: &str, value: Val) -> crate::LuaError {
    secret_violation(state, operation, value, None)
}

/// Unwrap a secret operand of a Lua operation, raising the native violation
/// when the caller cannot access secrets. Ordinary values pass through.
fn unwrap_secret_operand(
    state: &LuaState,
    value: Val,
    op: &str,
    site: Option<OperandSite<'_>>,
) -> LuaResult<Val> {
    let Some(payload) = secret_payload(state, value) else {
        return Ok(value);
    };
    if !can_access_secrets(state) {
        return Err(secret_violation(state, op, value, site));
    }
    Ok(payload)
}

/// Return a secret boolean's payload through the secure-caller guard.
/// Non-boolean secret wrappers and ordinary Lua values keep their original behavior.
fn checked_secret_bool(
    state: &LuaState,
    value: Val,
    op: &str,
    site: Option<OperandSite<'_>>,
) -> LuaResult<Option<bool>> {
    let Some(Val::Bool(_)) = secret_payload(state, value) else {
        return Ok(None);
    };
    let Val::Bool(value) = unwrap_secret_operand(state, value, op, site)? else {
        unreachable!("a secret boolean's payload changed during inspection")
    };
    Ok(Some(value))
}

/// Evaluate truthiness without allowing a tainted caller to inspect a secret boolean.
/// Other opaque secret values retain their previous userdata truthiness.
#[inline(always)]
pub(crate) fn checked_truthiness(
    state: &LuaState,
    value: Val,
    op: &str,
    site: Option<OperandSite<'_>>,
) -> LuaResult<bool> {
    if !matches!(value, Val::Userdata(_)) {
        return Ok(value.is_truthy());
    }
    checked_truthiness_userdata(state, value, op, site)
}

#[cold]
fn checked_truthiness_userdata(
    state: &LuaState,
    value: Val,
    op: &str,
    site: Option<OperandSite<'_>>,
) -> LuaResult<bool> {
    if matches!(secret_payload(state, value), Some(Val::Nil)) {
        // "nil always evaluates as false" (warcraft.wiki.gg "Secret Values").
        return Ok(false);
    }
    Ok(checked_secret_bool(state, value, op, site)?.unwrap_or_else(|| value.is_truthy()))
}

/// Compare wrapped booleans and nil before userdata identity reveals a secret.
/// `None` delegates other values to the existing raw/metamethod path.
#[inline(always)]
pub(crate) fn checked_secret_equality(
    state: &LuaState,
    left: (Val, Option<OperandSite<'_>>),
    right: (Val, Option<OperandSite<'_>>),
) -> LuaResult<Option<bool>> {
    if !matches!(left.0, Val::Userdata(_)) && !matches!(right.0, Val::Userdata(_)) {
        return Ok(None);
    }
    checked_secret_equality_userdata(state, left, right)
}

#[cold]
fn checked_secret_equality_userdata(
    state: &LuaState,
    (left, left_site): (Val, Option<OperandSite<'_>>),
    (right, right_site): (Val, Option<OperandSite<'_>>),
) -> LuaResult<Option<bool>> {
    // Whether there is a value is public, also for a boolean (measured in 12.2.0.71601).
    let hides_nil = |value| matches!(secret_payload(state, value), Some(Val::Nil));
    if left.is_nil() && !hides_nil(right) || right.is_nil() && !hides_nil(left) {
        return Ok(Some(left.is_nil() && right.is_nil()));
    }
    if let Some(equal) =
        checked_secret_scalar_equality(state, (left, left_site), (right, right_site))?
    {
        return Ok(Some(equal));
    }
    let left_bool = checked_secret_bool(state, left, COMPARE, left_site)?;
    let right_bool = checked_secret_bool(state, right, COMPARE, right_site)?;
    if left_bool.is_none() && right_bool.is_none() {
        let left_nil = checked_secret_nil(state, left, left_site)?;
        let right_nil = checked_secret_nil(state, right, right_site)?;
        if !left_nil && !right_nil {
            if !is_secret_value(state, left) && !is_secret_value(state, right) {
                return Ok(None);
            }
            // The presence of a secret table is public, like that of a secret number.
            if left.is_nil() || right.is_nil() {
                return Ok(Some(false));
            }
            // INFERRED: a secret table or function is compared like any other secret.
            let left = unwrap_secret_operand(state, left, COMPARE, left_site)?;
            let right = unwrap_secret_operand(state, right, COMPARE, right_site)?;
            return Ok(Some(val_raw_equal(
                left,
                right,
                &state.gc.tables,
                &state.gc.string_arena,
            )));
        }
        return Ok(Some(
            (left_nil || left.is_nil()) && (right_nil || right.is_nil()),
        ));
    }
    let left = left_bool.or_else(|| match left {
        Val::Bool(value) => Some(value),
        _ => None,
    });
    let right = right_bool.or_else(|| match right {
        Val::Bool(value) => Some(value),
        _ => None,
    });
    Ok(Some(left.is_some() && left == right))
}

/// Compare when either side is a secret string or number. Comparing one with a
/// public nil stays allowed: the wiki documents that non-boolean secrets are
/// always true in a boolean test, so their presence is already public.
fn checked_secret_scalar_equality(
    state: &LuaState,
    (left, left_site): (Val, Option<OperandSite<'_>>),
    (right, right_site): (Val, Option<OperandSite<'_>>),
) -> LuaResult<Option<bool>> {
    let scalar = |value| {
        matches!(
            secret_payload(state, value),
            Some(Val::Num(_) | Val::Str(_))
        )
    };
    if !scalar(left) && !scalar(right) {
        return Ok(None);
    }
    if left.is_nil() || right.is_nil() {
        return Ok(Some(false));
    }
    let left = unwrap_secret_operand(state, left, COMPARE, left_site)?;
    let right = unwrap_secret_operand(state, right, COMPARE, right_site)?;
    Ok(Some(left == right))
}

fn checked_secret_nil(
    state: &LuaState,
    value: Val,
    site: Option<OperandSite<'_>>,
) -> LuaResult<bool> {
    if !matches!(secret_payload(state, value), Some(Val::Nil)) {
        return Ok(false);
    }
    Ok(unwrap_secret_operand(state, value, COMPARE, site)?.is_nil())
}

/// Resolve a wrapped table only for ordinary Lua indexing. Fields returned
/// by the table or its __index chain remain plain Lua values; this is not
/// recursive secret propagation or a native-verified information-flow policy.
#[inline(always)]
pub(crate) fn checked_secret_table_read(
    state: &LuaState,
    value: Val,
    site: Option<OperandSite<'_>>,
) -> LuaResult<Val> {
    if !matches!(value, Val::Userdata(_)) {
        return Ok(value);
    }
    checked_secret_table_read_userdata(state, value, site)
}

#[cold]
fn checked_secret_table_read_userdata(
    state: &LuaState,
    value: Val,
    site: Option<OperandSite<'_>>,
) -> LuaResult<Val> {
    // A secret string has string methods for code that may read it.
    if matches!(secret_payload(state, value), Some(Val::Str(_))) {
        return Ok(secure_secret_payload(state, value));
    }
    if !matches!(secret_payload(state, value), Some(Val::Table(_))) {
        return Ok(value);
    }
    unwrap_secret_operand(state, value, INDEX, site)
}

/// Inspect only wrapped booleans and numbers before order comparisons.
/// Lua still rejects ordering booleans; numeric payloads use ordinary Lua
/// ordering only after the stack-wide secure-caller check.
#[inline(always)]
pub(crate) fn checked_order_operand(
    state: &LuaState,
    value: Val,
    site: Option<OperandSite<'_>>,
) -> LuaResult<Val> {
    if !matches!(value, Val::Userdata(_)) {
        return Ok(value);
    }
    checked_order_operand_userdata(state, value, site)
}

#[cold]
fn checked_order_operand_userdata(
    state: &LuaState,
    value: Val,
    site: Option<OperandSite<'_>>,
) -> LuaResult<Val> {
    match secret_payload(state, value) {
        Some(Val::Bool(_) | Val::Num(_) | Val::Str(_)) => {
            unwrap_secret_operand(state, value, COMPARE, site)
        }
        _ => Ok(value),
    }
}

/// Unwrap to the original value for trusted host APIs, preserving table and
/// ordinary-key identity.
pub fn unwrap_secret(state: &LuaState, value: Val) -> LuaResult<Val> {
    let Some(payload) = secret_payload(state, value) else {
        return Ok(value);
    };
    if !can_access_secrets(state) {
        return Err(runtime_error(
            "secret access requires an untainted caller without revoked access",
        ));
    }
    Ok(payload)
}

/// Query the exact guard used by secret unwrapping.
///
/// Revocation is independent
/// of taint; securecall and debug taint edits cannot restore it. Saved resumer
/// frames also deny access, preventing coroutine entry from bypassing revocation.
///
/// A frame that the API boundary admitted may also read, for its own duration.
pub fn can_access_secrets(state: &LuaState) -> bool {
    if state.secret_grant == Some((state.current_thread, state.ci)) {
        return true;
    }
    state_is_secure(state) && !state.secret_context_is_revoked()
}

/// Revoke the current Lua context's access, or the immediate caller when called
/// inside a Rust function (the host binding for dropsecretaccess).
///
/// INFERRED: denial lasts through all descendants, protected calls, securecall,
/// tail calls, and coroutine yields. Access returns when that frame ends, even
/// by error. This does not taint the frame. No top-level sentinel revocation.
pub fn revoke_secret_access(state: &mut LuaState) -> LuaResult<()> {
    let target = if state.call_stack[state.ci].is_lua {
        state.ci
    } else {
        state.ci.saturating_sub(1)
    };
    if target == 0 {
        return Err(runtime_error(
            "secret access revocation requires an active calling context",
        ));
    }
    state.mark_secret_context_revoked(target);
    Ok(())
}

fn lua_set_table_security(state: &mut LuaState) -> LuaResult<u32> {
    if !state_is_secure(state) {
        return Ok(0);
    }
    let Val::Table(table) = state.stack_get(state.base) else {
        return Err(runtime_error("settablesecurity requires a table"));
    };
    let option = state.stack_get(state.base + 1);
    let option = match option {
        Val::Num(0.0) => 0,
        Val::Num(1.0) => 1,
        Val::Num(2.0) => 2,
        _ => return Err(runtime_error("invalid TableSecurityOption")),
    };
    set_table_security(state, table, option)?;
    Ok(0)
}

fn lua_secret_wrap(state: &mut LuaState) -> LuaResult<u32> {
    let count = state.top - state.base;
    for index in 0..count {
        let value = wrap_secret(state, state.stack_get(state.base + index))?;
        state.push(value);
    }
    Ok(count as u32)
}

fn lua_secret_unwrap(state: &mut LuaState) -> LuaResult<u32> {
    let count = state.top - state.base;
    for index in 0..count {
        let value = unwrap_secret(state, state.stack_get(state.base + index))?;
        state.push(value);
    }
    Ok(count as u32)
}

fn lua_is_secret_value(state: &mut LuaState) -> LuaResult<u32> {
    let secret = is_secret_value(state, state.stack_get(state.base));
    state.push(Val::Bool(secret));
    Ok(1)
}
