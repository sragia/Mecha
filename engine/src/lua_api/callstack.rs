//! The call stack as a script of the client sees it: the base of `debugstack`, `debuglocals`,
//! `GetCallstackHeight`, `GetSourceLocation` and of the stack that goes with an error.
//!
//! The client's stack holds functions of scripts and C functions. Mecha writes some of those C
//! functions in Lua, and it has a few functions of its own. A script sees the first kind as C
//! functions and the second kind not at all.
//!
//! VERIFIED with error reports that a client wrote: a function has the name by which a global,
//! local, field or method call reaches it, but no name when it is an upvalue of the caller. Each
//! `hooksecurefunc` and each `HookScript` on a script that exists adds one C function.

use crate::lua_api::env_init::FORWARDER_NAME_PREFIX;
use crate::lua_api::script_helpers::{SCRIPT_RUNNER_NAME, SECURE_DELEGATE_TARGET_NAME};
use rilua::Val;
use rilua::vm::callinfo::CallInfo;
use rilua::vm::closure::Closure;
use rilua::vm::debug_info::getfuncname_raw;
use rilua::vm::gc::arena::GcRef;
use rilua::vm::proto::Proto;
use rilua::vm::state::{Gc, LuaState, LuaThread};

/// Chunk name of the functions that `hooksecurefunc` installs.
pub(crate) const SECURE_HOOK_CHUNK: &str = "@secure-hook";

/// Chunk names of the Lua code that Mecha brings along.
const HOST_CHUNKS: &[&str] = &[
    "=(string)",
    "=mecha.lua",
    "@api_surface_wrapper.lua",
    "@auto-complete-defaults",
    "@click-bindings-defaults",
    "@curve-util-bootstrap",
    "@duration-text-binding-bootstrap",
    "@frame-helper-defaults",
    "@generated-enum-seal",
    "@runtime_surface_bootstrap.lua",
    "@seconds-formatter-bootstrap",
    "@seconds-formatter-secure-factory",
    SECURE_HOOK_CHUNK,
    "@shared-bootstrap",
    "@spell-static-defaults",
    "@src/c_api/c_tts_settings.lua",
    "@store-glue-state",
];

/// Names of native closures that the client has nothing for.
const JOINING_CLOSURES: &[&str] = &[SCRIPT_RUNNER_NAME, SECURE_DELEGATE_TARGET_NAME];

/// Names of native closures that let time pass. In the client nothing of a script lies below a
/// timer, an event or OnUpdate.
const CLOCK_CLOSURES: &[&str] = &["AdvanceTime"];

/// Name of the native closure in the place of the client's C++ error handler, which calls the
/// Lua error handler on top of the failing code.
pub(crate) const ERROR_HANDLER_FRAME_NAME: &str = "C++ error handler";

/// Levels that a text shows at the start and at the end of a long stack.
pub(crate) const FIRST_LEVELS: usize = 12;
pub(crate) const LAST_LEVELS: usize = 10;

pub(crate) fn is_host_chunk(source: &str) -> bool {
    // Nearly every chunk is a file below "@Interface".
    if source.as_bytes().get(1) == Some(&b'I') {
        return false;
    }
    HOST_CHUNKS.contains(&source) || is_generated_xml_code(source)
}

/// Whether a function takes the place of a native one: Lua code of Mecha, by its source, or the
/// native closure in front of such code, by its name.
pub(crate) fn stands_in_for_native(name: &str) -> bool {
    is_host_chunk(name) || name.starts_with(FORWARDER_NAME_PREFIX)
}

/// Whether Lua code of Mecha calls the running native function.
pub(crate) fn is_called_by_host(state: &LuaState) -> bool {
    let stack = ThreadStack::running(state);
    let caller = stack.current.checked_sub(1);
    let caller = caller.and_then(|frame| stack.closure(frame));
    let caller = caller.and_then(Closure::as_lua);
    caller.is_some_and(|caller| is_host_chunk(&caller.proto.source))
}

/// Code that Mecha makes for the elements of XML files. On the older clients it also holds the
/// scripts of these files.
fn is_generated_xml_code(source: &str) -> bool {
    source.starts_with("@generated/") && crate::loader::helpers::uses_native_xml_wrapper_text()
}

/// One line of `debugstack`. The number is the function's place in the call stack of the VM.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Level {
    Lua(usize),
    Native(usize),
    /// A function that ended with `return other()`.
    TailCall,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum FrameKind {
    Script,
    /// Lua code of Mecha in the place of a C function.
    HostLua,
    Native,
    ErrorHandler,
    Joining,
    Clock,
}

/// The stack of one thread.
#[derive(Clone, Copy)]
pub(crate) struct ThreadStack<'a> {
    pub(crate) values: &'a [Val],
    pub(crate) calls: &'a [CallInfo],
    /// The place of the innermost call.
    pub(crate) current: usize,
    /// The first unused value slot.
    pub(crate) top: usize,
    gc: &'a Gc,
}

