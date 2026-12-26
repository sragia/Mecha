//! Changes of the equipment with the item on the cursor.

use std::collections::BTreeSet;

use super::settle::is_fixed_in_combat;
use super::{StagedEquip, ensure_identity, equip_or_confirm};
use crate::c_api::container_inventory::publish_inventory_alerts;
use crate::c_api::item_location::ItemSlot;
use crate::c_api::item_spell::c_equipment_set::{
    ChangedSlots, publish_changes, recompute_equipment_stats, stow_equipped_item,
};
use crate::lua_api::globals::real::cursor_model;
use crate::lua_api::globals::state_backed_queries::dispatch_event_now;
use crate::lua_api::methods::{borrow_state, borrow_state_mut, create_string};
use crate::lua_api::state::{CursorInfo, SimState};
use rilua::LuaResult;
use rilua::vm::state::LuaState;

/// Announce that an equipment slot has another item now, or none.
pub(crate) fn announce_worn_change(state: &mut LuaState, slot: i32) -> LuaResult<()> {
    recompute_equipment_stats(&mut *borrow_state_mut(state)?);
    publish(state, slot, BTreeSet::new())
}

fn publish(state: &mut LuaState, slot: i32, bags: BTreeSet<i32>) -> LuaResult<()> {
    let changes = ChangedSlots {
        bags,
        equipment: BTreeSet::from([slot]),
    };
    publish_changes(state, changes)?;
    let unit = create_string(state, "player");
    dispatch_event_now(state, "UNIT_INVENTORY_CHANGED", &[unit])?;
    publish_inventory_alerts(state)
}

/// Why nothing can leave the slot now: the name of a game error without `ERR_`.
pub(crate) fn refuses_change(sim: &SimState, slot: i32) -> Option<&'static str> {
    is_fixed_in_combat(sim, slot).then_some("NOT_IN_COMBAT")
}

/// Put a worn item into a free bag slot. The cursor holds it.
pub(crate) fn unequip(state: &mut LuaState, worn: i32, target: (i32, i32)) -> LuaResult<()> {
    {
        let mut sim = borrow_state_mut(state)?;
        stow_equipped_item(&mut sim, worn, target);
        sim.inventory_mut().remove_new_item(target);
        recompute_equipment_stats(&mut sim);
    }
    cursor_model::clear(state)?;
    publish(state, worn, BTreeSet::from([target.0]))
}

/// Equip an item in the slot where it was dropped. While a dialog asks about its binding, the held
/// item stays on the cursor.
pub(crate) fn equip_from(state: &mut LuaState, source: ItemSlot, slot: i32) -> LuaResult<()> {
    let staged = {
        let mut sim = borrow_state_mut(state)?;
        let Some(item_id) = source.item_id(&sim) else {
            return Ok(());
        };
        let Some(identity) = ensure_identity(&mut sim, source) else {
            return Ok(());
        };
        if crate::c_api::held_item::held_slot(&sim) == Some(source)
            && let Some(CursorInfo::Item { owned_identity, .. }) = &mut sim.cursor_item
        {
            *owned_identity = Some(identity);
        }
        StagedEquip {
            identity,
            item_id,
            source,
        }
    };
    equip_or_confirm(state, staged, Some(slot))
}

/// Whether the cursor holds the item of this slot, which it locks.
pub(super) fn is_held_at(state: &LuaState, slot: ItemSlot) -> LuaResult<bool> {
    Ok(crate::c_api::held_item::held_slot(&*borrow_state(state)?) == Some(slot))
}
