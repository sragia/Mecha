//! The clock and the countdown numbers of a Cooldown, at exact times of a simulated clock.

use crate::lua_api::WowLuaEnv;
use crate::startup::apply_delay_with_tick;

const HELPERS: &str = r#"
    cooldown = CreateFrame('Cooldown', nil, UIParent)
    done = 0
    cooldown:SetScript('OnCooldownDone', function() done = done + 1 end)
    -- What the countdown shows.
    function number(frame)
        local text = (frame or cooldown):GetCountdownFontString()
        return text:IsShown() and text:GetText() or nil
    end
    -- A cooldown that has begun `passed` seconds ago.
    function start(passed, duration, modRate)
        cooldown:SetCooldown(GetTime() - passed, duration, modRate)
    end
"#;

fn setup(code: &str) -> WowLuaEnv {
    let env = WowLuaEnv::new().expect("Lua environment");
    env.state().borrow_mut().start_session_clock(false);
    env.exec(HELPERS).expect("helpers");
    env.exec(code).expect(code);
    env
}

/// The countdown after a frame in which no time passes.
fn number(env: &WowLuaEnv) -> Option<String> {
    env.fire_on_update(0.0).expect("a frame");
    env.eval("return number()").expect("the countdown")
}

fn number_after(env: &WowLuaEnv, code: &str) -> Option<String> {
    env.exec(code).expect(code);
    number(env)
}

fn check(env: &WowLuaEnv, code: &str) {
    env.exec(code)
        .unwrap_or_else(|error| panic!("{code}: {error}"));
}

/// Pairs of seconds that are left and the text for them.
fn assert_numbers(settings: &str, cases: &[(f64, &str)]) {
    let env = setup(settings);
    for &(left, expected) in cases {
        let shown = number_after(&env, &format!("start(0, {left})"));
        assert_eq!(
            shown.as_deref(),
            Some(expected),
            "{settings}: {left} s left"
        );
    }
}

#[test]
fn numbers_round_up_to_the_largest_unit() {
    assert_numbers(
        "cooldown:SetCountdownAbbrevThreshold(0)",
        &[
            (2.4, "3"),
            (59.0, "59"),
            (59.25, "1m"),
            (91.0, "2m"),
            (3600.0, "1h"),
            (4000.0, "2h"),
            (90_000.0, "2d"),
        ],
    );
}

#[test]
fn numbers_below_the_abbreviation_threshold_have_minutes_and_seconds() {
    let in_seconds = [(59.0, "59"), (90.25, "1:31"), (91.0, "1:31")];
    assert_numbers("cooldown:SetCountdownAbbrevThreshold(92)", &in_seconds);
    assert_numbers(
        "cooldown:SetCountdownAbbrevThreshold(3600)",
        &[(3599.0, "59:59")],
    );
    for threshold in [0.0, 59.0, 90.0, 91.0, 3601.0] {
        let settings = format!("cooldown:SetCountdownAbbrevThreshold({threshold})");
        assert_numbers(&settings, &[(91.0, "2m")]);
    }
}

#[test]
fn numbers_below_the_milliseconds_threshold_have_a_decimal() {
    let settings = "cooldown:SetCountdownMillisecondsThreshold(20)";
    assert_numbers(settings, &[(19.9, "19.9"), (20.0, "20"), (20.1, "21")]);
    let env = setup(settings);
    for (threshold, expected) in [(0, "3"), (5, "2.4"), (2, "3")] {
        let settings = format!("cooldown:SetCountdownMillisecondsThreshold({threshold})");
        let shown = number_after(&env, &format!("{settings}; start(0, 2.4)"));
        assert_eq!(shown.as_deref(), Some(expected), "{settings}");
    }
}

#[test]
fn aura_numbers_count_whole_seconds_that_are_left() {
    assert_numbers(
        "cooldown:SetUseAuraDisplayTime(true)",
        &[(8.2, "8"), (89.0, "89"), (90.0, "2m"), (5400.0, "2h")],
    );
}

#[test]
fn numbers_follow_the_clock_and_hide_only_when_there_is_none_to_show() {
    let env = setup("start(0, 10)");
    assert_eq!(number(&env).as_deref(), Some("10"));
    apply_delay_with_tick(&env, Some(2100));
    assert_eq!(number(&env).as_deref(), Some("8"));
    assert_eq!(
        number_after(&env, "cooldown:SetHideCountdownNumbers(true)"),
        None
    );
    let shown = number_after(&env, "cooldown:SetHideCountdownNumbers(false)");
    assert_eq!(shown.as_deref(), Some("8"));
}

