//! `LuaState::strict_taint`, and secrets as ordinary operands of secure code.

use rilua::{Lua, LuaApi, LuaApiMut};

fn run(strict: bool, code: &str) {
    let mut lua = Lua::new().unwrap();
    rilua::table_security::register_table_security(&mut lua).unwrap();
    lua.state_mut().strict_taint = strict;
    lua.state_mut().taint_outlives_calls = strict;
    lua.exec("debug.settaintmode(true)").unwrap();
    lua.exec("function addon(fn) debug.setobjecttaint(fn, 'Addon'); return fn end")
        .unwrap();
    lua.exec(code).unwrap();
}

#[test]
fn an_upvalue_keeps_the_taint_of_its_last_writer() {
    const CODE: &str = r"
        local v = 1
        local function set(n) v = n end
        local function get() local _ = v; return issecure() end
        assert(securecall(get))
        pcall(addon(function() v = 2 end))
        TAINTED = not securecall(get)
        securecall(set, 3)
        pcall(addon(function() set(4) end))
        SETTER = not securecall(get)
        securecall(set, 3)
        assert(securecall(get), 'secure code replaced the value')
    ";
    run(
        true,
        &format!("local function f() {CODE} assert(TAINTED and SETTER) end f()"),
    );
    run(
        false,
        &format!("local function f() {CODE} assert(not TAINTED and not SETTER) end f()"),
    );
}

#[test]
fn execution_stays_tainted_after_an_addon_function_returns_to_lua() {
    run(
        true,
        r"
        local function direct() addon(function() end)(); return issecure() end
        local function behind_barrier() securecall(addon(function() end)); return issecure() end
        local _, a = pcall(direct)
        local _, b = pcall(behind_barrier)
        assert(a == false and b == true and issecure())
    ",
    );
}

#[test]
fn a_coroutine_starts_with_the_taint_of_its_creator() {
    run(
        true,
        r"
        local function probe() return issecure() end
        local _, secure = coroutine.resume(coroutine.create(probe))
        assert(secure)
        pcall(addon(function()
            _, created = coroutine.resume(coroutine.create(probe))
            wrapped = coroutine.wrap(probe)()
        end))
        assert(rawget(_G, 'created') == false and rawget(_G, 'wrapped') == false)
    ",
    );
}

#[test]
fn library_writes_and_ranges_carry_slot_taint() {
    run(
        true,
        r"
        local t = {1}
        pcall(addon(function() table.insert(t, 2) end))
        local seen = {}
        secureexecuterange(t, function(k) rawset(seen, k, issecure()) end)
        assert(rawequal(rawget(seen, 1), true) and rawequal(rawget(seen, 2), false))
    ",
    );
}

#[test]
fn issecurevariable_reports_the_table_that_supplies_the_field() {
    run(
        true,
        r"
        local base = {clean = 1}
        pcall(addon(function() base.dirty = 1 end))
        local t = setmetatable({}, {__index = base})
        assert(issecurevariable(t, 'clean') and issecurevariable(t, 'missing'))
        local secure, source = issecurevariable(t, 'dirty')
        assert(secure == false and source == 'Addon')
    ",
    );
}

#[test]
fn secure_code_calls_indexes_and_keys_with_secrets() {
    run(
        true,
        r"
        assert(secretwrap(function(a) return a + 1 end)(1) == 2)
        assert(rawequal(secretwrap('abc').upper, string.upper))
        local t = {a = 1}
        assert(t[secretwrap('a')] == 1)
        t[secretwrap('b')] = 2
        assert(issecretvalue(t.a) and secretunwrap(t.b) == 2)
        local ok = pcall(addon(function() return t.a end))
        assert(not ok, 'a table with a secret key is closed to addon code')
        assert(issecretvalue(table.concat({'a', secretwrap('b')}, ',')))
    ",
    );
}

#[test]
fn an_index_handler_receives_the_secret_key_itself() {
    run(
        true,
        r"
        local seen
        local proxy = setmetatable({}, {__index = function(_, key) seen = issecretvalue(key) end})
        local _ = proxy[secretwrap('a')]
        assert(seen == true)
    ",
    );
}
