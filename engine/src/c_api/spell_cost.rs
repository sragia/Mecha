//! What a spell costs, for `C_Spell.GetSpellPowerCost` and the spell book.
use crate::c_api::helpers::set_table_array;
use crate::lua_api::SimState;
use crate::lua_api::globals::spellbook_data;
use crate::lua_api::methods::{borrow_state, create_string, create_table, table_set_static};
use crate::spell_power::{SpellPowerCost, get_spell_power, power_type_name, units_per_point};
use rilua::vm::state::LuaState;
use rilua::{LuaResult, Val};

/// Power type of costs that the caster pays with health.
const HEALTH: i32 = -2;

/// Cost without the optional part, in the units that the interface shows.
pub(crate) fn minimum(sim: &SimState, cost: &SpellPowerCost) -> i32 {
    if cost.mana_cost > 0 {
        return cost.mana_cost / units_per_point(cost.power_type);
    }
    let (_, maximum) = power_pool(sim, cost.power_type.into());
    (maximum as f32 * cost.cost_pct / 100.0).round() as i32
}

/// Not a cost of another specialization or form.
pub(crate) fn applies(sim: &SimState, cost: &SpellPowerCost) -> bool {
    cost.required_aura_id == 0 || has_required_aura(sim, cost)
}

/// How many units of the client's tables the interface shows as one.
#[cfg(feature = "retail-12-2-0")]
pub(crate) fn units(cost: &SpellPowerCost) -> i32 {
    units_per_point(cost.power_type)
}

/// SpellSharedDocumentation.lua, `hasRequiredAura`: false also when the cost requires none.
fn has_required_aura(sim: &SimState, cost: &SpellPowerCost) -> bool {
    let required = cost.required_aura_id;
    let mut buffs = sim.player.buffs.iter();
    required != 0
        && (buffs.any(|aura| aura.spell_id as u32 == required)
            || spellbook_data::has_passive_aura(sim, required))
}

fn power_pool(sim: &SimState, power_type: i32) -> (i32, i32) {
    let player = &sim.player;
    if power_type == HEALTH {
        return (player.health, player.health_max);
    }
    if player.power_type == power_type {
        return (player.power, player.power_max);
    }
    player
        .secondary_powers
        .get(&power_type)
        .map_or((0, 0), |pool| (pool.current, pool.max))
}

/// The player has too little of a power that the spell needs.
pub(crate) fn insufficient_power(sim: &SimState, spell_id: u32) -> bool {
    get_spell_power(spell_id)
        .unwrap_or(&[])
        .iter()
        .filter(|cost| applies(sim, cost))
        .any(|cost| power_pool(sim, cost.power_type.into()).0 < minimum(sim, cost))
}

/// Pushes `SpellPowerCostInfo[]`, or nil for a spell without costs.
pub(crate) fn push_costs(state: &mut LuaState, spell_id: u32) -> LuaResult<u32> {
    let costs = get_spell_power(spell_id).unwrap_or(&[]);
    if costs.is_empty() {
        state.push(Val::Nil);
        return Ok(1);
    }
    let table = create_table(state);
    state.push(table);
    for (index, cost) in costs.iter().enumerate() {
        let (minimum, has_required_aura) = {
            let sim = borrow_state(state)?;
            (minimum(&sim, cost), has_required_aura(&sim, cost))
        };
        let units = units_per_point(cost.power_type);
        let info = create_table(state);
        let name = create_string(state, power_type_name(cost.power_type));
        table_set_static(state, info, "name", name);
        for (field, value) in [
            ("type", f64::from(cost.power_type)),
            (
                "cost",
                f64::from(minimum + cost.optional_cost.max(0) / units),
            ),
            ("minCost", f64::from(minimum)),
            ("costPercent", f64::from(cost.cost_pct)),
            (
                "costPerSec",
                f64::from(cost.cost_per_sec) / f64::from(units),
            ),
            ("requiredAuraID", f64::from(cost.required_aura_id)),
        ] {
            table_set_static(state, info, field, Val::Num(value));
        }
        table_set_static(state, info, "hasRequiredAura", Val::Bool(has_required_aura));
        set_table_array(state, table, index as i64 + 1, info);
    }
    Ok(1)
}
