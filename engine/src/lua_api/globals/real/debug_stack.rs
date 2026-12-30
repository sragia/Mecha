//! `debugstack`, `debuglocals`, `GetCallstackHeight` and `GetSourceLocation`.
//!
//! VERIFIED text formats: the client tests of wowless (`data/test/debugstack.lua`,
//! `data/test/debuglocals.lua`, `addon/Wowless/debugapis.lua`) and error reports that a client wrote.
//! MEASURED on 12.2.0.71601 (`debugstack.*` and `debuglocals.*` of MechaProbe), and the same in error
//! reports of the released client: functions and userdata never show, and a text ends at its line
//! break.
//!
//! NOT MODELLED: for some errors a client returned secret texts (BugGrabber then notes
//! `debugstack() returned secrets.`). The rule for it is unknown.

use crate::lua_api::callstack::{FIRST_LEVELS, LAST_LEVELS, Level, ThreadStack};
use crate::lua_api::frame::methods::core_state::identity::{visible_name, visible_object_type};
use crate::lua_api::methods::{
    borrow_state, create_string, create_string_bytes, extract_frame_slot_zero_id,
};
use crate::lua_bridge::stack_val;
use rilua::table_security::{SecretPayloadKind, is_secret_table, secret_payload_kind};
use rilua::vm::closure::Closure;
use rilua::vm::debug_info::get_local_name;
use rilua::vm::gc::arena::GcRef;
use rilua::vm::state::{LuaState, LuaThread};
use rilua::vm::table::Table;
use rilua::{LuaApiMut, LuaResult, Val};

/// The client cuts the text of `debuglocals` here.
const MAX_LOCALS_BYTES: usize = 4095;
/// A temporary value on the stack without a name.
const TEMPORARY: &str = "(*temporary)";

pub(crate) fn register_all(lua: &mut rilua::Lua) -> LuaResult<()> {
    LuaApiMut::register_function(lua, "debugstack", debugstack)?;
    LuaApiMut::register_function(lua, "debuglocals", debuglocals)?;
    LuaApiMut::register_function(lua, "GetCallstackHeight", get_callstack_height)?;
    LuaApiMut::register_function(lua, "GetSourceLocation", get_source_location)
}

/// `GetCallstackHeight()`: every Lua and every C function counts, but not this one.
fn get_callstack_height(state: &mut LuaState) -> LuaResult<u32> {
    let height = ThreadStack::running(state).callers().len();
    state.push(Val::Num(height as f64));
    Ok(1)
}

/// `GetSourceLocation()`: the place of the function that calls it.
fn get_source_location(state: &mut LuaState) -> LuaResult<u32> {
    let stack = ThreadStack::running(state);
    let Some(place) = stack.callers().first().map(|level| stack.place(*level)) else {
        return Ok(0);
    };
    let place = create_string(state, &place);
    state.push(place);
    Ok(1)
}

/// `debugstack([thread,] [start [, count1 [, count2]]])`, or `debugstack(text, ...)`: all
/// arguments in a row in front of the usual stack.
fn debugstack(state: &mut LuaState) -> LuaResult<u32> {
    if let Some(mut text) = text_arguments(state) {
        if let Some((stack, levels)) = inspected_stack(state, None) {
            let shown = levels.get(1..).unwrap_or_default();
            text.extend(stack_text(stack, shown, FIRST_LEVELS, LAST_LEVELS).into_bytes());
        }
        let text = create_string_bytes(state, &text);
        state.push(text);
        return Ok(1);
    }
    let (thread, first) = thread_argument(state);
    let count = |index, default| number_argument(state, index).map_or(default, natural);
    // A coroutine that waits does so in `yield`, and that shows.
    let start = count(first, usize::from(thread.is_none()));
    let first_levels = count(first + 1, FIRST_LEVELS);
    let last_levels = count(first + 2, LAST_LEVELS);
    let text = inspected_stack(state, thread).map_or_else(String::new, |(stack, levels)| {
        let shown = levels.get(start..).unwrap_or_default();
        stack_text(stack, shown, first_levels, last_levels)
    });
    let text = create_string(state, &text);
    state.push(text);
    Ok(1)
}

fn stack_text(stack: ThreadStack<'_>, levels: &[Level], count1: usize, count2: usize) -> String {
    let lines = |levels: &[Level]| -> String {
        let lines = levels.iter().map(|level| stack.describe(*level) + "\n");
        lines.collect()
    };
    if levels.len() <= count1.saturating_add(count2).saturating_add(1) {
        return lines(levels);
    }
    let (first, last) = (&levels[..count1], &levels[levels.len() - count2..]);
    // No line break after the dots.
    format!("{}...{}", lines(first), lines(last))
}

