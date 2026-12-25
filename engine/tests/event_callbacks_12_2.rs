//! Event callbacks of 12.2 as wowless measured them in the real client (`uiobjects.lua`).
//! `global_event_callbacks.rs` has the rules of older clients.
#![cfg(feature = "retail-12-2-0")]

use crate::common::test_addon::check;
use wow_ui_sim::lua_api::WowLuaEnv;

fn environment() -> WowLuaEnv {
    WowLuaEnv::new().expect("create Lua environment")
}

/// `run(steps)` takes steps such as `f1+ft1`: a frame or `global`, what it does, and a
/// callback, whose name tells whether it is a function container (`ft`) or a function (`fn`).
/// `-` removes it, `!` stands for `UnregisterEvent` and `*` for `UnregisterAllEvents`. It
/// gives the callbacks that an event ran, by owner in the order of their names.
const STEPS: &str = r#"
    local EVENT = "CLASS_TALENTS_SWITCH_TO_LOADOUT_BY_INDEX"
    local function run(steps)
        local calls, callbacks, frames = {}, {}, {}
        local function callbackOf(name)
            if not callbacks[name] then
                local function record(owner, index, ...)
                    assert(index == 12345 and select('#', ...) == 0)
                    table.insert(calls, { owner and owner.name or "global", name })
                end
                callbacks[name] = name:find("^ft") and C_FunctionContainers.CreateCallback(record) or record
            end
            return callbacks[name]
        end
        for owner, action, name in steps:gmatch("(%w+)([-+!*])(%w*)") do
            local frame = frames[owner]
            if owner ~= "global" and not frame then
                frame = CreateFrame("Frame")
                frame.name, frames[owner] = owner, frame
            end
            if action == "!" then
                assert(frame:UnregisterEvent(EVENT) == true)
            elseif action == "*" then
                frame:UnregisterAllEvents()
            elseif action == "-" then
                assert(UnregisterEventCallback(EVENT, callbackOf(name)) == true)
            elseif frame then
                assert(frame:RegisterEventCallback(EVENT, callbackOf(name)) == true)
            else
                assert(RegisterEventCallback(EVENT, callbackOf(name)) == true)
            end
        end
        C_ClassTalents.SwitchToLoadoutByIndex(12345)
        local groups, order = {}, {}
        for _, call in ipairs(calls) do
            local owner, name = call[1], call[2]
            if not groups[owner] then
                groups[owner] = owner .. ":"
                assert(owner ~= "global" or #order == 0, "global callbacks come first")
                table.insert(order, owner)
            end
            groups[owner] = groups[owner] .. " " .. name
        end
        table.sort(order)
        for index, owner in ipairs(order) do order[index] = groups[owner] end
        return table.concat(order, ", ")
    end
"#;

#[test]
fn callbacks_run_as_often_and_in_the_order_as_in_the_client() {
    let env = environment();
    for (steps, wanted) in [
        ("f1+ft1 f1+ft1", "f1: ft1"),
        ("global+ft1 global+ft1", "global: ft1"),
        ("f1+ft1 f2+ft1", "f1: ft1, f2: ft1"),
        ("f1+ft1 global+ft1", "f1: ft1, global: ft1"),
        ("f1+ft1 f1+ft2 f1+ft3 f1+ft1", "f1: ft1 ft2 ft3"),
        (
            "global+ft1 global+ft2 global+ft3 global+ft1",
            "global: ft1 ft2 ft3",
        ),
        (
            "global+ft1 global+ft2 global+ft3 global-ft1",
            "global: ft3 ft2",
        ),
        ("global+ft1 global-ft2", "global: ft1"),
        ("f1+ft1 global-ft1", "f1: ft1"),
        ("f1+ft1 global+ft1 global-ft1", "f1: ft1"),
        ("f1+ft1 f1*", ""),
        ("f1+ft1 f1!", ""),
        (
            "f1+ft1 global+ft2 f2+ft3 f1+ft4 global+ft5 f2+ft6",
            "f1: ft1 ft4, f2: ft3 ft6, global: ft2 ft5",
        ),
        ("f1+fn1 f1+fn1", "f1: fn1 fn1"),
        ("global+fn1 global+fn1", "global: fn1 fn1"),
    ] {
        check(&env, &format!("{STEPS} expect({wanted:?}, run({steps:?}))"));
    }
}

#[test]
fn restricted_events_are_closed_to_addon_code_and_open_to_the_client() {
    check(
        &environment(),
        r#"
        local calls = 0
        local function count() calls = calls + 1 end
        for _, event in ipairs({ "MINIMAP_PING", "COMBAT_LOG_EVENT_UNFILTERED", "COMBAT_LOG_REFILTER_ENTRIES" }) do
            addon(function()
                assert(RegisterEventCallback(event, count) == false, event)
                assert(UnregisterEventCallback(event, count) == false, event)
            end)
            FireEvent(event, "player", 0.2, 0.4)
            assert(calls == 0, event)
            assert(RegisterEventCallback(event, count) == true, event)
            FireEvent(event, "player", 0.2, 0.4)
            assert(calls == 1, event)
            assert(UnregisterEventCallback(event, count) == true, event)
            calls = 0
        end
        "#,
    );
}

/// INFERRED: like the handlers of frames.
#[test]
fn an_error_of_a_callback_goes_to_the_error_handler_and_the_others_run() {
    check(
        &environment(),
        r#"
        local errors, calls = {}, 0
        seterrorhandler(function(text) table.insert(errors, text) end)
        local function count() calls = calls + 1 end
        local event = "CLASS_TALENTS_SWITCH_TO_LOADOUT_BY_INDEX"
        local frame = CreateFrame("Frame")
        RegisterEventCallback(event, function() error("global", 0) end)
        RegisterEventCallback(event, count)
        frame:RegisterEventCallback(event, function() error("frame", 0) end)
        frame:RegisterEventCallback(event, count)
        C_ClassTalents.SwitchToLoadoutByIndex(1)
        expect("global frame", table.concat(errors, " "))
        expect("2", calls)
        "#,
    );
}

/// Several modules of the engine had an event dispatcher of their own.
#[test]
fn an_error_of_a_handler_reaches_the_error_handler_whoever_fires_the_event() {
    let env = environment();
    for (event, cause) in [
        ("PLAYER_TARGET_CHANGED", "TargetUnit('player')"),
        ("PLAYER_FOCUS_CHANGED", "FocusUnit('player')"),
        ("RAID_TARGET_UPDATE", "SetRaidTarget('player', 1)"),
        ("UPDATE_BINDINGS", "SetBinding('F', 'JUMP')"),
        (
            "EQUIPMENT_SETS_CHANGED",
            "C_EquipmentSet.CreateEquipmentSet('Test')",
        ),
    ] {
        check(
            &env,
            &format!(
                r#"
                local errors, calls = {{}}, 0
                seterrorhandler(function(text) table.insert(errors, text) end)
                local frames = {{ CreateFrame("Frame"), CreateFrame("Frame") }}
                for index, frame in ipairs(frames) do
                    frame:RegisterEvent("{event}")
                    frame:SetScript("OnEvent", function()
                        calls = calls + 1
                        error("frame " .. index, 0)
                    end)
                end
                {cause}
                for _, frame in ipairs(frames) do frame:UnregisterAllEvents() end
                assert(calls == 2, "{event}: " .. calls)
                expect("frame 1, frame 2", table.concat(errors, ", "))
                "#
            ),
        );
    }
}