impl<'a> ThreadStack<'a> {
    pub(crate) fn running(state: &'a LuaState) -> Self {
        Self {
            values: &state.stack,
            calls: &state.call_stack,
            current: state.ci,
            top: state.top,
            gc: &state.gc,
        }
    }

    /// The stack of a coroutine. `None` for one that waits for a coroutine it has resumed.
    pub(crate) fn of_thread(state: &'a LuaState, thread: GcRef<LuaThread>) -> Option<Self> {
        if state.current_thread == Some(thread) {
            return Some(Self::running(state));
        }
        let thread = state.gc.threads.get(thread)?;
        (thread.ci < thread.call_stack.len()).then_some(Self {
            values: &thread.stack,
            calls: &thread.call_stack,
            current: thread.ci,
            top: thread.top,
            gc: &state.gc,
        })
    }

    pub(crate) fn closure(self, frame: usize) -> Option<&'a Closure> {
        let slot = self.calls.get(frame)?.func;
        let Val::Function(function) = self.values.get(slot).copied()? else {
            return None;
        };
        self.gc.closures.get(function)
    }

    fn proto(self, frame: usize) -> Option<&'a Proto> {
        self.closure(frame)
            .and_then(Closure::as_lua)
            .map(|closure| &*closure.proto)
    }

    fn kind(self, frame: usize) -> FrameKind {
        match self.closure(frame) {
            Some(Closure::Lua(closure)) if closure.proto.source == SECURE_HOOK_CHUNK => {
                FrameKind::Native
            }
            Some(Closure::Lua(closure)) if is_host_chunk(&closure.proto.source) => {
                FrameKind::HostLua
            }
            Some(Closure::Lua(_)) => FrameKind::Script,
            Some(Closure::Rust(closure)) if closure.name == ERROR_HANDLER_FRAME_NAME => {
                FrameKind::ErrorHandler
            }
            Some(Closure::Rust(closure)) if JOINING_CLOSURES.contains(&closure.name.as_str()) => {
                FrameKind::Joining
            }
            Some(Closure::Rust(closure)) if CLOCK_CLOSURES.contains(&closure.name.as_str()) => {
                FrameKind::Clock
            }
            _ => FrameKind::Native,
        }
    }

    /// The caller of a function. Place 0 belongs to the engine, which calls the function at 1.
    fn caller_kind(self, frame: usize) -> Option<FrameKind> {
        (frame > 1).then(|| self.kind(frame - 1))
    }

    /// The levels from the function at `frame` outwards, the innermost first.
    pub(crate) fn levels_from(self, frame: usize) -> Vec<Level> {
        let mut levels = Vec::new();
        for frame in (1..=frame).rev() {
            let caller = self.caller_kind(frame);
            match self.kind(frame) {
                FrameKind::Script => {
                    levels.push(Level::Lua(frame));
                    let tail_calls = self.calls[frame].tail_calls.max(0) as usize;
                    levels.extend(std::iter::repeat_n(Level::TailCall, tail_calls));
                }
                // Below a native function it belongs to that function.
                FrameKind::HostLua if caller == Some(FrameKind::Script) => {
                    levels.push(Level::Native(frame));
                }
                FrameKind::Native if caller != Some(FrameKind::HostLua) => {
                    levels.push(Level::Native(frame));
                }
                FrameKind::ErrorHandler => levels.push(Level::Native(frame)),
                FrameKind::Clock => break,
                FrameKind::HostLua | FrameKind::Native | FrameKind::Joining => {}
            }
        }
        levels
    }

    /// The levels of the functions around the running native function.
    pub(crate) fn callers(self) -> Vec<Level> {
        self.levels_from(self.current.saturating_sub(1))
    }

    /// The name of a function in the lines of `debugstack`.
    fn name(self, frame: usize) -> Option<String> {
        let (kind, name) = self.name_in_caller(frame)?;
        (kind != "upvalue").then_some(name)
    }

    /// What a script called the function by: the kind of the variable, and its name.
    pub(crate) fn name_in_caller(self, frame: usize) -> Option<(&'static str, String)> {
        if self.caller_kind(frame) != Some(FrameKind::Script)
            || self.kind(frame) == FrameKind::ErrorHandler
        {
            return None;
        }
        getfuncname_raw(
            self.calls,
            self.values,
            self.gc,
            frame,
            &self.gc.string_arena,
        )
    }

    /// The line that a Lua function is at.
    pub(crate) fn line(self, frame: usize) -> i64 {
        let Some(proto) = self.proto(frame) else {
            return -1;
        };
        let position = self.calls[frame].saved_pc.saturating_sub(1);
        let line = proto.line_info.get(position).or(proto.line_info.first());
        line.map_or(-1, |line| i64::from(*line))
    }

    /// The chunk name as it was given, and the line: `@Interface/AddOns/X/y.lua:12`.
    pub(crate) fn place(self, level: Level) -> String {
        let native = "=[C]:-1".to_owned();
        let Level::Lua(frame) = level else {
            return native;
        };
        self.proto(frame).map_or(native, |proto| {
            format!("{}:{}", proto.source, self.line(frame))
        })
    }

    /// The line of `debugstack` for a level, without the line break.
    pub(crate) fn describe(self, level: Level) -> String {
        match level {
            Level::TailCall => "[tail call]: ?".to_owned(),
            Level::Lua(frame) => self.describe_lua(frame),
            Level::Native(frame) => self.name(frame).map_or_else(
                || "[C]: ?".to_owned(),
                |name| format!("[C]: in function '{name}'"),
            ),
        }
    }

    fn describe_lua(self, frame: usize) -> String {
        let Some(proto) = self.proto(frame) else {
            return String::new();
        };
        let source = proto.source.strip_prefix('@').unwrap_or(&proto.source);
        let line = match self.line(frame) {
            line if line > 0 => format!("{line}:"),
            _ => String::new(),
        };
        let function = if let Some(name) = self.name(frame) {
            format!("in function '{name}'")
        } else if proto.line_defined == 0 {
            "in main chunk".to_owned()
        } else {
            format!(
                "in function <{}:{}>",
                proto.short_source, proto.line_defined
            )
        };
        format!("[{source}]:{line} {function}")
    }
}

