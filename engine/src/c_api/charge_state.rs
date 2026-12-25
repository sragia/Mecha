//! Charges of spells. The player's spells have the maximum and the recharge time of the client
//! data, casts use them up and time brings them back. Input for a spell stands as it is given.

use crate::lua_api::SimState;
use crate::lua_api::globals::lua_duration_object::push_timed_duration_object_with_rate;
use crate::lua_api::methods::{borrow_state, create_table_with_capacity, table_set_static};
use rilua::vm::state::LuaState;
use rilua::{LuaResult, Val};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SpellChargeState {
    pub current_charges: u32,
    pub max_charges: u32,
    pub recharge_start: f64,
    pub recharge_duration: f64,
    pub charge_mod_rate: f64,
}

/// Charges that casts took, and since when the first of them recharges.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct UsedCharges {
    pub count: u32,
    pub since: f64,
    /// Recharge time of one charge.
    pub seconds: f64,
}

impl UsedCharges {
    /// What is still missing; `None` with all charges ready.
    fn at(self, now: f64) -> Option<Self> {
        let recharged = ((now - self.since) / self.seconds).max(0.0) as u32;
        let count = self
            .count
            .checked_sub(recharged)
            .filter(|count| *count > 0)?;
        Some(Self {
            count,
            since: self.since + f64::from(recharged) * self.seconds,
            seconds: self.seconds,
        })
    }
}

/// A cast takes one charge. False, and nothing taken, for a spell with no more than one.
#[cfg(feature = "retail-12-2-0")]
pub(crate) fn use_charge(sim: &mut SimState, spell_id: u32) -> bool {
    let charges = super::character_spells::of(sim).charges(spell_id);
    let Some((maximum, seconds)) = charges.filter(|(maximum, _)| *maximum > 1) else {
        return false;
    };
    let now = sim.clock_elapsed().as_secs_f64();
    let category = super::character_spells::charge_category(spell_id);
    let used = sim
        .used_charges
        .get(&category)
        .and_then(|used| used.at(now));
    let used = match used {
        Some(used) => UsedCharges {
            count: (used.count + 1).min(maximum),
            ..used
        },
        None => UsedCharges {
            count: 1,
            since: now,
            seconds,
        },
    };
    sim.used_charges.insert(category, used);
    true
}

/// Whether a charge came back since the last time.
#[cfg(feature = "retail-12-2-0")]
pub(crate) fn recharge(sim: &mut SimState) -> bool {
    let now = sim.clock_elapsed().as_secs_f64();
    let mut recharged = false;
    sim.used_charges.retain(|_, used| {
        let left = used.at(now);
        recharged |= left.is_none_or(|left| left.count != used.count);
        *used = left.unwrap_or(*used);
        left.is_some()
    });
    recharged
}

/// Start and length of the recharge while a spell with several charges has none left.
#[cfg(feature = "client-retail")]
pub(crate) fn empty_since(sim: &SimState, spell_id: u32, now: f64) -> Option<(f64, f64)> {
    let used = used_charges(sim, spell_id, now)?;
    let (maximum, _) = super::character_spells::of(sim).charges(spell_id)?;
    (used.count >= maximum).then_some((used.since, used.seconds))
}

#[cfg(feature = "client-retail")]
fn used_charges(sim: &SimState, spell_id: u32, now: f64) -> Option<UsedCharges> {
    if sim.used_charges.is_empty() {
        return None;
    }
    let category = super::character_spells::charge_category(spell_id);
    sim.used_charges.get(&category)?.at(now)
}

#[cfg(not(feature = "client-retail"))]
pub(crate) fn empty_since(_sim: &SimState, _spell_id: u32, _now: f64) -> Option<(f64, f64)> {
    None
}

pub(crate) fn read_charge_input(sim: &SimState, spell_id: Option<u32>) -> Option<SpellChargeState> {
    let spell_id = spell_id?;
    let supplied = sim.spell_charges.get(&spell_id).copied();
    supplied
        .or_else(|| ready_charges(sim, spell_id))
        .filter(|charge| charge.max_charges > 0)
}

/// A single charge is gone during the cooldown of the spell.
/// INFERRED: with all charges ready the start is 0 and the duration still the recharge time.
#[cfg(feature = "client-retail")]
fn ready_charges(sim: &SimState, spell_id: u32) -> Option<SpellChargeState> {
    let (charges, seconds) = super::character_spells::of(sim).charges(spell_id)?;
    let now = sim.clock_elapsed().as_secs_f64();
    if charges > 1 {
        let used = used_charges(sim, spell_id, now);
        return Some(SpellChargeState {
            current_charges: charges.saturating_sub(used.map_or(0, |used| used.count)),
            max_charges: charges,
            recharge_start: used.map_or(0.0, |used| used.since),
            recharge_duration: used.map_or(seconds, |used| used.seconds),
            charge_mod_rate: 1.0,
        });
    }
    let cooldown = sim.spell_cooldowns.get(&spell_id);
    let cooldown = cooldown.filter(|cooldown| now < cooldown.start + cooldown.duration);
    Some(SpellChargeState {
        current_charges: if cooldown.is_some() { 0 } else { charges },
        max_charges: charges,
        recharge_start: cooldown.map_or(0.0, |cooldown| cooldown.start),
        recharge_duration: seconds,
        charge_mod_rate: 1.0,
    })
}

