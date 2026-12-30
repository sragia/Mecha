//! The way of a script error to the error handler. As in the client, the handler gets the message
//! alone and runs on top of the functions that failed, where it finds the stack and the local
//! variables itself. The code that ran the script does not notice the error.
#![cfg(any(feature = "client-retail", feature = "client-wowforever"))]

use wow_ui_sim::loader::load_addon;
use wow_ui_sim::lua_api::WowLuaEnv;

const PROBE: &str = "@Interface/AddOns/Probe/probe.lua";

/// Collects the data that `HandleLuaError` in `Blizzard_ScriptErrors.lua` collects.
const COLLECT_REPORTS: &str = r#"
Reports = {}
seterrorhandler(function(message)
    local level = GetCallstackHeight() - (GetErrorCallstackHeight() - 1)
    Reports[#Reports + 1] = {
        message = message,
        stack = debugstack(level),
        locals = debuglocals(level, true),
    }
end)
"#;

fn env_with_handler() -> WowLuaEnv {
    let env = WowLuaEnv::new().expect("Lua environment");
    env.exec(COLLECT_REPORTS).expect("error handler");
    env
}

/// Run `code`, whose first line of text is line 1, as a file of an addon.
fn run(env: &WowLuaEnv, code: &str) {
    env.exec_named(code.trim_start(), PROBE).expect("probe");
}

/// The message, the stack and the local variables of each report.
fn reports(env: &WowLuaEnv) -> Vec<(String, String, String)> {
    let count: i32 = env.eval("return #Reports").expect("number of reports");
    let read = |index: i32| {
        env.eval(&format!(
            "local report = Reports[{index}] return report.message, report.stack, report.locals"
        ))
        .expect("report")
    };
    (1..=count).map(read).collect()
}

fn logged(env: &WowLuaEnv) -> Vec<String> {
    env.state().borrow().lua_errors.clone()
}

#[test]
fn the_handler_finds_the_functions_that_failed_and_their_variables() {
    let env = env_with_handler();
    run(
        &env,
        r#"
local function add(amount)
    local half = amount / 2
    return half + missing.field
end
local frame = CreateFrame("Frame")
frame:Hide()
frame:SetScript("OnShow", function()
    local sum = add(9)
    return sum
end)
frame:Show()
"#,
    );
    let reports = reports(&env);
    assert_eq!(reports.len(), 1, "{reports:?}");
    let (message, stack, locals) = &reports[0];
    assert_eq!(
        message,
        "Interface/AddOns/Probe/probe.lua:3: attempt to index global 'missing' (a nil value)"
    );
    let functions = "[Interface/AddOns/Probe/probe.lua]:3: \
         in function <Interface/AddOns/Probe/probe.lua:1>\n\
         [Interface/AddOns/Probe/probe.lua]:8: in function <Interface/AddOns/Probe/probe.lua:7>\n\
         [C]: in function 'Show'\n\
         [Interface/AddOns/Probe/probe.lua]:11: in main chunk\n";
    assert_eq!(stack, functions);
    // How many temporary values there are depends on the VM.
    let last = "(*temporary)=\"attempt to index global 'missing' (a nil value)\"\n";
    assert!(
        locals.starts_with("amount=9\nhalf=4.500000\n(*temporary)=nil\n"),
        "{locals}"
    );
    assert!(locals.ends_with(last), "{locals}");

    let expected = format!("{message}\nstack traceback:\n\t{}", functions.trim_end());
    let expected = expected.replace("\n[", "\n\t[");
    assert_eq!(logged(&env), [expected], "the log shows the functions too");
}

/// Each function runs `fail` in another way.
const WAYS_TO_FAIL: &str = r##"
local function fail() error("boom", 1) end
local ways = {}
function ways.securecall() assert(select("#", securecall(fail)) == 0) end
function ways.securecallfunction() assert(securecallfunction(fail) == nil) end
function ways.securecallmethod() securecallmethod({ run = fail }, "run") end
function ways.hooksecurefunc()
    local object = { run = function(self, value) return value, nil, 3 end }
    hooksecurefunc(object, "run", fail)
    local first, second, third = object:run(1)
    assert(first == 1 and second == nil and third == 3)
