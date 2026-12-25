#![cfg(any(feature = "client-retail", feature = "client-wowforever"))]

use wow_ui_sim::lua_api::WowLuaEnv;

const HEIGHTS: &str = r#"
local function height()
    local height = GetCallstackHeight()
    return height
end
local base = height()
local nested = (function()
    local height = height()
    return height
end)()
local _, protected = pcall(height)
local scripted
local frame = CreateFrame("Frame")
frame:Hide()
frame:SetScript("OnShow", function() scripted = height() end)
frame:Show()
Heights = { nested - base, protected - base, scripted - base }
"#;

/// Measured by wowless in the client (`addon/Wowless/debugapis.lua`): each Lua function counts,
/// and so does each C function.
#[test]
fn every_running_function_counts_for_the_callstack_height() {
    let env = WowLuaEnv::new().expect("lua env should initialize");
    env.exec_named(HEIGHTS, "@Heights.lua")
        .expect("heights should be readable");
    let heights: (i64, i64, i64) = env.eval("return unpack(Heights)").unwrap();
    assert_eq!(heights, (1, 1, 2));
}