#[cfg(not(feature = "client-retail"))]
fn ready_charges(_sim: &SimState, _spell_id: u32) -> Option<SpellChargeState> {
    None
}

pub(crate) fn cooldowns_are_restricted(sim: &SimState) -> bool {
    cfg!(all(
        feature = "retail-12-0-5",
        any(feature = "profile-retail", feature = "client-ptr")
    )) && sim.cooldowns_restricted
}

/// Charge action/book selectors use AllowedWhenUntainted, not output policy.
/// Public values remain accessible to tainted callers; secret values use the VM guard.
#[cfg(any(
    all(
        feature = "retail-12-0-5",
        any(feature = "profile-retail", feature = "client-ptr")
    ),
    feature = "client-wowforever"
))]
pub(crate) fn read_charge_selector_number(state: &LuaState, index: i32) -> LuaResult<Option<f64>> {
    let value =
        rilua::table_security::unwrap_secret(state, crate::lua_bridge::stack_val(state, index))?;
    Ok(match value {
        Val::Num(number) => Some(number),
        _ => None,
    })
}

pub(crate) fn push_charge_info(state: &mut LuaState, spell_id: Option<u32>) -> LuaResult<u32> {
    let (charge, restricted) = {
        let sim = borrow_state(state)?;
        (
            read_charge_input(&sim, spell_id),
            cooldowns_are_restricted(&sim)
                || (crate::client_profile::ACTIVE
                    == crate::client_profile::ClientProfile::WowForever
                    && sim.cooldowns_restricted),
        )
    };
    let Some(charge) = charge else {
        state.push(Val::Nil);
        return Ok(1);
    };
    let info = create_table_with_capacity(state, 6);
    // Keep the result reachable while host-secret wrappers allocate.
    state.push(info);
    table_set_static(
        state,
        info,
        "maxCharges",
        Val::Num(charge.max_charges as f64),
    );
    for (name, number) in [
        ("currentCharges", charge.current_charges as f64),
        ("cooldownStartTime", charge.recharge_start),
        ("cooldownDuration", charge.recharge_duration),
        ("chargeModRate", charge.charge_mod_rate),
    ] {
        let value = if restricted {
            rilua::table_security::wrap_host_secret_number(state, number)
        } else {
            Val::Num(number)
        };
        table_set_static(state, info, name, value);
    }
    #[cfg(any(feature = "retail-12-0-5", feature = "client-wowforever"))]
    table_set_static(state, info, "isActive", Val::Bool(charge_is_active(charge)));
    Ok(1)
}

fn charge_is_active(charge: SpellChargeState) -> bool {
    let recharging = charge.max_charges > 1 && charge.current_charges < charge.max_charges;
    let has_interval = charge.recharge_start > 0.0 && charge.recharge_duration > 0.0;
    recharging && has_interval
}

fn select_recharge_times(charge: SpellChargeState, now: f64) -> Option<(f64, f64, f64)> {
    let active = if cfg!(feature = "retail-12-0-5") || super::c_spell::uses_r17_duration_behavior()
    {
        charge_is_active(charge)
    } else {
        charge.current_charges < charge.max_charges
    };
    if active {
        return Some((
            charge.recharge_start,
            charge.recharge_duration,
            charge.charge_mod_rate,
        ));
    }
    // Forever SpellDocumentation.lua:274 and SpellBookDocumentation.lua:198;
    // R17 confirms supported inactive charge systems return a zero duration object.
    (cfg!(feature = "retail-12-0-5") || super::c_spell::uses_r17_duration_behavior()).then_some((
        now,
        0.0,
        charge.charge_mod_rate,
    ))
}

pub(crate) fn push_charge_duration(state: &mut LuaState, spell_id: Option<u32>) -> LuaResult<u32> {
    let timing = {
        let sim = borrow_state(state)?;
        let now = sim.clock_elapsed().as_secs_f64();
        read_charge_input(&sim, spell_id).and_then(|charge| select_recharge_times(charge, now))
    };
    let Some((start, seconds, rate)) = timing else {
        if super::c_spell::uses_r17_duration_behavior() {
            return Ok(0);
        }
        state.push(Val::Nil);
        return Ok(1);
    };
    push_timed_duration_object_with_rate(state, start, seconds, rate)
}