/// The number of levels on the stack while an error of the running function is on its way.
/// MEASURED (12.2.0.71601, `delivered.*`): from the script on, without the `error` that it called.
/// Error reports of players of the released clients begin with the script for other C functions as well.
pub(crate) fn error_height(state: &LuaState) -> usize {
    let levels = ThreadStack::running(state).levels_from(state.ci);
    let inner = levels
        .iter()
        .take_while(|level| matches!(level, Level::Native(_)));
    levels.len() - inner.count()
}

/// The visible stack from the running function outwards, one line a level. A long stack loses
/// the levels in its middle.
pub(crate) fn describe_running_stack(state: &LuaState) -> Vec<String> {
    let stack = ThreadStack::running(state);
    describe_levels(stack, &stack.levels_from(state.ci))
}

/// The visible stack from the innermost call of a native function outwards.
pub(crate) fn describe_stack_from(state: &LuaState, native: &str) -> Vec<String> {
    let stack = ThreadStack::running(state);
    let mut frames = (1..=state.ci).rev();
    let frame = frames.find(|frame| {
        matches!(stack.closure(*frame), Some(Closure::Rust(closure)) if closure.name == native)
    });
    frame.map_or_else(Vec::new, |frame| {
        describe_levels(stack, &stack.levels_from(frame))
    })
}

/// The same around the running native function.
pub(crate) fn describe_callers(state: &LuaState) -> Vec<String> {
    let stack = ThreadStack::running(state);
    describe_levels(stack, &stack.callers())
}

fn describe_levels(stack: ThreadStack<'_>, levels: &[Level]) -> Vec<String> {
    let describe = |levels: &[Level]| -> Vec<String> {
        let levels = levels.iter();
        levels.map(|level| stack.describe(*level)).collect()
    };
    if levels.len() <= FIRST_LEVELS + LAST_LEVELS + 1 {
        return describe(levels);
    }
    let mut lines = describe(&levels[..FIRST_LEVELS]);
    lines.push("...".to_owned());
    lines.extend(describe(&levels[levels.len() - LAST_LEVELS..]));
    lines
}

#[cfg(test)]
mod tests {
    use super::is_host_chunk;
    use crate::lua_api::WowLuaEnv;
    use rilua::LuaApiMut;

    /// Every chunk that a fresh environment has run is Mecha's own.
    #[test]
    fn knows_the_chunks_of_a_fresh_environment() {
        let env = WowLuaEnv::new().expect("Lua environment");
        let mut lua = env.rilua_mut();
        let closures = &lua.state_mut().gc.closures;
        let sources = closures
            .iter()
            .filter_map(|(_, closure, _)| closure.as_lua());
        let mut unknown: Vec<_> = sources
            .map(|closure| closure.proto.source.clone())
            .filter(|source| !is_host_chunk(source))
            .collect();
        unknown.sort();
        unknown.dedup();
        assert_eq!(unknown, Vec::<String>::new());
    }

    #[test]
    fn files_and_loaded_text_belong_to_scripts() {
        for source in ["@Interface/AddOns/X/x.lua", "return 1", "=lua", "@mine.lua"] {
            assert!(!is_host_chunk(source), "{source}");
        }
        assert!(!is_host_chunk("*UnknownFile:25_OnLoad"));
    }
}