end
function ways.OnEvent()
    local frame = CreateFrame("Frame")
    frame:RegisterEvent("PLAYER_FLAGS_CHANGED")
    frame:SetScript("OnEvent", fail)
    FireEvent("PLAYER_FLAGS_CHANGED")
end
function ways.OnShow()
    local frame = CreateFrame("Frame")
    frame:Hide()
    frame:SetScript("OnShow", fail)
    frame:Show()
    assert(frame:IsShown())
end
function ways.HookScript()
    local frame = CreateFrame("Frame")
    frame:HookScript("OnHide", fail)
    frame:Hide()
end
function ways.OnAttributeChanged()
    local frame = CreateFrame("Frame")
    frame:SetScript("OnAttributeChanged", fail)
    frame:SetAttribute("key", 1)
    assert(frame:GetAttribute("key") == 1)
end
function ways.OnClick()
    local button = CreateFrame("Button")
    button:SetScript("OnClick", fail)
    button:Click()
end
function ways.OnValueChanged()
    local slider = CreateFrame("Slider")
    slider:SetMinMaxValues(0, 10)
    slider:SetScript("OnValueChanged", fail)
    slider:SetValue(5)
    assert(slider:GetValue() == 5)
end
function ways.OnPlay()
    local group = CreateFrame("Frame"):CreateAnimationGroup()
    group:CreateAnimation("Alpha"):SetDuration(1)
    group:SetScript("OnPlay", fail)
    group:Play()
end
function ways.OnTooltipCleared()
    local tooltip = CreateFrame("GameTooltip", "ProbeTooltip")
    tooltip:SetOwner(UIParent, "ANCHOR_NONE")
    tooltip:AddLine("text")
    tooltip:SetScript("OnTooltipCleared", fail)
    tooltip:ClearLines()
end

