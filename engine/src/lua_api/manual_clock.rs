//! The clock that Lua sees. An environment starts with real elapsed time. A session gets its own
//! clock: like the client's, it never shows small values and `GetTime` stands still within a frame.
//! With a window it follows real time; without one only simulated frames move it, so that a run
//! does not depend on the speed of the computer.
use super::frame::methods::button_anchor_hierarchy::animation_time_left;
use super::methods::borrow_state_mut;
use super::state::SimState;
use crate::lua_bridge::{FromStack, TableBuilder};
use rilua::vm::state::LuaState;
use rilua::{LuaResult, Val, runtime_error};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// `GetTime()` when a session starts. The client shows for how long the computer has been on, so
/// `if GetTime() - last > 60` with a `last` of 0 is true from the first moment.
const SESSION_START: Duration = Duration::from_secs(20_000);

#[derive(Debug, Clone, Copy)]
pub(crate) struct ManualClock {
    elapsed: Duration,
    /// The scheduling time that belongs to `elapsed`.
    now: Instant,
    /// Set while the clock follows real time from that moment on.
    running_since: Option<Instant>,
    session: Option<SessionClock>,
}

/// `GetTimePreciseSec` goes on with real time within a frame and never goes back.
#[derive(Debug, Clone, Copy)]
struct SessionClock {
    /// The scheduling time at which the session started.
    started: Instant,
    frame_start: Instant,
    /// How far the precise time was ahead of `GetTime` at that moment.
    ahead: Duration,
}

impl ManualClock {
    fn since_start(self) -> Duration {
        self.running_since
            .map_or(Duration::ZERO, |start| start.elapsed())
    }

    fn move_by(&mut self, delta: Duration) -> LuaResult<()> {
        self.elapsed = self
            .elapsed
            .checked_add(delta)
            .ok_or_else(|| runtime_error("manual elapsed time overflow"))?;
        self.now = self
            .now
            .checked_add(delta)
            .ok_or_else(|| runtime_error("manual scheduling time overflow"))?;
        Ok(())
    }
}

impl SimState {
    /// The sole Lua-visible elapsed-time accessor; profiling stays real. Like the client's clock
    /// it counts whole milliseconds, so that a duration and `GetTime` agree.
    pub fn clock_elapsed(&self) -> Duration {
        let elapsed = self.unrounded_clock();
        elapsed - Duration::from_nanos(u64::from(elapsed.subsec_nanos() % 1_000_000))
    }

    fn unrounded_clock(&self) -> Duration {
        match self.manual_clock {
            None => self.start_time.elapsed(),
            Some(clock) if clock.session.is_some() => clock.elapsed,
            Some(clock) => clock.elapsed + clock.since_start(),
        }
    }

    /// WM47 Q2: the cached unsigned millisecond clock that GetTime reads.
    pub(crate) fn cached_clock_ms(&self) -> u32 {
        self.clock_elapsed().as_millis() as u32
    }

    /// What `GetTimePreciseSec` shows.
    pub(crate) fn precise_clock_elapsed(&self) -> Duration {
        match self.manual_clock.and_then(|clock| clock.session) {
            Some(session) => {
                self.unrounded_clock() + session.ahead + session.frame_start.elapsed()
            }
            None => self.unrounded_clock(),
        }
    }

    /// How long the session has been running.
    pub(crate) fn session_elapsed(&self) -> Duration {
        match self.manual_clock.and_then(|clock| clock.session) {
            Some(session) => self.clock_now() - session.started,
            None => self.clock_elapsed(),
        }
    }

    /// The date and time that Lua sees. Simulated time passes on it too.
    pub(crate) fn unix_time(&self) -> Duration {
        let real = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default();
        let (shown, now) = (self.clock_now(), Instant::now());
        (real + shown.saturating_duration_since(now))
            .saturating_sub(now.saturating_duration_since(shown))
    }

    /// Scheduling coordinate, independent of the chosen GetTime epoch.
    pub fn clock_now(&self) -> Instant {
        self.manual_clock
            .map_or_else(Instant::now, |clock| clock.now + clock.since_start())
    }

    /// Whether only `AdvanceTime` and simulated frames move the clock.
    pub(crate) fn clock_is_manual(&self) -> bool {
        self.manual_clock
            .is_some_and(|clock| clock.running_since.is_none())
    }

    pub fn has_session_clock(&self) -> bool {
        self.manual_clock
            .is_some_and(|clock| clock.session.is_some())
    }

    /// Starts the clock of a session, before any addon loads: with a window it follows
    /// `real_time`, otherwise only simulated frames move it.
    pub fn start_session_clock(&mut self, real_time: bool) {
        // The auras that a session starts with were cast at 0.
        let members = self.party_members.iter_mut();
        let party = members.flat_map(|member| member.buffs.iter_mut().chain(&mut member.debuffs));
        let auras = self.player.buffs.iter_mut().chain(&mut self.target_auras);
        for aura in auras.chain(party).filter(|aura| aura.expiration_time > 0.0) {
            aura.expiration_time += SESSION_START.as_secs_f64();
        }
        let (started, now) = (self.clock_now(), Instant::now());
        self.manual_clock = Some(ManualClock {
            elapsed: SESSION_START,
            now: started,
            running_since: real_time.then_some(now),
            session: Some(SessionClock {
                started,
                frame_start: now,
                ahead: Duration::ZERO,
            }),
        });
    }

