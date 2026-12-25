//! A hidden region with `collapsesLayout` leaves no gap between the regions beside it.

use wow_ui_sim::lua_api::WowLuaEnv;

fn run(script: &str) {
    let env = WowLuaEnv::new().expect("create Lua environment");
    env.eval::<()>(&format!(
        r#"
        local row = CreateFrame("Frame", nil, UIParent)
        row:SetPoint("CENTER"); row:SetSize(300, 20)
        local first = CreateFrame("Frame", nil, row)
        first:SetSize(40, 20); first:SetPoint("LEFT")
        local second = CreateFrame("Frame", nil, row)
        second:SetSize(40, 20); second:SetPoint("LEFT", first, "RIGHT", 5, 0)
        local function gap() return math.floor(second:GetLeft() - row:GetLeft() + 0.5) end
        {script}"#
    ))
    .expect("collapsed layout");
}

#[test]
fn a_hidden_region_that_collapses_has_no_size_for_its_neighbours() {
    run(r#"
        first:Hide()
        assert(gap() == 45, "without the flag a hidden region keeps its place: " .. gap())
        first:SetCollapsesLayout(true)
        assert(first:CollapsesLayout() and gap() == 5, "the offset stays: " .. gap())
        first:Show()
        assert(gap() == 45, "shown again: " .. gap())
        first:Hide()
        assert(gap() == 5, "hidden again: " .. gap())
        first:SetCollapsesLayout(false)
        assert(gap() == 45, "without the flag: " .. gap())
    "#);
}

#[test]
fn a_hidden_parent_does_not_collapse_its_shown_children() {
    run(r#"
        first:SetCollapsesLayout(true)
        row:Hide()
        assert(gap() == 45, "the region itself is shown: " .. gap())
    "#);
}
