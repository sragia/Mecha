//! Shared cooldown-duration selection; interval policies are simulator inferences.

use crate::lua_api::SimState;
use crate::lua_api::globals::action_bar_api::spell_cooldown_times;
use crate::lua_bridge::stack_val;
use rilua::Val;
use rilua::vm::state::LuaState;

#[cfg(any(feature = "retail-12-0-0", feature = "client-wowforever"))]
pub(crate) fn read_ignore_gcd(state: &LuaState, index: i32) -> bool {
    cfg!(feature = "retail-12-0-5") && matches!(stack_val(state, index), Val::Bool(true))
}

/// Action/book flags use the cached AllowedWhenUntainted argument policy.
pub(crate) fn read_untainted_ignore_gcd(state: &LuaState, index: i32) -> rilua::LuaResult<bool> {
    if !cfg!(any(
        feature = "retail-12-0-5",
        feature = "client-wowforever"
    )) {
        return Ok(false);
    }
    let input = rilua::table_security::unwrap_secret(state, stack_val(state, index))?;
    // Inferred compatibility: retain the existing true-only rule for public values.
    Ok(matches!(input, Val::Bool(true)))
}

/// Start and length of the cooldown that runs for this spell alone: its own or, with no charge
/// left, the recharge, whichever ends later.
pub(crate) fn own_cooldown(sim: &SimState, spell_id: u32, now: f64) -> Option<(f64, f64)> {
    let own = (sim.spell_cooldowns.get(&spell_id))
        .map(|cooldown| (cooldown.start, cooldown.duration))
        .filter(|(start, duration)| start + duration > now);
    let recharge = super::charge_state::empty_since(sim, spell_id, now);
    own.into_iter()
        .chain(recharge)
        .max_by(|a, b| (a.0 + a.1).total_cmp(&(b.0 + b.1)))
}

pub(crate) fn select_cooldown_duration_times(
    sim: &SimState,
    spell_id: u32,
    now: f64,
    ignore_gcd: bool,
) -> (f64, f64) {
    let (start, duration) = if ignore_gcd {
        own_cooldown(sim, spell_id, now).unwrap_or((0.0, 0.0))
    } else {
        spell_cooldown_times(sim, spell_id, now)
    };
    let inactive = start <= 0.0 || duration <= 0.0;
    if cfg!(feature = "retail-12-0-5") && inactive {
        (0.0, 0.0)
    } else {
        (start, duration)
    }
}
