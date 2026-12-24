//! The clock of a session: `GetTime` like the client's, and a run that does not depend on the
//! speed of the computer.
use std::time::Duration;
use wow_ui_sim::lua_api::WowLuaEnv;
use wow_ui_sim::startup::apply_delay_with_tick;

fn start_session(real_time: bool) -> WowLuaEnv {
    let env = WowLuaEnv::new().unwrap();
    env.state().borrow_mut().start_session_clock(real_time);
    env
}

#[test]
fn a_session_starts_late_enough_for_throttles_that_begin_at_zero() {
    let env = start_session(false);
    env.exec(
        r#"
        local last = 0
        assert(GetTime() - last > 60)
        assert(GetTime() * 1000 % 1 == 0, 'whole milliseconds')
        assert(GetSessionTime() < 1)
    "#,
    )
    .unwrap();
}

#[test]
fn only_simulated_frames_move_the_clock_without_a_window() {
    let env = start_session(false);
    env.exec("start, wall = GetTime(), GetServerTime(); C_Timer.After(1, function() fired = GetTime() - start end)")
        .unwrap();
    std::thread::sleep(Duration::from_millis(30));
    env.exec("assert(GetTime() == start and GetTimePreciseSec() > start)")
        .unwrap();
    apply_delay_with_tick(&env, Some(3_600_000 / 360));
    env.exec(
        r#"
        assert(GetTime() - start == 10, GetTime() - start)
        assert(fired >= 1 and fired < 1.02, fired)
        assert(GetServerTime() - wall == 10 and time() == GetServerTime(), 'the date moves with it')
        assert(date('%H:%M:%S') == date('%H:%M:%S', GetServerTime()))
    "#,
    )
    .unwrap();
}

#[test]
fn a_window_shows_real_time_and_keeps_get_time_within_a_frame() {
    let env = start_session(true);
    env.exec("start, precise = GetTime(), GetTimePreciseSec()").unwrap();
    std::thread::sleep(Duration::from_millis(30));
    env.exec("assert(GetTime() == start and GetTimePreciseSec() - precise >= 0.029)")
        .unwrap();
    env.state().borrow_mut().begin_clock_frame();
    env.exec(
        r#"
        assert(GetTime() - start >= 0.029)
        assert(GetTimePreciseSec() - GetTime() >= 0 and GetTimePreciseSec() - GetTime() < 0.02)
    "#,
    )
    .unwrap();
}

#[test]
fn simulated_time_comes_on_top_of_real_time_in_a_window() {
    let env = start_session(true);
    env.exec(
        r#"
        start = GetTime()
        C_Timer.After(5, function() fired = true end)
        A_Admin.SetManualClock(GetTime())
        A_Admin.AdvanceTime(6)
        assert(GetTime() - start == 6 and fired)
        A_Admin.SetManualClock(GetTime())
    "#,
    )
    .unwrap();
    std::thread::sleep(Duration::from_millis(20));
    env.state().borrow_mut().begin_clock_frame();
    env.exec("assert(GetTime() - start >= 6.019, 'the clock goes on')")
        .unwrap();
}

#[test]
fn the_precise_time_never_goes_back() {
    let env = start_session(false);
    env.exec("precise = GetTimePreciseSec()").unwrap();
    std::thread::sleep(Duration::from_millis(40));
    apply_delay_with_tick(&env, Some(20));
    env.exec("assert(GetTimePreciseSec() - precise >= 0.04 and GetTimePreciseSec() >= GetTime())")
        .unwrap();
}

#[test]
fn the_first_auras_run_on_the_session_clock() {
    let env = start_session(false);
    env.exec(
        r#"
        local seen = 0
        for index = 1, 40 do
            local aura = C_UnitAuras.GetBuffDataByIndex('player', index)
            if not aura then break end
            seen = seen + 1
            local left = aura.expirationTime - GetTime()
            assert(aura.duration == 0 and aura.expirationTime == 0 or left == aura.duration, aura.name)
            assert(aura.sourceUnit == nil or UnitExists(aura.sourceUnit), aura.name)
        end
        assert(seen >= 3, seen)
    "#,
    )
    .unwrap();
}