/// The arguments of a call whose first one is a text that is no number.
fn text_arguments(state: &LuaState) -> Option<Vec<u8>> {
    if !matches!(stack_val(state, 1), Val::Str(_)) || number_argument(state, 1).is_some() {
        return None;
    }
    let mut text = Vec::new();
    for value in state.stack.get(state.base..state.top)? {
        match value {
            Val::Str(string) => text.extend_from_slice(state.gc.string_arena.get(*string)?.data()),
            Val::Num(_) => text.extend(value.to_string().into_bytes()),
            _ => {}
        }
    }
    Some(text)
}

/// `debuglocals([thread,] [level])`: with a coroutine it still shows the running functions.
fn debuglocals(state: &mut LuaState) -> LuaResult<u32> {
    let (_, first) = thread_argument(state);
    let level = natural(number_argument(state, first).unwrap_or(1).max(1));
    let mut text = Vec::new();
    if let Some((stack, levels)) = inspected_stack(state, None) {
        let dump = LocalsDump { state, stack };
        match levels.get(level) {
            Some(Level::Lua(frame)) => dump.lua_function(&mut text, *frame),
            Some(Level::Native(frame)) => dump.native_function(&mut text, *frame),
            Some(Level::TailCall) | None => {}
        }
    }
    text.truncate(MAX_LOCALS_BYTES);
    let text = create_string_bytes(state, &text);
    state.push(text);
    Ok(1)
}

/// The coroutine in the first argument, and the number of the argument after it.
fn thread_argument(state: &LuaState) -> (Option<GcRef<LuaThread>>, i32) {
    match stack_val(state, 1) {
        Val::Thread(thread) => (Some(thread), 2),
        _ => (None, 1),
    }
}

fn number_argument(state: &LuaState, index: i32) -> Option<i64> {
    match stack_val(state, index) {
        Val::Num(number) => Some(number as i64),
        Val::Str(text) => {
            let text = state.gc.string_arena.get(text)?;
            let number = std::str::from_utf8(text.data()).ok()?.trim().parse::<f64>();
            number.ok().map(|number| number as i64)
        }
        _ => None,
    }
}

fn natural(number: i64) -> usize {
    usize::try_from(number).unwrap_or(0)
}

/// A stack with its levels. Level 0 is the running function, or the place where the coroutine waits.
fn inspected_stack(
    state: &LuaState,
    thread: Option<GcRef<LuaThread>>,
) -> Option<(ThreadStack<'_>, Vec<Level>)> {
    let running = thread.is_none() || state.current_thread == thread;
    let stack = match thread {
        Some(thread) => ThreadStack::of_thread(state, thread)?,
        None => ThreadStack::running(state),
    };
    if !running {
        return Some((stack, stack.levels_from(stack.current)));
    }
    let mut levels = vec![Level::Native(stack.current)];
    levels.extend(stack.callers());
    Some((stack, levels))
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Place {
    /// A variable of the function.
    Function,
    /// A field of a table that is shown.
    Table,
    /// The same in a table whose contents are secret.
    SecretTable,
}

struct LocalsDump<'a> {
    state: &'a LuaState,
    stack: ThreadStack<'a>,
}

