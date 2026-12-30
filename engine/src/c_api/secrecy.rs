//! When restricted data is secret: the `SecretWhen*` and `SecretIn*` predicates of
//! `SecretPredicatesDocumentation.lua`, answered from the restriction state.
//!
//! `C_Secrets` reports them and `lua_api::secret_boundary` applies them to the results
//! of the documented functions.

use super::restricted_actions::{chat_messaging_locked_down, restriction_kind_active};
use super::unit_aura_access;
use crate::lua_api::globals::real::instanced_identity::identity_is_secret_on_map;
use crate::lua_api::globals::unit_misc::{
    existing_guid_for_unit, normalize_unit_token, unit_is_player_controlled,
};
use crate::lua_api::globals::utility_system_spell::unit_power_type_and_max;
use crate::lua_api::methods::borrow_state;
use crate::lua_api::state::SimState;
use rilua::LuaResult;
use rilua::vm::state::LuaState;

/// `Enum.AddOnRestrictionType`.
#[derive(Clone, Copy)]
enum Restriction {
    Combat = 0,
    PvPMatch = 3,
    Map = 4,
}

fn restricted(sim: &SimState, kind: Restriction) -> bool {
    restriction_kind_active(sim, kind as usize)
}

/// One documented predicate.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Predicate {
    ActivePvPMatch,
    ChatMessagingLockdown,
    Combat,
    Cooldowns,
    LossOfControl,
    RestrictedMap,
    SpellAura,
    TotemSlot,
    UnitComparison,
    UnitHealthMax,
    /// Not documented as predicates: `UnitGetIncomingHeals` and `UnitStagger`.
    UnitIncomingHeals,
    UnitStagger,
    UnitIdentity,
    UnitName,
    UnitPossession,
    UnitPower,
    UnitPowerMax,
    UnitPredictedPowerCost,
    UnitSpellCast,
    UnitStats,
}

/// What a call asks about.
#[derive(Debug, Default)]
pub(crate) struct Subject {
    /// Unit tokens and GUIDs among the arguments.
    pub units: Vec<String>,
    pub power_type: Option<i32>,
    pub spell: Option<i32>,
}

pub(crate) fn is_secret(
    state: &LuaState,
    predicate: Predicate,
    subject: &Subject,
) -> LuaResult<bool> {
    let first = subject.units.first().map_or("player", String::as_str);
    if predicate == Predicate::SpellAura {
        return match subject.spell {
            Some(spell) => unit_aura_access::spell_keyed_aura_is_secret(state, spell),
            None => unit_aura_access::auras_restricted(state),
        };
    }
    if matches!(predicate, Predicate::TotemSlot | Predicate::UnitPossession) {
        // A unit under the player's direct control is exempt; totems have no unit.
        let own = predicate == Predicate::UnitPossession && is_own_unit(state, first)?;
        return Ok(!own && unit_aura_access::auras_restricted(state)?);
    }
    if matches!(
        predicate,
        Predicate::UnitPower | Predicate::UnitPredictedPowerCost
    ) {
        return Ok(
            (predicate == Predicate::UnitPredictedPowerCost && !is_own_unit(state, first)?)
                || power_is_secret(state, first, subject.power_type),
        );
    }
    if predicate == Predicate::UnitPowerMax {
        let (power_type, _) = unit_power_type_and_max(state, first, subject.power_type);
        return Ok(!power_type_is_never_secret(power_type) && !is_known_own_unit(state, first)?);
    }
    if predicate == Predicate::UnitSpellCast {
        return Ok(!is_known_own_unit(state, first)?);
    }
    if predicate == Predicate::UnitHealthMax {
        let exists = existing_guid_for_unit(&*borrow_state(state)?, first).is_some();
        return Ok(exists && !is_known_own_unit(state, first)?);
    }
    // MEASURED (12.2.0.71601, `unit-secrets.*`): the stagger of the player is public, also behind
    // `targettarget`, and secret for every other unit, also outside of combat.
    if predicate == Predicate::UnitStagger {
        return Ok(!is_known_own_unit(state, first)?);
    }
    if predicate == Predicate::UnitIncomingHeals {
        return incoming_heals_are_secret(state, first);
    }
    let sim = borrow_state(state)?;
    Ok(match predicate {
        Predicate::ActivePvPMatch => restricted(&sim, Restriction::PvPMatch),
        Predicate::ChatMessagingLockdown => chat_messaging_locked_down(&sim),
        Predicate::Combat => restricted(&sim, Restriction::Combat),
        Predicate::Cooldowns => {
            !subject.spell.is_some_and(cooldown_is_never_secret) && cooldowns_restricted(&sim)
        }
        // Spectators and commentators of a PvP match are exempt; they are not modelled.
        Predicate::LossOfControl => true,
        Predicate::RestrictedMap => restricted(&sim, Restriction::Map),
        Predicate::UnitComparison => {
            restricted(&sim, Restriction::Map) && subject.units.iter().any(|unit| is_compound(unit))
        }
        Predicate::UnitIdentity => subject.units.iter().any(|unit| identity(&sim, unit)),
        Predicate::UnitStats => unit_stats_restricted(&sim),
        Predicate::UnitName => subject.units.iter().any(|unit| {
            identity(&sim, unit)
                && !(restricted(&sim, Restriction::PvPMatch)
                    && unit_is_player_controlled(&sim, unit))
        }),
        _ => unreachable!("answered above"),
    })
}