    /// A new frame of a window: from here on `GetTime` shows the present moment.
    pub fn begin_clock_frame(&mut self) {
        let Some(clock) = self.manual_clock.as_mut() else {
            return;
        };
        let (Some(start), Some(session)) = (clock.running_since, clock.session.as_mut()) else {
            return;
        };
        let passed = start.elapsed();
        clock.elapsed += passed;
        clock.now += passed;
        clock.running_since = Some(start + passed);
        session.frame_start = start + passed;
    }

    /// A simulated frame of this length begins.
    pub(crate) fn begin_simulated_frame(&mut self, length: Duration) {
        if self.clock_is_manual() && self.has_session_clock() {
            // Only fails beyond the range of the clock, after centuries.
            let _ = self.move_clock(length);
        }
    }

    fn move_clock(&mut self, delta: Duration) -> LuaResult<()> {
        let mut clock = self
            .manual_clock
            .filter(|clock| clock.running_since.is_none() || clock.session.is_some())
            .ok_or_else(|| runtime_error("AdvanceTime requires SetManualClock"))?;
        clock.move_by(delta)?;
        if let (None, Some(session)) = (clock.running_since, clock.session.as_mut()) {
            session.ahead += session.frame_start.elapsed();
            session.ahead = session.ahead.saturating_sub(delta);
            session.frame_start = Instant::now();
        }
        self.manual_clock = Some(clock);
        Ok(())
    }

    /// Stops a clock that follows real time.
    fn hold_clock(&mut self) {
        if self.has_session_clock() {
            self.begin_clock_frame();
            if let Some(clock) = self.manual_clock.as_mut() {
                clock.running_since = None;
            }
        } else {
            let elapsed = self.unrounded_clock();
            self.set_clock(elapsed, None);
        }
    }

    /// Lets it follow real time again, from where it stands.
    fn release_clock(&mut self) {
        let Some(clock) = self.manual_clock.as_mut() else {
            return;
        };
        let now = Instant::now();
        if let Some(session) = clock.session.as_mut() {
            // The precise time must not go back.
            let ahead = std::mem::take(&mut session.ahead) + (now - session.frame_start);
            session.frame_start = now;
            clock.elapsed += ahead;
            clock.now += ahead;
        }
        clock.running_since = Some(now);
    }

    /// `GetTime` shows `elapsed` from here on.
    fn set_clock(&mut self, elapsed: Duration, running_since: Option<Instant>) {
        self.manual_clock = Some(ManualClock {
            elapsed,
            now: self.clock_now(),
            running_since,
            session: None,
        });
    }
}

pub(crate) fn register_admin(builder: TableBuilder) -> LuaResult<TableBuilder> {
    builder
        .set_function("SetManualClock", set_manual_clock)?
        .set_function("AdvanceTime", advance_time)?
        .set_function("GetAnimationTimeLeft", get_animation_time_left)
}

fn duration(seconds: f64) -> LuaResult<Duration> {
    Duration::try_from_secs_f64(seconds).map_err(|_| {
        runtime_error("manual clock seconds must be finite, nonnegative and representable")
    })
}

/// In a session this sets the time and the clock goes on as before. Elsewhere only `AdvanceTime`
/// moves the clock afterwards.
fn set_manual_clock(state: &mut LuaState) -> LuaResult<u32> {
    let elapsed = duration(f64::from_stack(state, 1)?)?;
    let mut sim = borrow_state_mut(state)?;
    if sim.has_session_clock() {
        if let Some(clock) = sim.manual_clock.as_mut() {
            clock.elapsed = elapsed;
        }
        return Ok(0);
    }
    if sim.clock_is_manual() {
        return Err(runtime_error("manual clock is already enabled"));
    }
    sim.set_clock(elapsed, None);
    Ok(0)
}

fn advance_time(state: &mut LuaState) -> LuaResult<u32> {
    advance(state, f64::from_stack(state, 1)?)?;
    Ok(0)
}

/// `A_Admin.GetAnimationTimeLeft(limit)`: seconds until the animations that end within `limit` are over.
fn get_animation_time_left(state: &mut LuaState) -> LuaResult<u32> {
    let limit = f64::from_stack(state, 1)?;
    let left = animation_time_left(&*borrow_state_mut(state)?, limit);
    state.push(Val::Num(left));
    Ok(1)
}

fn advance(state: &mut LuaState, delta: f64) -> LuaResult<()> {
    let duration = duration(delta)?;
    borrow_state_mut(state)?.move_clock(duration)?;
    let taints = super::taint::clear_active_stack_taint(state);
    let result = (|| {
        super::on_update::fire_state(state, delta)
            .map_err(|error| runtime_error(error.to_string()))?;
        super::manual_timers::drain(state)?;
        Ok(())
    })();
    super::taint::restore_active_stack_taint(state, taints);
    result
}

/// Simulate `duration` in frames of 1/60 s as fast as possible. `frame` runs each one and
/// returns whether to go on. A clock that follows real time stands still meanwhile and continues from there.
pub(crate) fn run_frames(
    env: &super::WowLuaEnv,
    duration: Duration,
    mut frame: impl FnMut(Duration) -> bool,
) {
    const FRAME: Duration = Duration::from_nanos(1_000_000_000 / 60);
    let was_manual = env.state().borrow().clock_is_manual();
    if !was_manual {
        env.state().borrow_mut().hold_clock();
    }
    let mut left = duration;
    while !left.is_zero() {
        let step = left.min(FRAME);
        left -= step;
        if env.state().borrow_mut().move_clock(step).is_err() || !frame(step) {
            break;
        }
    }
    if !was_manual {
        env.state().borrow_mut().release_clock();
    }
}