impl LocalsDump<'_> {
    /// Local variables and unnamed values, then the upvalues.
    fn lua_function(&self, text: &mut Vec<u8>, frame: usize) {
        let Some(Closure::Lua(closure)) = self.stack.closure(frame) else {
            return;
        };
        let call = &self.stack.calls[frame];
        let position = call.saved_pc.saturating_sub(1);
        let mut number = 1;
        loop {
            let slot = call.base + number - 1;
            let name = get_local_name(&closure.proto, number, position);
            if name.is_none() && slot >= self.end_of_values(frame) {
                break;
            }
            let value = self.stack.values.get(slot).copied().unwrap_or(Val::Nil);
            let name = name.unwrap_or(TEMPORARY);
            self.entry(text, name.as_bytes(), value, Place::Function);
            number += 1;
        }
        for (index, upvalue) in closure.upvalues.iter().enumerate() {
            let name = closure.proto.upvalue_names.get(index);
            let name = name.map_or("", String::as_str);
            let upvalue = self.state.gc.upvalues.get(*upvalue);
            let value = upvalue.map_or(Val::Nil, |upvalue| upvalue.get(self.stack.values));
            self.entry(text, name.as_bytes(), value, Place::Function);
        }
    }

    /// The arguments of a C function, which have no names.
    fn native_function(&self, text: &mut Vec<u8>, frame: usize) {
        if !matches!(self.stack.closure(frame), Some(Closure::Rust(_))) {
            return;
        }
        let slots = self.stack.calls[frame].base..self.end_of_values(frame);
        for value in self.stack.values.get(slots).unwrap_or_default() {
            self.entry(text, TEMPORARY.as_bytes(), *value, Place::Function);
        }
    }

    /// The end of a function's part of the stack: the next function, or the top.
    fn end_of_values(&self, frame: usize) -> usize {
        if frame == self.stack.current {
            return self.stack.top;
        }
        let next = self.stack.calls.get(frame + 1);
        next.map_or(self.stack.top, |call| call.func)
    }

    /// `name=value`. Fields of a table are indented and are not opened themselves.
    fn entry(&self, text: &mut Vec<u8>, name: &[u8], value: Val, place: Place) {
        if text.len() > MAX_LOCALS_BYTES {
            return;
        }
        let secret = self.secret_type(value, place);
        if secret.is_none() && is_skipped(value) {
            return;
        }
        if place != Place::Function {
            text.push(b' ');
        }
        text.extend_from_slice(name);
        text.push(b'=');
        match (secret, value) {
            (Some(name), _) => text.extend_from_slice(format!("<secret {name}>").as_bytes()),
            (None, Val::Table(table)) => self.table(text, table, value, place),
            (None, value) => self.simple_value(text, value),
        }
        text.push(b'\n');
    }

    /// The type of a value that the text must not show.
    fn secret_type(&self, value: Val, place: Place) -> Option<&'static str> {
        let kind = secret_payload_kind(self.state, value);
        kind.map(kind_name)
            .or_else(|| (place == Place::SecretTable).then(|| value.type_name()))
    }

    fn simple_value(&self, text: &mut Vec<u8>, value: Val) {
        match value {
            Val::Nil => text.extend_from_slice(b"nil"),
            Val::Bool(value) => text.extend_from_slice(value.to_string().as_bytes()),
            Val::Num(number) => text.extend_from_slice(number_text(number).as_bytes()),
            Val::Str(string) => {
                text.push(b'"');
                if let Some(string) = self.state.gc.string_arena.get(string) {
                    let mut lines = string.data().split(|&byte| byte == b'\n');
                    text.extend_from_slice(lines.next().unwrap_or_default());
                }
                text.push(b'"');
            }
            Val::Thread(_) => text.extend_from_slice(b"<no value>"),
            // Skipped, or written by `table`.
            Val::Function(_) | Val::Table(_) | Val::Userdata(_) | Val::LightUserdata(_) => {}
        }
    }

    /// A table with nothing to show has no braces.
    fn table(&self, text: &mut Vec<u8>, table: GcRef<Table>, value: Val, place: Place) {
        let label = self.object_label(value);
        text.extend_from_slice(label.as_deref().unwrap_or("<table>").as_bytes());
        if place != Place::Function {
            return;
        }
        let place = if is_secret_table(self.state, value) {
            Place::SecretTable
        } else {
            Place::Table
        };
        let mut fields = Vec::new();
        let mut key = Val::Nil;
        while fields.len() <= MAX_LOCALS_BYTES
            && let Some(table) = self.state.gc.tables.get(table)
            && let Ok(Some((next, value))) = table.next(key, &self.state.gc.string_arena)
        {
            self.entry(&mut fields, &self.key_text(next), value, place);
            key = next;
        }
        if !fields.is_empty() {
            text.extend_from_slice(b"{\n");
            text.append(&mut fields);
            text.push(b'}');
        }
    }

    fn key_text(&self, key: Val) -> Vec<u8> {
        match key {
            Val::Str(string) => {
                let string = self.state.gc.string_arena.get(string);
                string.map_or_else(Vec::new, |string| string.data().to_vec())
            }
            Val::Num(_) => key.to_string().into_bytes(),
            _ => Vec::new(),
        }
    }

    /// `PlayerFrame <PlayerFrame.xml:12>`; the type stands for a missing name.
    fn object_label(&self, value: Val) -> Option<String> {
        let id = extract_frame_slot_zero_id(self.state, value)?;
        let sim = borrow_state(self.state).ok()?;
        let object = sim.widgets.get(id)?;
        let name = visible_name(object).unwrap_or_else(|| visible_object_type(object));
        let place = super::source_location::creation_place(object);
        let file_start = place
            .rfind(['/', '\\'])
            .map_or(0, |separator| separator + 1);
        Some(format!("{name} <{}>", &place[file_start..]))
    }
}

fn is_skipped(value: Val) -> bool {
    matches!(
        value,
        Val::Function(_) | Val::Userdata(_) | Val::LightUserdata(_)
    )
}

/// Whole numbers with all their digits, the others with six after the point.
fn number_text(number: f64) -> String {
    /// UNKNOWN from where on the client writes another form.
    const LARGEST_WHOLE: f64 = 9_007_199_254_740_992.0;
    if number.fract() == 0.0 && number.abs() <= LARGEST_WHOLE {
        format!("{number:.0}")
    } else if number.fract() == 0.0 || !number.is_finite() {
        Val::Num(number).to_string()
    } else {
        format!("{number:.6}")
    }
}

fn kind_name(kind: SecretPayloadKind) -> &'static str {
    match kind {
        SecretPayloadKind::Nil => "nil",
        SecretPayloadKind::Boolean => "boolean",
        SecretPayloadKind::Number => "number",
        SecretPayloadKind::String => "string",
        SecretPayloadKind::Table => "table",
        SecretPayloadKind::Function => "function",
        SecretPayloadKind::Thread => "thread",
        SecretPayloadKind::Userdata | SecretPayloadKind::LightUserdata => "userdata",
    }
}