#[test]
fn short_cooldowns_have_no_numbers() {
    let env = setup("cooldown:SetMinimumCountdownDuration(91000)");
    assert_eq!(number_after(&env, "start(60, 91)").as_deref(), Some("31"));
    assert_eq!(number_after(&env, "start(0, 90.9)"), None);
    let shown = number_after(&env, "cooldown:SetMinimumCountdownDuration(90900)");
    assert_eq!(shown.as_deref(), Some("1:31"));
}

#[test]
fn the_rate_divides_the_numbers_and_does_not_move_the_end() {
    let env = setup("start(2, 10, 2)");
    assert_eq!(number(&env).as_deref(), Some("4"));
    apply_delay_with_tick(&env, Some(7900));
    check(&env, "assert(done == 0 and cooldown:IsShown())");
    apply_delay_with_tick(&env, Some(200));
    check(&env, "assert(done == 1 and not cooldown:IsShown())");
}

#[test]
fn the_numbers_are_a_font_string_of_the_frame() {
    let env = setup(
        r#"
        start(0, 10)
        text = cooldown:GetCountdownFontString()
        assert(text == cooldown:GetCountdownFontString() and text:GetParent() == cooldown)
        local found = false
        for _, region in ipairs({ cooldown:GetRegions() }) do found = found or region == text end
        assert(found and text:GetObjectType() == 'FontString' and text:GetDrawLayer() == 'OVERLAY')
        text:SetTextColor(1, 0, 0)
        text:ClearAllPoints(); text:SetPoint('TOP')
    "#,
    );
    assert_eq!(number(&env).as_deref(), Some("10"));
    check(
        &env,
        "assert(select(2, text:GetTextColor()) == 0 and text:GetPoint() == 'TOP')",
    );
}

#[test]
fn a_cooldown_shows_itself_and_hides_at_its_end() {
    let env = setup(
        "assert(cooldown:IsShown()); cooldown:Hide(); start(0, 1); assert(cooldown:IsShown())",
    );
    apply_delay_with_tick(&env, Some(900));
    check(&env, "assert(done == 0 and cooldown:IsShown())");
    apply_delay_with_tick(&env, Some(200));
    check(&env, "assert(done == 1 and not cooldown:IsShown())");
    apply_delay_with_tick(&env, Some(1000));
    check(&env, "assert(done == 1)");
}

#[test]
fn a_cooldown_that_starts_again_in_its_handler_stays() {
    let env = setup(
        r#"
        cooldown:SetScript('OnCooldownDone', function() done = done + 1; start(0, 1) end)
        start(0, 1)
    "#,
    );
    apply_delay_with_tick(&env, Some(1200));
    check(&env, "assert(done == 1 and cooldown:IsShown())");
}

#[test]
fn an_unseen_cooldown_ends_when_it_is_seen() {
    let env = setup(
        r#"
        parent = CreateFrame('Frame', nil, UIParent); parent:Hide()
        cooldown:SetParent(parent); start(0, 1)
    "#,
    );
    apply_delay_with_tick(&env, Some(1200));
    check(
        &env,
        "assert(done == 0 and cooldown:IsShown()); parent:Show()",
    );
    apply_delay_with_tick(&env, Some(100));
    check(&env, "assert(done == 1 and not cooldown:IsShown())");
}

#[test]
fn a_paused_cooldown_stands_still_and_goes_on_from_there() {
    let env = setup("start(0, 10); cooldown:Pause(); assert(cooldown:IsPaused())");
    apply_delay_with_tick(&env, Some(4000));
    assert_eq!(number(&env).as_deref(), Some("10"));
    check(&env, "cooldown:Resume(); assert(not cooldown:IsPaused())");
    apply_delay_with_tick(&env, Some(3000));
    assert_eq!(number(&env).as_deref(), Some("7"));
}