/// The host says so, or a restriction that also covers auras is active.
pub(crate) fn cooldowns_restricted(sim: &SimState) -> bool {
    super::charge_state::cooldowns_are_restricted(sim)
        || unit_aura_access::aura_secrecy_policy_active(sim)
}

/// Measured in 12.2.0.71601: together with auras and cooldowns, in combat also in the open world.
/// The state's own flag is a host input that adds to it.
pub(crate) fn unit_stats_restricted(sim: &SimState) -> bool {
    sim.unit_stats_restricted || unit_aura_access::aura_secrecy_policy_active(sim)
}

/// The client's per-spell flags are not published. The global cooldown is public in combat
/// (measured in 12.2.0.71601); every other spell is INFERRED to follow the restrictions.
pub(crate) fn cooldown_is_never_secret(spell: i32) -> bool {
    const GLOBAL_COOLDOWN: i32 = 61304;
    spell == GLOBAL_COOLDOWN
}

/// Secret if any unit in the chain of a compound token such as `boss1target` is.
fn identity(sim: &SimState, unit: &str) -> bool {
    let normalized = if unit.contains('-') {
        unit.into()
    } else {
        normalize_unit_token(unit)
    };
    let mut unit = normalized.as_ref();
    let on_restricted_map =
        sim.instance_identity.on_instanced_map || restricted(sim, Restriction::Map);
    loop {
        if identity_is_secret_on_map(sim, unit, on_restricted_map) {
            return true;
        }
        match unit.strip_suffix("target") {
            Some(base) if !base.is_empty() => unit = base,
            _ => return false,
        }
    }
}

fn is_compound(unit: &str) -> bool {
    unit.strip_suffix("target")
        .is_some_and(|base| !base.is_empty())
}

/// The player, or a unit that belongs to the player or is controlled by the player.
fn is_own_unit(state: &LuaState, unit: &str) -> LuaResult<bool> {
    let sim = borrow_state(state)?;
    let unit = normalize_unit_token(unit);
    if matches!(unit.as_ref(), "player" | "pet" | "vehicle") {
        return Ok(true);
    }
    Ok(existing_guid_for_unit(&sim, &unit).is_some_and(|guid| {
        existing_guid_for_unit(&sim, "player").as_deref() == Some(guid.as_str())
            || sim.player_owned_or_controlled_unit_guids.contains(&guid)
    }))
}

/// MEASURED (12.2.0.71601, `unit-secrets.*`): secret for the player, not for a creature as target
/// or nameplate; `unit.absent` has a plain nil. INFERRED: secret for every unit of a player,
/// which includes pets.
fn incoming_heals_are_secret(state: &LuaState, unit: &str) -> LuaResult<bool> {
    let sim = borrow_state(state)?;
    let unit = normalize_unit_token(unit);
    let exists = existing_guid_for_unit(&sim, &unit).is_some();
    Ok(exists && unit_is_player_controlled(&sim, &unit))
}

/// Measured in 12.2.0.71601: maxima and casts of other units are secret, also of players in
/// the group and outside of combat. The player is no exception behind a token that does not
/// tell who it is, such as `targettarget` in a dungeon.
fn is_known_own_unit(state: &LuaState, unit: &str) -> LuaResult<bool> {
    Ok(is_own_unit(state, unit)? && !identity(&*borrow_state(state)?, unit))
}

fn power_is_secret(state: &LuaState, unit: &str, power_type: Option<i32>) -> bool {
    let (power_type, max) = unit_power_type_and_max(state, unit, power_type);
    (max > 0 || is_alternate_power(power_type)) && !power_type_is_never_secret(power_type)
}

/// `Alternate`, `AlternateQuest`, `AlternateEncounter` and `AlternateMount`: the client
/// answers a secret amount for these also when the player has no such bar.
pub(crate) fn is_alternate_power(power_type: i32) -> bool {
    matches!(power_type, 10 | 23..=25)
}

/// `C_Secrets.GetPowerTypeSecrecy` of 12.2.0.71601 for every power type.
pub(crate) fn power_type_is_never_secret(power_type: i32) -> bool {
    const COMBO_POINTS: i32 = 4;
    const RUNES: i32 = 5;
    const SOUL_SHARDS: i32 = 7;
    const HOLY_POWER: i32 = 9;
    const CHI: i32 = 12;
    const ARCANE_CHARGES: i32 = 16;
    const ESSENCE: i32 = 19;
    matches!(
        power_type,
        COMBO_POINTS | RUNES | SOUL_SHARDS | HOLY_POWER | CHI | ARCANE_CHARGES | ESSENCE
    )
}
