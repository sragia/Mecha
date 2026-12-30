//! `debugstack` and `debuglocals`. The client tests of wowless (`data/test/debugstack.lua`,
//! `data/test/debuglocals.lua`) and error reports of the client show the formats.
#![cfg(any(feature = "client-retail", feature = "client-wowforever"))]

use wow_ui_sim::lua_api::WowLuaEnv;

/// Run `code`, whose first line of text is line 1, as a file of an addon.
fn run(code: &str) -> WowLuaEnv {
    let env = WowLuaEnv::new().expect("Lua environment");
    env.exec_named(code.trim_start(), "@Interface/AddOns/Probe/probe.lua")
        .expect("probe");
    env
}

/// The text that a probe has left in the global `Shown`.
fn shown(code: &str) -> String {
    run(code).eval("return Shown").expect("text of the probe")
}

#[test]
fn a_stack_shows_chunk_names_in_full() {
    run(r#"
local function stack_in(chunk_name)
    local chunk = loadstring([[
local function probe()
    local stack = debugstack(1, 1, 0)
    return stack
end
local stack = probe()
return stack]], chunk_name)
    local stack = chunk()
    return stack
end
local long = "Interface/AddOns/" .. ("Long"):rep(15) .. "/Bar.lua"
for chunk_name, shown in pairs({
    ["@Interface/AddOns/Foo/Bar.lua"] = "Interface/AddOns/Foo/Bar.lua",
    ["@Interface\\AddOns\\Foo\\Bar.lua"] = "Interface\\AddOns\\Foo\\Bar.lua",
    ["@" .. long] = long,
    ["=Custom"] = "=Custom",
    ["Custom"] = "Custom",
}) do
    local stack = stack_in(chunk_name)
    assert(stack == "[" .. shown .. "]:2: in function 'probe'\n...", stack)
end
"#);
}

#[test]
fn a_stack_leaves_out_levels_only_when_it_saves_a_line() {
    let env = run(r#"
local function stack_of(depth)
    local stack
    if depth > 1 then stack = stack_of(depth - 1) else stack = debugstack(1, 1, 1) end
    return stack
end
Three = stack_of(2)
Four = stack_of(3)
"#);
    let (three, four): (String, String) = env.eval("return Three, Four").unwrap();
    assert_eq!(three.lines().count(), 3, "{three}");
    assert!(!three.contains("..."), "{three}");
    assert_eq!(
        four,
        "[Interface/AddOns/Probe/probe.lua]:3: \
         in function <Interface/AddOns/Probe/probe.lua:1>\n\
         ...[Interface/AddOns/Probe/probe.lua]:7: in main chunk\n"
    );
}

#[test]
fn a_function_called_from_c_has_no_name() {
    let stack = shown(
        r#"
local _, stack = pcall(function() local stack = debugstack() return stack end)
Shown = stack
"#,
    );
    assert_eq!(
        stack,
        "[Interface/AddOns/Probe/probe.lua]:1: in function <Interface/AddOns/Probe/probe.lua:1>\n\
         [C]: in function 'pcall'\n\
         [Interface/AddOns/Probe/probe.lua]:1: in main chunk\n"
    );
}

/// The client names a function by a local, a global or a field, but not by an upvalue.
#[test]
fn an_upvalue_gives_a_function_no_name() {
    let stack = shown(
        r#"
local function probe() Shown = debugstack() end
local function caller() probe() end
caller()
"#,
    );
    assert_eq!(
        stack,
        "[Interface/AddOns/Probe/probe.lua]:1: in function <Interface/AddOns/Probe/probe.lua:1>\n\
         [Interface/AddOns/Probe/probe.lua]:2: in function 'caller'\n\
         [Interface/AddOns/Probe/probe.lua]:3: in main chunk\n"
    );
}

/// `hooksecurefunc` puts a C function around the function, once for each hook. Unlike a Lua
/// function, it does not take the place of its caller in a tail call.
#[test]
fn every_hook_of_a_function_is_a_c_function() {
    let env = run(r#"
local object = { Refresh = function() Original = debugstack() end }
hooksecurefunc(object, "Refresh", function() First = debugstack() end)
hooksecurefunc(object, "Refresh", function() Second = debugstack() end)
local function refresh() return object:Refresh() end
refresh()
"#);
    let stacks: (String, String, String) = env.eval("return Original, First, Second").unwrap();
    let inner_hook = "[C]: ?\n";
    for (stack, line, inner_hook) in [
        (stacks.0, 1, inner_hook),
        (stacks.1, 2, inner_hook),
        (stacks.2, 3, ""),
    ] {
        assert_eq!(
            stack,
            format!(
                "[Interface/AddOns/Probe/probe.lua]:{line}: \
                 in function <Interface/AddOns/Probe/probe.lua:{line}>\n\
                 {inner_hook}[C]: in function 'Refresh'\n\
                 [Interface/AddOns/Probe/probe.lua]:4: in function 'refresh'\n\
                 [Interface/AddOns/Probe/probe.lua]:5: in main chunk\n"
            )
        );
    }
}

/// `HookScript` on a script that exists makes a C function of the two.
#[test]
fn a_script_handler_stands_above_the_method_that_ran_it() {
    let stack = shown(
        r#"
local frame = CreateFrame("Frame")
frame:Hide()
frame:SetScript("OnShow", function() end)
frame:HookScript("OnShow", function() Shown = debugstack() end)
frame:Show()
"#,
    );
    assert_eq!(
        stack,
        "[Interface/AddOns/Probe/probe.lua]:4: in function <Interface/AddOns/Probe/probe.lua:4>\n\
         [C]: ?\n\
         [C]: in function 'Show'\n\
         [Interface/AddOns/Probe/probe.lua]:5: in main chunk\n"
    );
}

#[test]
fn a_waiting_coroutine_can_be_inspected() {
    let env = run(r#"
local thread = coroutine.create(function() local inside = 7 coroutine.yield() return inside end)
coroutine.resume(thread)
Stack, Locals = debugstack(thread), debuglocals(thread)
"#);
    let (stack, locals): (String, String) = env.eval("return Stack, Locals").unwrap();
    assert!(
        stack.starts_with(
            "[C]: in function 'yield'\n[Interface/AddOns/Probe/probe.lua]:1: in function <"
        ),
        "{stack}"
    );
    // It still shows the function that asks.
    assert!(!locals.contains("inside"), "{locals}");
}

#[test]
fn local_variables_come_before_upvalues() {
    let locals = shown(
        r#"
local upvalue = "closed-over"
local function inner(argOne, argTwo)
    local n = 42
    local s = upvalue .. "-value"
    local b = true
    local t = { 1, 2, { 3 }, x = 0.25 }
    local function nested() end
    local dump = debuglocals()
    return dump
end
Shown = inner("one", nil)
"#,
    );
    assert_eq!(
        locals,
        "argOne=\"one\"\nargTwo=nil\nn=42\ns=\"closed-over-value\"\nb=true\n\
         t=<table>{\n 1=1\n 2=2\n 3=<table>\n x=0.250000\n}\n\
         upvalue=\"closed-over\"\n"
    );
}

#[test]
fn functions_and_userdata_do_not_show() {
    let locals = shown(
        r#"
local function inner(callback, proxy, count)
    local dump = debuglocals(1)
    return dump
end
Shown = inner(print, newproxy(), 3)
"#,
    );
    assert_eq!(locals, "count=3\n");
}

#[test]
fn a_frame_shows_its_name_or_type_and_where_it_was_created() {
    let locals = shown(
        r#"
local named = CreateFrame("Button", "ProbeButton")
local unnamed = CreateFrame("Frame")
local function inner(first, second)
    local dump = debuglocals(1, true)
    return dump
end
named.size, unnamed.size = nil, 12
Shown = inner(named, unnamed)
"#,
    );
    assert!(
        locals.starts_with("first=ProbeButton <probe.lua:1>"),
        "{locals}"
    );
    assert!(
        locals.contains("\nsecond=Frame <probe.lua:2>{\n size=12\n}\n"),
        "{locals}"
    );
}

#[cfg(feature = "retail-12-1-0")]
#[test]
fn a_secret_shows_only_its_type() {
    let locals = shown(
        r#"
local function inner(health, name)
    local dump = debuglocals()
    return dump
end
Shown = inner(secretwrap(100), secretwrap("Thrall"))
"#,
    );
    assert_eq!(locals, "health=<secret number>\nname=<secret string>\n");
}

#[test]
fn the_text_of_local_variables_is_cut() {
    let length: i32 = run(r#"
local function inner(text)
    local dump = debuglocals()
    return dump
end
Shown = inner(("x"):rep(5000))
"#)
    .eval("return #Shown")
    .unwrap();
    assert_eq!(length, 4095);
}