/// `CooldownFrame_SetDisplayAsPercentage` pauses a cooldown and sets a time that has passed.
/// MEASURED on 12.2.0.71601 (`cooldown.*` of MechaProbe): it stays at 100 percent, although
/// RadialWheel.lua says that this hides it.
#[test]
fn a_paused_cooldown_shows_a_share_and_stays_at_the_whole() {
    let env = setup("cooldown:Pause(); start(60, 100)");
    apply_delay_with_tick(&env, Some(500));
    assert_eq!(number(&env).as_deref(), Some("40"));
    check(
        &env,
        "assert(done == 0 and cooldown:IsShown()); start(100, 100)",
    );
    apply_delay_with_tick(&env, Some(100));
    check(&env, "assert(done == 0 and cooldown:IsShown())");
}

#[test]
fn a_duration_of_zero_clears_the_cooldown() {
    let env = setup("");
    for clear in [
        "cooldown:Clear()",
        "cooldown:SetCooldown(0, 0)",
        "cooldown:SetCooldownDuration(0)",
        "cooldown:SetCooldownUNIX(0, 0)",
    ] {
        check(
            &env,
            &format!("start(0, 10); {clear}; assert(not cooldown:IsShown())"),
        );
        apply_delay_with_tick(&env, Some(100));
        check(&env, "assert(done == 0)");
    }
}

#[test]
fn every_setter_starts_on_the_same_clock() {
    let env = setup("");
    for start in [
        "cooldown:SetCooldown(GetTime() - 2, 10)",
        "cooldown:SetCooldownFromExpirationTime(GetTime() + 8, 10)",
        "cooldown:SetCooldownDuration(8)",
    ] {
        assert_eq!(number_after(&env, start).as_deref(), Some("8"), "{start}");
    }
    // MEASURED on 12.2.0.71601 (`cooldown.state.unix`): it runs, but has no number.
    let unix = number_after(&env, "cooldown:SetCooldownUNIX(GetServerTime() - 2, 10)");
    assert_eq!(unix, None);
    check(&env, "assert(cooldown:IsShown())");
}

#[cfg(feature = "retail-12-0-5")]
mod formatters {
    use super::{check, number, number_after, setup};

    const SECONDS: &str = r#"
        formatter = C_StringUtil.CreateSecondsFormatter()
        formatter:SetDesiredUnitCount(2)
        formatter:SetDefaultAbbreviation(2)
        cooldown:SetCountdownFormatter(formatter)
    "#;

    #[test]
    fn a_formatter_replaces_every_threshold_until_it_is_removed() {
        let env = setup(SECONDS);
        check(&env, "cooldown:SetCountdownAbbrevThreshold(2000)");
        assert_eq!(
            number_after(&env, "start(0, 1234.5)").as_deref(),
            Some("20m 34s")
        );
        let live = number_after(&env, "formatter:SetDesiredUnitCount(1)");
        assert_eq!(live.as_deref(), Some("20m"));
        let own = number_after(&env, "cooldown:SetCountdownFormatter(nil)");
        assert_eq!(own.as_deref(), Some("20:35"));
        let again = number_after(&env, "cooldown:SetCountdownFormatter(formatter)");
        assert_eq!(again.as_deref(), Some("20m"));
    }

    #[test]
    fn an_abbreviating_formatter_takes_new_breakpoints() {
        let env = setup(
            r#"
            formatter = C_StringUtil.CreateAbbreviatedNumberFormatter()
            function breakpoint(name)
                formatter:SetBreakpoints({{
                    breakpoint = 1000, abbreviation = name, abbreviationIsGlobal = false,
                    significandDivisor = 100, fractionDivisor = 10,
                }})
            end
            breakpoint(' charges')
            cooldown:SetCountdownFormatter(formatter)
            start(0, 1234.5)
        "#,
        );
        assert_eq!(number(&env).as_deref(), Some("1.2 charges"));
        assert_eq!(
            number_after(&env, "breakpoint(' stacks')").as_deref(),
            Some("1.2 stacks")
        );
    }

    #[cfg(feature = "numeric-rule-formatters")]
    #[test]
    fn a_rule_formatter_gets_the_divided_time() {
        let env = setup(
            r#"
            formatter = C_StringUtil.CreateNumericRuleFormatter()
            formatter:SetBreakpoints({{threshold = 0, format = '%.0f ticks'}})
            cooldown:SetCountdownFormatter(formatter)
            start(2, 10, 2)
        "#,
        );
        assert_eq!(number(&env).as_deref(), Some("4 ticks"));
        // A script of the same frame runs before the numbers are written.
        let shown = number_after(
            &env,
            r#"
            cooldown:SetScript('OnUpdate', function()
                formatter:SetBreakpoints({{threshold = 0, format = '%.0f turns'}})
            end)
        "#,
        );
        assert_eq!(shown.as_deref(), Some("4 turns"));
    }

