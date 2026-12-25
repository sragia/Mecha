//! `SpellPowerCostInfo` for `C_Spell.GetSpellPowerCost` and the spell book. `spell_affordability`
//! has the amounts.
use super::spell_affordability::{has_required_aura, min_cost_points, total_cost_points};
use crate::c_api::helpers::set_table_array;
use crate::lua_api::methods::{borrow_state, create_string, create_table, table_set_static};
use crate::spell_power::{SpellPowerCost, get_spell_power, power_type_name, units_per_point};
use rilua::vm::state::LuaState;
use rilua::{LuaResult, Val};

pub(crate) use super::spell_affordability::insufficient_power;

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
        let info = push_cost(state, cost)?;
        set_table_array(state, table, index as i64 + 1, info);
    }
    Ok(1)
}

fn push_cost(state: &mut LuaState, cost: &SpellPowerCost) -> LuaResult<Val> {
    let (minimum, total, has_required_aura) = {
        let sim = borrow_state(state)?;
        (
            min_cost_points(&sim, cost),
            total_cost_points(&sim, cost),
            has_required_aura(&sim, cost),
        )
    };
    let units = f64::from(units_per_point(cost.power_type));
    let info = create_table(state);
    let name = create_string(state, power_type_name(cost.power_type));
    table_set_static(state, info, "name", name);
    for (field, value) in [
        ("type", f64::from(cost.power_type)),
        ("cost", f64::from(total)),
        ("minCost", f64::from(minimum)),
        ("costPercent", f64::from(cost.cost_pct)),
        ("costPerSec", f64::from(cost.cost_per_sec) / units),
        ("requiredAuraID", f64::from(cost.required_aura_id)),
    ] {
        table_set_static(state, info, field, Val::Num(value));
    }
    table_set_static(state, info, "hasRequiredAura", Val::Bool(has_required_aura));
    Ok(info)
}
