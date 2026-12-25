//! Trusted owner scopes: no ownership state lives in Lua tables.

use std::collections::HashMap;
use std::panic::{AssertUnwindSafe, catch_unwind, resume_unwind};
use std::time::{Duration, Instant};

use super::LuaState;
use crate::{LuaResult, runtime_error};

pub const DEFAULT_WATCHDOG_DISPATCH_INTERVAL: u32 = 10_001;

/// Script time is counted in executed VM instructions, so a limit is reached at the same
/// instruction on every machine and under any load. INFERRED: about what Lua 5.1 executes
/// in a millisecond on a current computer. Time inside native functions is not counted.
pub(super) const DISPATCHES_PER_MS: u64 = 100_000;

/// Ends loops that spend their time in native functions, which the budget does not count.
const WALL_CLOCK_FALLBACK: Duration = Duration::from_secs(60);

#[derive(Default)]
pub(super) struct ExecutionWatchdogs {
    owners: Vec<String>,
    pub(super) active: Option<usize>,
    watchdog: Option<ExecutionWatchdog>,
    throttle: Option<ExecutionThrottle>,
    buckets: HashMap<String, ScriptBucket>,
    /// Host time that refills the buckets.
    now: Duration,
}

struct ExecutionWatchdog {
    dispatches_left: u64,
    fallback_deadline: Instant,
    dispatch_interval: u32,
    dispatches_remaining: u32,
}

struct ExecutionThrottle {
    owner: String,
    rate_ms_per_second: u64,
    burst_ms: u64,
    dispatch_interval: u32,
    dispatches_remaining: u32,
}

struct ScriptBucket {
    remaining_ms: f64,
    last_refill: Duration,
}

impl LuaState {
    /// Set the host time that refills the script buckets. It may be simulated.
    pub fn set_script_time(&mut self, now: Duration) {
        self.instruction_budgets.now = now;
    }

    /// Run a host-owned Lua invocation with a limit of `timeout` script time.
    /// The watchdog only checks VM dispatch steps while a trusted owner is active.
    pub fn with_execution_watchdog<T>(
        &mut self,
        timeout: Duration,
        dispatch_interval: u32,
        operation: impl FnOnce(&mut Self) -> LuaResult<T>,
    ) -> LuaResult<T> {
        if dispatch_interval == 0 {
            return Err(runtime_error("watchdog dispatch interval must be positive"));
        }
        let previous = self.instruction_budgets.watchdog.take();
        if self.instruction_budgets.active.is_some() {
            self.instruction_budgets.watchdog = Some(ExecutionWatchdog {
                dispatches_left: dispatches_in(timeout),
                fallback_deadline: Instant::now() + timeout.max(WALL_CLOCK_FALLBACK),
                dispatch_interval,
                dispatches_remaining: dispatch_interval,
            });
        }
        let result = catch_unwind(AssertUnwindSafe(|| operation(self)));
        self.instruction_budgets.watchdog = previous;
        finish_scope(result)
    }

    /// Run Lua execution under an owner's time-based script bucket.
    pub fn with_script_bucket_throttle<T>(
        &mut self,
        owner: &str,
        rate_ms_per_second: u64,
        burst_ms: u64,
        dispatch_interval: u32,
        operation: impl FnOnce(&mut Self) -> LuaResult<T>,
    ) -> LuaResult<T> {
        if dispatch_interval == 0 {
            return Err(runtime_error("throttle dispatch interval must be positive"));
        }
        self.initialize_script_bucket(owner, burst_ms);
        let previous = self.replace_script_bucket_throttle(
            owner,
            rate_ms_per_second,
            burst_ms,
            dispatch_interval,
        );
        let result = catch_unwind(AssertUnwindSafe(|| operation(self)));
        let charge_result = if result.is_ok() {
            self.charge_script_bucket_throttle()
        } else {
            Ok(())
        };
        self.instruction_budgets.throttle = previous;
        finish_throttle_scope(result, charge_result)
    }

    fn initialize_script_bucket(&mut self, owner: &str, burst_ms: u64) {
        let now = self.instruction_budgets.now;
        self.instruction_budgets
            .buckets
            .entry(owner.to_owned())
            .or_insert(ScriptBucket {
                // INFERRED (R88bn): a new bucket starts at its burst limit.
                remaining_ms: burst_ms as f64,
                last_refill: now,
            });
    }

