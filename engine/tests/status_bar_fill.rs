//! The fill of a StatusBar: its place, and bars that move by themselves.
use wow_ui_sim::lua_api::WowLuaEnv;
use wow_ui_sim::startup::apply_delay_with_tick;

const HELPERS: &str = r#"
    function near(actual, expected, what)
        assert(math.abs(actual - expected) < 0.01, ('%s: %s instead of %s'):format(what, tostring(actual), tostring(expected)))
    end
    -- A bar places its texture once in a frame.
    function nextFrame() A_Admin.AdvanceTime(1 / 60) end
    function newBar(width, height)
        local bar = CreateFrame('StatusBar', nil, UIParent)
        bar:SetSize(width or 100, height or 10)
        bar:SetPoint('BOTTOMLEFT', 200, 100)
        bar:SetStatusBarTexture('Interface\\Buttons\\WHITE8X8')
        bar:SetMinMaxValues(0, 100)
        return bar, bar:GetStatusBarTexture()
    end
    function place(bar, expectedLeft, expectedBottom, expectedWidth, expectedHeight)
        nextFrame()
        local fill = bar:GetStatusBarTexture()
        near(fill:GetLeft() - bar:GetLeft(), expectedLeft, 'left')
        near(fill:GetBottom() - bar:GetBottom(), expectedBottom, 'bottom')
        near(fill:GetWidth(), expectedWidth, 'width')
        near(fill:GetHeight(), expectedHeight, 'height')
    end
"#;

fn start(code: &str) -> WowLuaEnv {
    let env = WowLuaEnv::new().unwrap();
    env.state().borrow_mut().start_session_clock(false);
    env.exec(HELPERS).unwrap();
    env.exec(code).unwrap();
    env
}

#[test]
fn the_fill_lies_on_the_filled_part() {
    start(
        r#"
        local bar = newBar()
        bar:SetValue(25); place(bar, 0, 0, 25, 10)
        bar:SetReverseFill(true); place(bar, 75, 0, 25, 10)
        bar:SetReverseFill(false); bar:SetFillStyle(Enum.StatusBarFillStyle.Reverse); place(bar, 75, 0, 25, 10)
        bar:SetFillStyle(Enum.StatusBarFillStyle.Center); place(bar, 37.5, 0, 25, 10)
        bar:SetFillStyle(Enum.StatusBarFillStyle.Standard); bar:SetValue(100); place(bar, 0, 0, 100, 10)

        local tall = newBar(10, 100)
        tall:SetOrientation('VERTICAL')
        tall:SetValue(25); place(tall, 0, 0, 10, 25)
        tall:SetReverseFill(true); place(tall, 0, 75, 10, 25)
    "#,
    );
}

#[test]
fn the_fill_is_a_whole_number_of_units_long() {
    start("local bar = newBar(10); bar:SetValue(33); place(bar, 0, 0, 3, 10)");
}

#[test]
fn a_range_without_length_is_empty_unless_the_style_says_full() {
    start(
        r#"
        local bar = newBar()
        bar:SetMinMaxValues(5, 5); bar:SetValue(5); place(bar, 0, 0, 0, 10)
        bar:SetFillStyle(Enum.StatusBarFillStyle.StandardNoRangeFill); place(bar, 0, 0, 100, 10)
        bar:SetMinMaxValues(0, 0); place(bar, 0, 0, 0, 10)
    "#,
    );
}

#[test]
fn regions_anchored_to_the_fill_follow_the_value() {
    start(
        r#"
        local bar, fill = newBar()
        local spark = bar:CreateTexture(); spark:SetSize(4, 20); spark:SetPoint('CENTER', fill, 'RIGHT')
        local rest = CreateFrame('StatusBar', nil, bar)
        rest:SetPoint('TOPLEFT', fill, 'TOPRIGHT'); rest:SetPoint('BOTTOMRIGHT', bar)
        rest:SetStatusBarTexture('Interface\\Buttons\\WHITE8X8'); rest:SetMinMaxValues(0, 1); rest:SetValue(0.5)
        for _, value in ipairs({ 0, 40, 90 }) do
            bar:SetValue(value); nextFrame()
            near((spark:GetCenter()) - bar:GetLeft(), value, 'spark')
            near(rest:GetWidth(), 100 - value, 'rest')
            near(rest:GetStatusBarTexture():GetWidth(), math.floor((100 - value) / 2 + 0.5), 'fill of the rest')
        end
        bar:SetMinMaxValues(0, 180); nextFrame(); near((spark:GetCenter()) - bar:GetLeft(), 50, 'after another range')
        bar:SetWidth(200); near((spark:GetCenter()) - bar:GetLeft(), 100, 'after another size')
    "#,
    );
}

#[test]
fn a_bar_places_a_texture_that_it_is_given() {
    start(
        r#"
        local bar, first = newBar(); bar:SetValue(50)
        local own = UIParent:CreateTexture(); own:SetSize(3, 3); own:SetPoint('TOPLEFT', 10, -10)
        bar:SetStatusBarTexture(own)
        assert(bar:GetStatusBarTexture() == own and own:GetParent() == bar)
        place(bar, 0, 0, 50, 10)
        assert(first:GetLeft() == nil, 'the bar no longer places its first texture')
        bar:SetStatusBarTexture('Interface\\Buttons\\UI-Listbox-Highlight2')
        assert(bar:GetStatusBarTexture() == own, 'a file changes the texture of the bar')
    "#,
    );
}

