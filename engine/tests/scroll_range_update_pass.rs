//! When a ScrollFrame measures its content. See docs/specs/scroll-frames.md.

use wow_ui_sim::lua_api::WowLuaEnv;

/// A scroll frame of 100x100 with a child of the same size, and content that an addon resizes.
fn range_env() -> WowLuaEnv {
    let env = WowLuaEnv::new().unwrap();
    env.set_screen_size(800.0, 600.0);
    env.exec(
        r#"
        Viewport = CreateFrame('ScrollFrame', nil, UIParent)
        Viewport:SetSize(100, 100)
        Viewport:SetPoint('TOPLEFT', UIParent, 'TOPLEFT', 20, -20)
        Child = CreateFrame('Frame', nil, Viewport)
        Child:SetSize(100, 100)
        Viewport:SetScrollChild(Child)
        Content = CreateFrame('Frame', nil, Child)
        Content:SetSize(100, 100)
        Content:SetPoint('TOPLEFT', Child, 'TOPLEFT')
        Trace = {}
        function Note(text) Trace[#Trace + 1] = text end
        Viewport:SetScript('OnScrollRangeChanged', function(self, x, y)
            assert(self:GetHorizontalScrollRange() == x)
            assert(self:GetVerticalScrollRange() == y)
            Note('range:' .. x .. ':' .. y)
        end)
        "#,
    )
    .unwrap();
    env.fire_on_update(0.016).unwrap();
    assert_trace(&env, "");
    assert_eq!(ranges(&env), (0.0, 0.0));
    env
}

fn ranges(env: &WowLuaEnv) -> (f64, f64) {
    env.eval("return Viewport:GetHorizontalScrollRange(), Viewport:GetVerticalScrollRange()")
        .unwrap()
}

/// What has happened since the last call, without an error in a script.
#[track_caller]
fn assert_trace(env: &WowLuaEnv, expected: &str) {
    let trace: String = env
        .eval("local trace = table.concat(Trace, '|') Trace = {} return trace")
        .unwrap();
    assert_eq!(trace, expected);
    let state = env.state().borrow();
    assert!(state.lua_errors.is_empty(), "{:?}", state.lua_errors);
}

#[test]
fn a_request_measures_at_once() {
    let env = range_env();
    let request = "Note('request') Viewport:UpdateScrollChildRect() Note('return')";
    env.exec(&format!("Content:SetSize(180, 220) {request}"))
        .unwrap();
    assert_trace(&env, "request|range:80:120|return");
    assert_eq!(ranges(&env), (80.0, 120.0));

    env.exec(request).unwrap();
    env.fire_on_update(0.016).unwrap();
    assert_trace(&env, "request|return");
    assert_eq!(ranges(&env), (80.0, 120.0));
}

#[test]
fn new_content_is_measured_after_the_scripts_of_the_same_frame() {
    let env = range_env();
    env.exec(
        r#"
        Viewport:SetScript('OnUpdate', function(self)
            Content:SetSize(180, 220)
            assert(self:GetVerticalScrollRange() == Expected)
            Note('update')
        end)
        Expected = 0
        "#,
    )
    .unwrap();
    env.fire_on_update(0.016).unwrap();
    assert_trace(&env, "update|range:80:120");

    env.exec("Expected = 120").unwrap();
    env.fire_on_update(0.016).unwrap();
    assert_trace(&env, "update");
}

#[test]
fn content_that_an_animation_resizes_is_measured_in_the_same_frame() {
    let env = range_env();
    env.exec(
        r#"
        Viewport:SetScript('OnUpdate', function() Note('update') end)
        local group = Viewport:CreateAnimationGroup()
        group:CreateAnimation('Alpha'):SetDuration(0.25)
        group:SetScript('OnFinished', function()
            Content:SetSize(180, 220)
            Note('animation')
        end)
        group:Play()
        "#,
    )
    .unwrap();
    env.fire_on_update(0.25).unwrap();
    assert_trace(&env, "update|animation|range:80:120");
}

#[test]
fn a_hidden_scroll_frame_waits_until_it_shows() {
    let env = range_env();
    env.exec("Viewport:Hide() Content:SetSize(180, 220)")
        .unwrap();
    env.fire_on_update(0.016).unwrap();
    assert_trace(&env, "");
    assert_eq!(ranges(&env), (0.0, 0.0));

    env.exec("Viewport:Show()").unwrap();
    env.fire_on_update(0.016).unwrap();
    assert_trace(&env, "range:80:120");

    env.exec("Viewport:Hide() Content:SetSize(180, 230) Viewport:UpdateScrollChildRect()")
        .unwrap();
    assert_trace(&env, "range:80:130");
}

#[test]
fn hidden_content_does_not_count() {
    let env = range_env();
    env.exec("Content:SetSize(180, 220)").unwrap();
    env.fire_on_update(0.016).unwrap();
    env.exec("Content:Hide()").unwrap();
    env.fire_on_update(0.016).unwrap();
    env.exec("Content:Show()").unwrap();
    env.fire_on_update(0.016).unwrap();
    env.exec("Content:SetParent(UIParent)").unwrap();
    env.fire_on_update(0.016).unwrap();
    assert_trace(&env, "range:80:120|range:0:0|range:80:120|range:0:0");
}