    fn replace_script_bucket_throttle(
        &mut self,
        owner: &str,
        rate_ms_per_second: u64,
        burst_ms: u64,
        dispatch_interval: u32,
    ) -> Option<ExecutionThrottle> {
        let previous = self.instruction_budgets.throttle.take();
        if self.instruction_budgets.active.is_some() {
            self.instruction_budgets.throttle = Some(ExecutionThrottle {
                owner: owner.to_owned(),
                rate_ms_per_second,
                burst_ms,
                dispatch_interval,
                dispatches_remaining: dispatch_interval,
            });
        }
        previous
    }

    /// Run Lua execution under a trusted owner scope; timing is configured separately.
    pub fn with_instruction_owner<T>(
        &mut self,
        owner: &str,
        operation: impl FnOnce(&mut Self) -> LuaResult<T>,
    ) -> LuaResult<T> {
        let index = self.find_instruction_owner(owner).unwrap_or_else(|| {
            self.instruction_budgets.owners.push(owner.to_owned());
            self.instruction_budgets.owners.len() - 1
        });
        let previous = self.instruction_budgets.active;
        self.instruction_budgets.active = Some(index);
        let result = catch_unwind(AssertUnwindSafe(|| operation(self)));
        self.instruction_budgets.active = previous;
        finish_scope(result)
    }

    /// Run work that is not script time of the current owner, such as the error handler after
    /// a script has used up its limit. Limits that `operation` sets itself still count.
    pub fn without_execution_limits<T>(&mut self, operation: impl FnOnce(&mut Self) -> T) -> T {
        let watchdog = self.instruction_budgets.watchdog.take();
        let throttle = self.instruction_budgets.throttle.take();
        let result = catch_unwind(AssertUnwindSafe(|| operation(self)));
        self.instruction_budgets.watchdog = watchdog;
        self.instruction_budgets.throttle = throttle;
        finish_scope(result)
    }

    #[inline]
    pub(crate) fn has_execution_watchdog(&self) -> bool {
        self.instruction_budgets.watchdog.is_some() || self.instruction_budgets.throttle.is_some()
    }

    /// Poll active watchdog and bucket limits after each VM dispatch step.
    #[inline(always)]
    pub(crate) fn poll_execution_watchdog(&mut self) -> LuaResult<()> {
        if let Some(watchdog) = self.instruction_budgets.watchdog.as_mut() {
            watchdog.dispatches_remaining -= 1;
            if watchdog.dispatches_remaining == 0 {
                watchdog.dispatches_remaining = watchdog.dispatch_interval;
                watchdog.dispatches_left = watchdog
                    .dispatches_left
                    .saturating_sub(u64::from(watchdog.dispatch_interval));
                if watchdog.dispatches_left == 0 || Instant::now() >= watchdog.fallback_deadline {
                    return Err(runtime_error("script ran too long"));
                }
            }
        }
        let mut charge_bucket = false;
        if let Some(throttle) = self.instruction_budgets.throttle.as_mut() {
            throttle.dispatches_remaining -= 1;
            charge_bucket = throttle.dispatches_remaining == 0;
        }
        if charge_bucket {
            self.charge_script_bucket_throttle()?;
        }
        Ok(())
    }

    fn charge_script_bucket_throttle(&mut self) -> LuaResult<()> {
        let Some(throttle) = self.instruction_budgets.throttle.as_mut() else {
            return Ok(());
        };
        let now = self.instruction_budgets.now;
        let bucket = self
            .instruction_budgets
            .buckets
            .get_mut(&throttle.owner)
            .unwrap();
        refill_bucket(bucket, throttle.rate_ms_per_second, throttle.burst_ms, now);
        let dispatches = throttle.dispatch_interval - throttle.dispatches_remaining;
        let elapsed_ms = f64::from(dispatches) / DISPATCHES_PER_MS as f64;
        throttle.dispatches_remaining = throttle.dispatch_interval;
        if elapsed_ms >= bucket.remaining_ms {
            bucket.remaining_ms = 0.0;
            return Err(runtime_error(format!(
                "insecure scripts exceeded execution limit for addon {}",
                throttle.owner
            )));
        }
        bucket.remaining_ms -= elapsed_ms;
        Ok(())
    }

    fn find_instruction_owner(&self, owner: &str) -> Option<usize> {
        self.instruction_budgets
            .owners
            .iter()
            .position(|name| name == owner)
    }
}