#[test]
fn a_radial_bar_shows_its_whole_texture() {
    start(
        r#"
        local bar = newBar(); bar:SetValue(25)
        assert(bar:GetRenderMode() == Enum.StatusBarRenderMode.Linear)
        bar:SetRenderMode(Enum.StatusBarRenderMode.Radial)
        assert(bar:GetRenderMode() == Enum.StatusBarRenderMode.Radial)
        place(bar, 0, 0, 100, 10)
    "#,
    );
}

#[test]
fn a_smooth_bar_moves_to_its_value() {
    let env = start(
        r#"
        smooth = newBar(); calls = 0
        smooth:SetScript('OnValueChanged', function() calls = calls + 1 end)
        smooth:SetValue(100, Enum.StatusBarInterpolation.ExponentialEaseOut)
        assert(smooth:GetValue() == 100 and smooth:GetInterpolatedValue() == 0 and smooth:IsInterpolating())
    "#,
    );
    apply_delay_with_tick(&env, Some(48));
    env.exec(
        r#"
        shown = smooth:GetInterpolatedValue()
        near(shown, 100 - 100 * math.exp(-18 * 0.048), 'after 48 milliseconds'); assert(smooth:IsInterpolating())
        near(smooth:GetStatusBarTexture():GetWidth(), math.floor(shown + 0.5), 'width')
        -- Another range at once shows another part, a smooth one starts with the same part.
        smooth:SetMinMaxValues(0, 200, Enum.StatusBarInterpolation.ExponentialEaseOut)
        near(smooth:GetInterpolatedValue(), shown * 2, 'shown value')
    "#,
    )
    .unwrap();
    apply_delay_with_tick(&env, Some(2000));
    env.exec(
        r#"
        assert(smooth:GetInterpolatedValue() == 100 and not smooth:IsInterpolating() and calls == 1)
        smooth:SetValue(200, Enum.StatusBarInterpolation.ExponentialEaseOut); smooth:SetToTargetValue()
        assert(smooth:GetInterpolatedValue() == 200 and not smooth:IsInterpolating())
        smooth:SetValue(50, Enum.StatusBarInterpolation.Immediate); nextFrame()
        assert(smooth:GetInterpolatedValue() == 50 and not smooth:IsInterpolating())
    "#,
    )
    .unwrap();
}

#[test]
fn a_timer_moves_the_bar() {
    let env = start(
        r#"
        cast, channel, duration = newBar(), newBar(), C_DurationUtil.CreateDuration()
        duration:SetTimeFromStart(GetTime() - 1, 4)
        cast:SetTimerDuration(duration)
        channel:SetTimerDuration(duration, nil, Enum.StatusBarTimerDirection.RemainingTime)
        function look(bar, value, width, largest)
            local min, max = bar:GetMinMaxValues()
            assert(min == 0 and max == (largest or 0), max)
            near(bar:GetValue(), value, 'value'); near(bar:GetInterpolatedValue(), value, 'shown value')
            near(bar:GetStatusBarTexture():GetWidth(), width, 'width')
        end
        nextFrame(); look(cast, 0, 25); look(channel, 0, 75)
        assert(cast:GetTimerDuration() == duration)
    "#,
    );
    apply_delay_with_tick(&env, Some(2000));
    env.exec("look(cast, 0, 75); look(channel, 0, 25)").unwrap();
    apply_delay_with_tick(&env, Some(2000));
    env.exec(
        r#"
        look(cast, 0, 100); look(channel, 0, 0)
        duration:SetTimeFromStart(GetTime(), 4)
        cast:SetValue(1)
        assert(cast:GetTimerDuration() == duration, 'a value does not end the timer')
    "#,
    )
    .unwrap();
    apply_delay_with_tick(&env, Some(2000));
    env.exec(
        r#"
        look(cast, 0, 50); look(channel, 0, 50)
        cast:SetMinMaxValues(0, 4); cast:SetValue(1)
        assert(cast:GetTimerDuration() == nil, 'a range ends the timer')
    "#,
    )
    .unwrap();
    apply_delay_with_tick(&env, Some(1000));
    env.exec("look(cast, 1, 25, 4); look(channel, 0, 25)")
        .unwrap();
}

#[test]
fn a_timer_follows_the_clock_of_its_duration() {
    let env = start(
        r#"
        clock, bar, duration = C_DurationUtil.CreateManualClock(10), newBar(), C_DurationUtil.CreateDuration()
        duration:SetTimeFromStart(10, 4); duration:SetClock(clock)
        bar:SetTimerDuration(duration)
    "#,
    );
    apply_delay_with_tick(&env, Some(1000));
    env.exec("near(bar:GetStatusBarTexture():GetWidth(), 0, 'the clock stands still')")
        .unwrap();
}

#[test]
fn an_addon_cannot_read_a_bar_with_a_secret_timer() {
    let env = start(
        r#"
        secret, duration = newBar(), C_DurationUtil.CreateDuration()
        duration:SetTimeFromStart(secretwrap(GetTime()), secretwrap(4), secretwrap(1))
        secret:SetTimerDuration(duration)
    "#,
    );
    apply_delay_with_tick(&env, Some(2000));
    env.exec(
        r#"
        near(secret:GetStatusBarTexture():GetWidth(), 50, 'width for secure code')
        local function addon()
            local value = secret:GetValue()
            assert(issecretvalue(value) and issecretvalue((select(2, secret:GetMinMaxValues()))))
            assert(secret:GetTimerDuration() == duration)
        end
        debug.setobjecttaint(addon, 'StatusBarFillTest')
        addon()
    "#,
    )
    .unwrap();
}
