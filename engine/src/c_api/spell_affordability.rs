//! The power that a spell costs, compared with the power pools of the player.

use crate::lua_api::SimState;
use crate::lua_api::globals::spellbook_data;
use crate::spell_power::SpellPowerCost;

/// The power pool that pays with health.
const HEALTH_POWER_TYPE: i32 = -2;

const MANA_POWER_TYPE: i8 = 0;

/// The costs that apply to the player now.
pub(crate) fn applicable_costs(
    sim: &SimState,
    spell_id: u32,
) -> impl Iterator<Item = &'static SpellPowerCost> + '_ {
    crate::spell_power::get_spell_power(spell_id)
        .into_iter()
        .flatten()
        .filter(move |cost| cost_applies(sim, cost))
}

/// Not a cost of another specialization or form.
pub(crate) fn cost_applies(sim: &SimState, cost: &SpellPowerCost) -> bool {
    cost.required_aura_id == 0 || has_required_aura(sim, cost)
}

/// SpellSharedDocumentation.lua, `hasRequiredAura`: false also when the cost requires none.
pub(crate) fn has_required_aura(sim: &SimState, cost: &SpellPowerCost) -> bool {
    let required = cost.required_aura_id;
    let mut buffs = sim.player.buffs.iter();
    required != 0
        && (buffs.any(|aura| aura.spell_id as u32 == required)
            || spellbook_data::has_passive_aura(sim, required))
}

/// The player has too little of a power that the spell needs, or none of it.
pub(crate) fn insufficient_power(sim: &SimState, spell_id: u32) -> bool {
    applicable_costs(sim, spell_id).any(|cost| {
        let current = power_pool(sim, cost.power_type).map_or(0, |(current, _)| current);
        current < min_cost_points(sim, cost)
    })
}

/// The current and maximum power of a type, or nothing if the simulator holds no such pool.
pub(crate) fn power_pool(sim: &SimState, power_type: i8) -> Option<(i32, i32)> {
    let power_type = i32::from(power_type);
    let player = &sim.player;
    if power_type == HEALTH_POWER_TYPE {
        return Some((player.health, player.health_max));
    }
    if player.power_type == power_type {
        return Some((player.power, player.power_max));
    }
    player
        .secondary_powers
        .get(&power_type)
        .map(|pool| (pool.current, pool.max))
}

/// The lowest price of the spell in displayed points. VERIFIED on Retail, Mists and Forever (clean
/// room answer 147, item 4): each part is divided and cut to an integer before the sum.
pub(crate) fn min_cost_points(sim: &SimState, cost: &SpellPowerCost) -> i32 {
    let base_maximum = if cost.power_type == MANA_POWER_TYPE {
        base_mana(sim)
    } else {
        maximum_power(sim, cost.power_type)
    };
    cost.mana_cost / crate::spell_power::units_per_point(cost.power_type)
        + percentage(base_maximum, cost.cost_pct)
        + percentage(maximum_power(sim, cost.power_type), cost.cost_max_pct)
}

/// The price with the optional part.
pub(crate) fn total_cost_points(sim: &SimState, cost: &SpellPowerCost) -> i32 {
    let units = crate::spell_power::units_per_point(cost.power_type);
    min_cost_points(sim, cost) + cost.optional_cost.max(0) / units
}

/// The native client takes the percentage from the base mana (INFERRED, item 4). The simulator has
/// no base mana, so the maximum mana replaces it.
fn base_mana(sim: &SimState) -> i32 {
    maximum_power(sim, MANA_POWER_TYPE)
}

fn maximum_power(sim: &SimState, power_type: i8) -> i32 {
    power_pool(sim, power_type).map_or(0, |(_, maximum)| maximum)
}

fn percentage(maximum: i32, percent: f32) -> i32 {
    (maximum as f32 * percent / 100.0) as i32
}