fn finish_throttle_scope<T>(
    result: std::thread::Result<LuaResult<T>>,
    charge_result: LuaResult<()>,
) -> LuaResult<T> {
    match result {
        Ok(operation_result) => {
            charge_result?;
            operation_result
        }
        Err(panic) => resume_unwind(panic),
    }
}

fn refill_bucket(bucket: &mut ScriptBucket, rate_ms_per_second: u64, burst_ms: u64, now: Duration) {
    if bucket.remaining_ms >= burst_ms as f64 {
        bucket.last_refill = now;
        return;
    }
    let elapsed_seconds = now.saturating_sub(bucket.last_refill).as_secs();
    if elapsed_seconds == 0 {
        return;
    }
    let credit = elapsed_seconds as f64 * rate_ms_per_second as f64;
    bucket.remaining_ms = (bucket.remaining_ms + credit).min(burst_ms as f64);
    bucket.last_refill = now;
}

fn dispatches_in(time: Duration) -> u64 {
    u64::try_from(time.as_millis())
        .unwrap_or(u64::MAX)
        .saturating_mul(DISPATCHES_PER_MS)
}

fn finish_scope<T>(result: std::thread::Result<T>) -> T {
    match result {
        Ok(value) => value,
        Err(panic) => resume_unwind(panic),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bucket_throttle_charges_the_final_invocation_slice() {
        let mut state = LuaState::new();
        let result = state.with_instruction_owner("ExampleAddon", |state| {
            state.with_script_bucket_throttle("ExampleAddon", 0, 0, 1, |_| Ok(()))
        });
        assert_eq!(
            result.unwrap_err().to_string(),
            "insecure scripts exceeded execution limit for addon ExampleAddon"
        );
    }

    #[test]
    fn bucket_counts_instructions_and_refills_with_host_time() -> LuaResult<()> {
        let mut state = LuaState::new();
        let interval = DISPATCHES_PER_MS as u32;
        let run = |state: &mut LuaState| {
            state.with_instruction_owner("Addon", |state| {
                state.with_script_bucket_throttle("Addon", 5, 3, interval, |state| {
                    for _ in 0..2 * interval {
                        state.poll_execution_watchdog()?;
                    }
                    Ok(())
                })
            })
        };
        run(&mut state)?;
        assert!(run(&mut state).is_err());
        state.set_script_time(Duration::from_secs(1));
        run(&mut state)
    }

    #[test]
    fn watchdog_ends_after_its_instructions() {
        let mut state = LuaState::new();
        let interval = 1_000;
        let mut executed = 0_u64;
        let result = state.with_instruction_owner("Addon", |state| {
            state.with_execution_watchdog(Duration::from_millis(2), interval, |state| {
                loop {
                    executed += 1;
                    state.poll_execution_watchdog()?;
                }
                #[allow(unreachable_code)]
                Ok(())
            })
        });
        assert!(result.is_err());
        assert_eq!(executed, 2 * DISPATCHES_PER_MS);
    }

    #[test]
    fn work_without_limits_is_not_charged() -> LuaResult<()> {
        let mut state = LuaState::new();
        state.with_instruction_owner("Addon", |state| {
            state.with_execution_watchdog(Duration::ZERO, 1, |state| {
                state.without_execution_limits(|state| {
                    assert!(!state.has_execution_watchdog());
                    state.poll_execution_watchdog()
                })?;
                assert!(state.poll_execution_watchdog().is_err());
                Ok(())
            })
        })
    }

    #[test]
    fn watchdog_checks_deadline_at_configured_dispatch_interval() -> LuaResult<()> {
        let mut state = LuaState::new();
        state.with_instruction_owner("Addon", |state| {
            state.with_execution_watchdog(Duration::from_secs(60), 2, |state| {
                state.poll_execution_watchdog()?;
                assert!(state.has_execution_watchdog());
                state.poll_execution_watchdog()?;
                Ok(())
            })?;
            state.with_execution_watchdog(Duration::ZERO, 2, |state| {
                state.poll_execution_watchdog()?;
                assert!(
                    state
                        .poll_execution_watchdog()
                        .is_err_and(|error| { error.to_string().contains("script ran too long") })
                );
                Ok(())
            })
        })?;
        assert!(!state.has_execution_watchdog());
        Ok(())
    }
}
