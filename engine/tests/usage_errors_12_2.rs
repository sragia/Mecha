//! A documented function of the 12.2 client names its usage when an argument is missing
//! or has a wrong type.
#![cfg(feature = "retail-12-2-0")]

use wow_ui_sim::lua_api::WowLuaEnv;

fn run(script: &str) {
    let env = WowLuaEnv::new().expect("create Lua environment");
    env.eval::<()>(script).expect("client behaviour");
}

#[test]
fn a_missing_or_wrong_argument_raises_with_the_usage() {
    run(r#"
        local function fails(expected, f, ...)
            local ok, message = pcall(f, ...)
            assert(not ok, "the call was accepted, not rejected with: " .. expected)
            assert(message == expected, message)
        end
        local usage = "bad argument #1 to '?' (Usage: local info = C_Map.GetMapInfo(uiMapID))"
        fails(usage, C_Map.GetMapInfo)
        fails(usage, C_Map.GetMapInfo, nil)
        fails(usage, C_Map.GetMapInfo, {})
        fails(usage, C_Map.GetMapInfo, "text")
        assert(pcall(C_Map.GetMapInfo, "1"))

        local frame = CreateFrame("Frame")
        local ok, message = pcall(function() frame:SetWidth() end)
        assert(not ok and message:find("bad argument #1 to 'SetWidth' (Usage: self:SetWidth(width))", 1, true), message)
    "#);
}

#[test]
fn functions_that_blizzard_calls_against_their_documentation_accept_it() {
    run(r#"
        local frame, texture = CreateFrame("Button"), UIParent:CreateTexture()
        frame:SetPoint("TOP")
        frame:SetPoint("TOP", nil, "TOP", 1, 2)
        frame:SetAllPoints()
        frame:SetAttribute("unit", nil)
        frame:SetAttribute("table", {})
        frame:RegisterUnitEvent("UNIT_HEALTH")
        frame:RegisterForClicks()
        frame:SetPassThroughButtons()
        texture:SetAtlas(nil)
        texture:SetTexture("Interface\\Buttons\\WHITE8X8", true, true)
    "#);
}