local message = "Interface/AddOns/Probe/probe.lua:1: boom"
local functions = "^%[C%]: in function 'error'\n%[Interface/AddOns/Probe/probe%.lua%]:1: in function "
for name, way in pairs(ways) do
    Reports = {}
    way()
    assert(#Reports == 1, name .. " gave " .. #Reports .. " reports")
    local report = Reports[1]
    assert(report.message == message, name .. " reports " .. tostring(report.message))
    assert(report.stack:find(functions), name .. " has the stack " .. report.stack)
    assert(report.locals == '(*temporary)="boom"\n', name .. ": " .. report.locals)
end
"##;

#[test]
fn an_error_is_reported_once_however_the_script_was_run() {
    let env = env_with_handler();
    run(&env, WAYS_TO_FAIL);
}

/// The log shows the functions that failed. The scripts get a message in the next frame, and it
/// has the stack without these functions (`tests/security_api.rs`).
#[test]
fn a_failed_callback_of_secureexecuterange_is_in_the_log_and_not_in_the_handler() {
    let env = env_with_handler();
    run(
        &env,
        r#"
local function fail() error("boom", 1) end
secureexecuterange({ "one", "two" }, fail)
"#,
    );
    assert!(reports(&env).is_empty());
    let state = env.state().borrow();
    let errors = state.console_output.iter();
    let errors: Vec<_> = errors.filter(|line| line.contains("boom")).collect();
    let expected = "Lua error: Interface/AddOns/Probe/probe.lua:1: boom\nstack traceback:\n\
         \t[C]: in function 'error'\n\
         \t[Interface/AddOns/Probe/probe.lua]:1: in function <Interface/AddOns/Probe/probe.lua:1>\n\
         \t[C]: in function 'secureexecuterange'\n\
         \t[Interface/AddOns/Probe/probe.lua]:2: in main chunk";
    assert_eq!(errors, [expected], "one line for both");
}

#[test]
fn timers_and_updates_report_their_errors() {
    let env = env_with_handler();
    run(
        &env,
        r#"
C_Timer.After(0, function() error("timer", 0) end)
local frame = CreateFrame("Frame")
frame:SetScript("OnUpdate", function(self)
    self:SetScript("OnUpdate", nil)
    error("update", 0)
end)
"#,
    );
    env.process_timers().expect("timers");
    env.fire_on_update(0.016).expect("update");
    let reports = reports(&env);
    let messages: Vec<_> = reports.iter().map(|report| report.0.as_str()).collect();
    assert_eq!(messages, ["timer", "update"]);
    // MEASURED (12.2.0.71601, delivered.*): the handler's level is the script, not its `error`.
    for (_, stack, _) in &reports {
        assert_eq!(stack.lines().count(), 1, "{stack}");
        assert!(
            stack.starts_with("[Interface/AddOns/Probe/probe.lua]:"),
            "{stack}"
        );
    }
}

/// The handler can run scripts itself, and it can fail.
#[test]
fn an_error_inside_the_handler_does_not_call_it_again() {
    let env = WowLuaEnv::new().expect("Lua environment");
    run(
        &env,
        r#"
Calls = 0
seterrorhandler(function()
    Calls = Calls + 1
    securecallfunction(error, "inside", 0)
    error("handler", 0)
end)
securecallfunction(error, "first", 0)
securecallfunction(error, "second", 0)
"#,
    );
    assert_eq!(env.eval::<i32>("return Calls").unwrap(), 2);
    let logged = logged(&env);
    let messages: Vec<_> = logged
        .iter()
        .filter_map(|text| text.lines().next())
        .collect();
    assert_eq!(
        messages,
        ["inside", "handler", "first", "inside", "handler", "second"]
    );
}

#[test]
fn endless_recursion_ends_with_one_report() {
    let env = env_with_handler();
    run(
        &env,
        r#"
local function deep(n) return 1 + deep(n + 1) end
securecallfunction(deep, 1)

local frame = CreateFrame("Frame")
frame:SetScript("OnAttributeChanged", function(self, name, value) self:SetAttribute(name, value + 1) end)
frame:SetAttribute("depth", 1)
"#,
    );
    let reports = reports(&env);
    assert_eq!(reports.len(), 2, "{reports:?}");
    for (message, stack, _) in &reports {
        assert!(message.contains("stack overflow"), "{message}");
        assert!(stack.contains("\n..."), "{stack}");
    }
}

/// `xpcall` calls its handler in the same place, but it is no report.
#[test]
fn a_handler_of_xpcall_finds_the_functions_that_failed() {
    let env = env_with_handler();
    run(
        &env,
        r#"
local function fail(value) error("boom " .. value) end
local stack
local ok, result, more = xpcall(fail, function(message)
    stack = debugstack(2)
    return message .. "!", "dropped"
end, 7)
assert(not ok and more == nil)
assert(result == "Interface/AddOns/Probe/probe.lua:1: boom 7!", result)
assert(stack:find("^%[C%]: in function 'error'\n%[Interface/AddOns/Probe/probe%.lua%]:1: in function <"), stack)
assert(#Reports == 0)
"#,
    );
    assert_eq!(logged(&env), Vec::<String>::new());
}

const REGION_SCRIPTS: &str = r#"<Ui>
  <Frame name="ReportProbe">
    <Layers><Layer>
      <Texture name="ReportProbeTexture"><Scripts><OnLoad>error("texture", 0)</OnLoad></Scripts></Texture>
      <FontString name="ReportProbeText"><Scripts><OnLoad>error("text", 0)</OnLoad></Scripts></FontString>
    </Layer></Layers>
    <Scripts><OnLoad>error("frame", 0)</OnLoad></Scripts>
  </Frame>
</Ui>"#;

#[test]
fn scripts_of_xml_files_report_their_errors_and_loading_goes_on() {
    let env = env_with_handler();
    let addons = tempfile::tempdir().unwrap();
    let addon = addons.path().join("ReportProbe");
    std::fs::create_dir(&addon).unwrap();
    std::fs::write(addon.join("probe.xml"), REGION_SCRIPTS).unwrap();
    std::fs::write(addon.join("last.lua"), "ReportProbeLoaded = true").unwrap();
    let toc = addon.join("ReportProbe.toc");
    std::fs::write(&toc, "## Title: ReportProbe\nprobe.xml\nlast.lua\n").unwrap();
    load_addon(&env.loader_env(), &toc).expect("load the addon");

    let reports = reports(&env);
    let messages: Vec<_> = reports.iter().map(|report| report.0.as_str()).collect();
    assert_eq!(messages, ["texture", "text", "frame"]);
    // MEASURED (12.2.0.71601, delivered.*): the handler's level is the script, not its `error`.
    for (_, stack, _) in &reports {
        assert_eq!(stack.lines().count(), 1, "{stack}");
        assert!(stack.starts_with("[*probe.xml:"), "{stack}");
    }
    let complete =
        "return ReportProbeLoaded and ReportProbeTexture ~= nil and ReportProbeText ~= nil";
    assert!(env.eval::<bool>(complete).unwrap());
}

/// Runs `fail(name)` in every way that catches its error.
const WAYS_TO_CATCH: &str = r#"
local kept, count = {}, 0
local function fail(name)
    local text, list = name .. " text", { name .. " list" }
    kept[name] = function() return text .. ", " .. list[1] end
    return missing.field
end
-- Comes to where the failed function was on the stack.
local function overwrite(depth)
    local a, b, c, d, e, f, g, h = depth, depth, depth, depth, depth, depth, depth, depth
    if depth > 0 then overwrite(depth - 1) end
    return a, b, c, d, e, f, g, h
end
local frame = CreateFrame("Frame")
local ways = {
    pcall = function(name) pcall(fail, name) end,
    xpcall = function(name) xpcall(fail, overwrite, name) end,
    securecall = function(name) securecall(fail, name) end,
    securecallfunction = function(name) securecallfunction(fail, name) end,
    secureexecuterange = function(name) secureexecuterange({ 1 }, function() fail(name) end) end,
    hooksecurefunc = function(name)
        local target = { run = function() end }
        hooksecurefunc(target, "run", function() fail(name) end)
        target.run()
    end,
    script = function(name)
        frame:SetScript("OnAttributeChanged", function() fail(name) end)
        frame:SetAttribute("probe", 1)
    end,
    event = function(name)
        frame:SetScript("OnEvent", function() fail(name) end)
        frame:RegisterEvent("PLAYER_LOGIN")
        A_Admin.FireEvent("PLAYER_LOGIN")
        frame:UnregisterAllEvents()
    end,
    timer = function(name)
        C_Timer.After(0, function() fail(name) end)
        A_Admin.SetManualClock(GetTime())
        A_Admin.AdvanceTime(0.1)
    end,
    resume = function(name) coroutine.resume(coroutine.create(fail), name) end,
    wrap = function(name) pcall(coroutine.wrap(fail), name) end,
    sort = function(name) pcall(table.sort, { 2, 1 }, function() fail(name) end) end,
    gsub = function(name) pcall(string.gsub, "a", "a", function() fail(name) end) end,
    index = function(name)
        local object = setmetatable({}, { __index = function() fail(name) end })
        pcall(function() return object.key end)
    end,
}
for name, catch in pairs(ways) do
    catch(name)
    overwrite(20)
    count = count + 1
end
collectgarbage()
overwrite(20)
for name in pairs(ways) do
    local answer = kept[name] and kept[name]()
    assert(answer == ("%s text, %s list"):format(name, name), name .. " kept " .. tostring(answer))
end
assert(count == 14)
"#;

/// A function shares its variables with the call that made it. They stay when that call fails.
#[test]
fn functions_keep_their_variables_after_an_error() {
    let env = env_with_handler();
    run(&env, WAYS_TO_CATCH);
}

#[test]
fn functions_of_a_file_that_fails_at_its_end_keep_their_variables() {
    let env = env_with_handler();
    let addons = tempfile::tempdir().unwrap();
    let addon = addons.path().join("ReportProbe");
    std::fs::create_dir(&addon).unwrap();
    let first = r#"
local name, addon = ...
local list = { "list" }
addon.value = "value"
function ReportProbeAsk() return name .. " " .. addon.value .. " " .. list[1] end
missing.field = 1
"#;
    let second = r#"
local name, addon = ...
local a, b, c, d = 1, 2, 3, 4
ReportProbeSecond = name .. " " .. addon.value .. " " .. a + b + c + d
"#;
    std::fs::write(addon.join("first.lua"), first).unwrap();
    std::fs::write(addon.join("second.lua"), second).unwrap();
    let toc = addon.join("ReportProbe.toc");
    std::fs::write(&toc, "## Title: ReportProbe\nfirst.lua\nsecond.lua\n").unwrap();
    load_addon(&env.loader_env(), &toc).expect("load the addon");

    let answer: String = env.eval("return ReportProbeAsk()").unwrap();
    assert_eq!(answer, "ReportProbe value list");
    let answer: String = env.eval("return ReportProbeSecond").unwrap();
    assert_eq!(answer, "ReportProbe value 10");
    assert_eq!(reports(&env).len(), 1);
}