    #[test]
    fn hidden_numbers_and_short_cooldowns_do_not_ask_the_formatter() {
        let env = setup(SECONDS);
        assert_eq!(number_after(&env, "start(1.25, 10)").as_deref(), Some("8s"));
        assert_eq!(
            number_after(&env, "cooldown:SetHideCountdownNumbers(true)"),
            None
        );
        check(&env, "cooldown:SetHideCountdownNumbers(false)");
        assert_eq!(
            number_after(&env, "cooldown:SetMinimumCountdownDuration(11000)"),
            None
        );
    }

    #[test]
    fn the_cooldown_keeps_its_formatter_alive() {
        let env = setup(SECONDS);
        check(
            &env,
            r#"
            formatter = nil; collectgarbage('collect')
            assert(cooldown:GetCountdownFormatter():FormatNumber(1234) == '20m 34s')
        "#,
        );
        assert_eq!(
            number_after(&env, "start(0, 1234.5)").as_deref(),
            Some("20m 34s")
        );
    }

    #[test]
    fn a_formatter_may_replace_the_one_of_another_cooldown() {
        let env = setup(
            r#"
            other = CreateFrame('Cooldown', nil, UIParent)
            local mutated = false
            local function replacement_curve(target)
                return function()
                    if not mutated then
                        mutated = true
                        replaced = target
                        local replacement = C_StringUtil.CreateSecondsFormatter()
                        replacement:SetDesiredUnitCount(2)
                        replacement:SetDefaultAbbreviation(2)
                        target:SetCountdownFormatter(replacement)
                        replacement = nil
                        collectgarbage('collect')
                    end
                    return 3
                end
            end
            for _, pair in ipairs({{cooldown, other}, {other, cooldown}}) do
                local formatter = C_StringUtil.CreateSecondsFormatter()
                formatter:SetDesiredUnitCount(1)
                formatter:SetDefaultAbbreviation(2)
                formatter:SetMaxIntervalCurve({Evaluate = replacement_curve(pair[2])})
                pair[1]:SetCountdownFormatter(formatter)
            end
            -- The number is written, and the formatter asked, in the call.
            cooldown:SetCooldown(GetTime(), 1234.5)
            other:SetCooldown(GetTime(), 1234.5)
        "#,
        );
        number(&env);
        check(
            &env,
            "assert(number(replaced) == '20m 34s', number(replaced))",
        );
        assert!(env.state().borrow().lua_errors.is_empty());
    }

    #[test]
    fn a_secret_time_reaches_the_formatter_and_the_text_as_a_secret() {
        let env = setup(SECONDS);
        check(
            &env,
            r#"
            local function curve(_, seconds)
                observed = seconds
                assert(issecretvalue(seconds), 'the curve received the plain time')
                assert(not issecure(), 'the engine must not clear the taint of the curve')
                assert(not pcall(secretunwrap, seconds), 'tainted code must not decode the time')
                return 0
            end
            debug.setobjecttaint(curve, 'CooldownCurveProbe')
            formatter:SetMaxIntervalCurve({Evaluate = curve})
            local duration = C_DurationUtil.CreateDuration()
            duration:SetTimeFromStart(secretwrap(GetTime() - 1.25), secretwrap(10))
            cooldown:SetCooldownFromDurationObject(duration)
            -- What an addon writes into the frame does not take part.
            calls = 0
            local impostor = {FormatNumber = function() calls = calls + 1 end}
            cooldown.formatter = impostor
            cooldown.__countdown_formatter = impostor
            cooldown.GetCountdownFormatter = function() return impostor end
        "#,
        );
        env.fire_on_update(0.0).unwrap();
        check(
            &env,
            r#"
            assert(issecure(), 'a new entry from the engine is secure')
            local function addon() return cooldown:GetCountdownFontString():GetText() end
            debug.setobjecttaint(addon, 'CooldownCurveProbe')
            local text = addon()
            assert(issecretvalue(text), 'an addon got the plain time')
            assert(secretunwrap(text) == '8s', secretunwrap(text))
            assert(calls == 0, 'the impostor was called')
            assert(issecretvalue(observed), 'the curve did not run')
            assert(not issecure(), 'reading what the curve wrote keeps its taint')
        "#,
        );
    }
}
