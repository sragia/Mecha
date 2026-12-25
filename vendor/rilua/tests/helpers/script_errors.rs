//! What scripts and their host learn about calls that failed.

use std::cell::RefCell;

use rilua::vm::state::LuaState;
use rilua::{Lua, LuaApiMut, LuaError, LuaResult};

#[test]
fn call_errors_name_no_variable_by_default() -> LuaResult<()> {
    let mut lua = Lua::new()?;
    lua.exec(
        r#"
        local missing
        local object = { number = 5 }
        local calls = {
            function() missing() end,
            function() object.missing() end,
            function() object:missing() end,
            function() Missing() end,
            function() local missing; missing() end,
        }
        for index, call in ipairs(calls) do
            local _, message = pcall(call)
            assert(message:find(": attempt to call a nil value", 1, true), index .. " " .. message)
        end
        local _, message = pcall(function() object.number() end)
        assert(message:find(": attempt to call a number value", 1, true), message)
        local _, message = pcall(function() return missing.field end)
        assert(message:find("attempt to index upvalue 'missing'", 1, true), message)
        "#,
    )
}

#[test]
fn a_tail_call_out_of_a_host_chunk_leaves_no_trace() -> LuaResult<()> {
    let mut lua = Lua::new()?;
    lua.state_mut().host_chunk = Some(|name| name == "=host");
    lua.exec_bytes(b"function host_tail(f) return f() end", "=host")?;
    lua.exec(
        r#"
        local function script_tail(f) return f() end
        local function trace() return (debug.traceback()) end
        assert(script_tail(trace):find("tail call", 1, true))
        assert(not host_tail(trace):find("tail call", 1, true))
        "#,
    )
}

#[test]
fn a_tail_call_into_a_host_chunk_keeps_the_caller() -> LuaResult<()> {
    let mut lua = Lua::new()?;
    lua.state_mut().host_chunk = Some(|name| name == "=host");
    lua.exec_bytes(b"function host(f, ...) return f(...) end", "=host")?;
    lua.exec(
        r##"
        local function caller(...) return host(...) end
        local trace = caller(debug.traceback)
        assert(trace:find("in function 'caller'", 1, true), trace)
        assert(not trace:find("tail call", 1, true), trace)
        local function count(...) return select("#", ...) end
        assert(count(caller(function(...) return ... end, 1, nil, nil)) == 3)
        assert(count(caller(function() end)) == 0)
        "##,
    )
}

thread_local! {
    static REPORTS: RefCell<Vec<(String, usize)>> = const { RefCell::new(Vec::new()) };
}

fn report(state: &mut LuaState, error: &LuaError) {
    REPORTS.with_borrow_mut(|reports| reports.push((error.to_string(), state.ci)));
}

#[test]
fn an_error_in_a_range_callback_is_reported_with_its_frames() -> LuaResult<()> {
    let mut lua = Lua::new()?;
    lua.state_mut().on_contained_error = Some(report);
    lua.exec(
        r#"
        local visited = 0
        secureexecuterange({ "a", "b", "c" }, function(index)
            visited = visited + 1
            local function fail() local x = nil; x.field = index end
            if index ~= 2 then fail() end
        end)
        assert(visited == 3)
        "#,
    )?;
    let reports = REPORTS.take();
    assert_eq!(reports.len(), 2);
    for (message, depth) in reports {
        assert!(message.contains("attempt to index local 'x'"), "{message}");
        // The main chunk, secureexecuterange, the callback and `fail`.
        assert_eq!(depth, 4);
    }
    Ok(())
}
