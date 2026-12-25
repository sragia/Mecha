//! The cooldowns that a cast starts. See `docs/specs/spell-recovery.md`.

use crate::c_api::charge_state::{
    SpellChargeState, restore_all_charges, restore_charges, spend_charge, store_recovered_charges,
};
use crate::client_profile::{ACTIVE, ClientProfile};
use crate::lua_api::SimState;
use crate::lua_api::game_data::SpellCooldownState;
use crate::lua_api::script_helpers::fire_named_event_state;
use crate::spell_recovery::{
    category_cooldown, cooldown_categories, hasted_global_cooldown_ms, own_cooldown_ms,
};
use rilua::Val;
use rilua::vm::state::LuaState;

/// The changes that one drain of the event queue publishes: each event once, however many casts and
/// recoveries caused it. VERIFIED for `ACTIONBAR_UPDATE_COOLDOWN` on Retail and Mists (clean room
/// answer 156, item 6). INFERRED: one start of a cast and one tick are one drain.
#[derive(Default)]
pub(crate) struct CooldownNotice {
    charges: bool,
    /// The spells whose cooldown started; nothing for a change without a spell.
    sources: Vec<Option<u32>>,
}

impl CooldownNotice {
    /// VERIFIED on Retail and Mists (item 5): the notice of a restored charge names no spell.
    /// INFERRED for a global cooldown that a cancelled cast gives back.
    pub(crate) fn without_spell() -> Self {
        Self {
            sources: vec![None],
            ..Self::default()
        }
    }

    pub(crate) fn start_global_cooldown(&mut self, sim: &mut SimState, spell_id: u32) {
        let haste = sim.player.stats.haste_pct();
        if let Some(millis) = hasted_global_cooldown_ms(spell_id, haste).filter(|time| *time > 0.0)
        {
            let now = sim.clock_elapsed().as_secs_f64();
            sim.gcd = Some((now, millis / 1000.0));
            self.add_source(Some(spell_id));
        }
    }

    /// Start the cooldown of the spell, the recovery of its charge, and the cooldown of its
    /// category on all spells of the category.
    pub(crate) fn start_spell_cooldowns(&mut self, sim: &mut SimState, spell_id: u32) {
        if spend_charge(sim, spell_id) {
            self.charges = true;
            self.add_source(Some(spell_id));
        }
        let own = own_cooldown_ms(spell_id);
        if own > 0 {
            start_cooldown(sim, spell_id, own);
            self.add_source(Some(spell_id));
        }
        if let Some((millis, members)) = category_cooldown(spell_id) {
            for member in members {
                start_cooldown(sim, member, millis);
            }
            self.add_source(Some(spell_id));
        }
    }

    /// The host gives a spell a cooldown of its own; none for 0 seconds.
    pub(crate) fn supply_cooldown(&mut self, sim: &mut SimState, spell_id: u32, duration: f64) {
        restore_charges(sim, spell_id);
        if duration > 0.0 {
            let start = sim.clock_elapsed().as_secs_f64();
            sim.spell_cooldowns
                .insert(spell_id, SpellCooldownState { start, duration });
        } else {
            sim.spell_cooldowns.remove(&spell_id);
        }
        self.add_source(Some(spell_id));
    }

    /// Everything is ready again, and no cast waits. Tells about it only if something was not.
    pub(crate) fn clear_all(&mut self, sim: &mut SimState) {
        sim.queued_cast = None;
        let spent = |charges: &SpellChargeState| charges.current_charges < charges.max_charges;
        self.charges = sim.spell_charges.values().any(spent);
        let ran = self.charges || !sim.spell_cooldowns.is_empty() || sim.gcd.is_some();
        restore_all_charges(sim);
        sim.spell_cooldowns.clear();
        sim.gcd = None;
        if ran {
            self.add_source(None);
        }
    }

    /// Store the charges that came back until now.
    pub(crate) fn recover_charges(&mut self, sim: &mut SimState) {
        if store_recovered_charges(sim) {
            self.charges = true;
            self.add_source(None);
        }
    }

    fn add_source(&mut self, source: Option<u32>) {
        if !self.sources.contains(&source) {
            self.sources.push(source);
        }
    }

    /// Send the events. VERIFIED on Retail and Mists (item 5): this order. UNKNOWN: if
    /// `SPELL_UPDATE_USABLE` follows a change of the charges; the simulator does not send it.
    pub(crate) fn publish(self, state: &mut LuaState) {
        if self.sources.is_empty() {
            return;
        }
        fire_named_event_state(state, "ACTIONBAR_UPDATE_COOLDOWN", &[]);
        if self.charges {
            fire_named_event_state(state, "SPELL_UPDATE_CHARGES", &[]);
        }
        for source in self.sources {
            fire_named_event_state(state, "SPELL_UPDATE_COOLDOWN", &cooldown_event_args(source));
        }
    }
}

/// `spellID, baseSpellID, category, startRecoveryCategory` of `SPELL_UPDATE_COOLDOWN`, and a fifth
/// value of the Retail clients. An absent value is nil. VERIFIED on Retail and Mists (item 5); the
/// other clients follow their documentation. The simulator names no base spell.
fn cooldown_event_args(source: Option<u32>) -> Vec<Val> {
    let count = match ACTIVE {
        ClientProfile::Wrath => return Vec::new(),
        ClientProfile::Mists | ClientProfile::Era | ClientProfile::Anniversary => 4,
        ClientProfile::Retail | ClientProfile::Ptr | ClientProfile::WowForever => 5,
    };
    let mut args = vec![Val::Nil; count];
    if let Some(spell_id) = source {
        let (category, start_recovery_category) = cooldown_categories(spell_id);
        args[0] = Val::Num(f64::from(spell_id));
        args[2] = Val::Num(f64::from(category));
        args[3] = Val::Num(f64::from(start_recovery_category));
    }
    args
}

/// A running cooldown that ends later stays.
fn start_cooldown(sim: &mut SimState, spell_id: u32, millis: u32) {
    let start = sim.clock_elapsed().as_secs_f64();
    let duration = f64::from(millis) / 1000.0;
    let ends_later = sim
        .spell_cooldowns
        .get(&spell_id)
        .is_some_and(|running| running.start + running.duration > start + duration);
    if !ends_later {
        sim.spell_cooldowns
            .insert(spell_id, SpellCooldownState { start, duration });
    }
}
