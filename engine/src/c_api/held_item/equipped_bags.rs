//! The bags of the bag bar: they change places with everything in them.

use super::drops::{Refusal, refuse, store_in_bag};
use crate::c_api::classic_bag_slots::{
    self, BagChange, bag_capacity, equip_bag, is_bag, slot_bag_item, take_bag,
};
use crate::c_api::item_location::ItemSlot;
use crate::c_api::item_spell::cursor_slot_compatibility::bag_fits_container;
use crate::c_api::item_spell::item_equip::is_locked_at;
use crate::c_api::item_upgrade_eligibility::move_bag_observations;
use crate::c_api::new_items::publish_bag_receipt;
use crate::lua_api::globals::inventory_verbs::cancel_cursor_payload;
use crate::lua_api::methods::{borrow_state, borrow_state_mut};
use crate::lua_api::state::SimState;
use rilua::LuaResult;
use rilua::vm::state::LuaState;

/// Drop the held item on the slot of an equipped bag: a bag goes into the slot, and anything else
/// into the bag there.
pub(super) fn drop_on_slot(
    state: &mut LuaState,
    source: ItemSlot,
    bag: i32,
    slot: i32,
) -> LuaResult<()> {
    if source == ItemSlot::Equipment(slot) {
        return cancel_cursor_payload(state).map(drop);
    }
    let (item, locked) = {
        let sim = borrow_state(state)?;
        let locked = is_locked_at(&sim, ItemSlot::Equipment(slot));
        (source.item_id(&sim), locked)
    };
    let Some(item) = item.filter(|_| !locked) else {
        return Ok(());
    };
    if !is_bag(item) {
        return store_in_bag(state, source, bag);
    }
    if !bag_fits_container(item, bag) {
        return refuse(state, wrong_slot(bag));
    }
    match source {
        ItemSlot::Equipment(from) => {
            let other = classic_bag_slots::bag_of_slot(&*borrow_state(state)?, from);
            match other {
                Some(other) => change_places(state, other, bag),
                None => Ok(()),
            }
        }
        ItemSlot::Bag(container, index) => replace(state, (container, index), bag),
    }
}

fn wrong_slot(bag: i32) -> Refusal {
    if sim_inventory::is_reagent_bag_id(bag) {
        "SLOT_ONLY_REAGENTBAG"
    } else {
        "REAGENTBAG_WRONG_SLOT"
    }
}

fn change_places(state: &mut LuaState, from: i32, to: i32) -> LuaResult<()> {
    let refusal = {
        let mut sim = borrow_state_mut(state)?;
        let back = slot_bag_item(&sim, to);
        if back.is_some_and(|bag| !bag_fits_container(bag.item_id, from)) {
            Some(wrong_slot(from))
        } else {
            swap_bags(&mut sim, from, to);
            None
        }
    };
    if let Some(refusal) = refusal {
        return refuse(state, refusal);
    }
    cancel_cursor_payload(state)?;
    for bag in [from, to] {
        let added = slot_bag_item(&*borrow_state(state)?, bag).is_some();
        let change = BagChange {
            removed: true,
            added,
        };
        classic_bag_slots::publish_bag_change(state, bag, change)?;
    }
    Ok(())
}

fn swap_bags(sim: &mut SimState, a: i32, b: i32) {
    let [Some(mut first), Some(mut second)] = [a, b].map(|bag| sim.bag_info.get(&bag).cloned())
    else {
        return;
    };
    std::mem::swap(&mut first.inventory_slot, &mut second.inventory_slot);
    if let [Some(at_first), Some(at_second)] = [second.inventory_slot, first.inventory_slot] {
        let worn = &mut sim.player.equipped_items;
        let items = [worn.remove(&at_first), worn.remove(&at_second)];
        for (slot, item) in [at_second, at_first].into_iter().zip(items) {
            if let Some(item) = item {
                worn.insert(slot, item);
            }
        }
    }
    sim.bag_info.insert(b, first);
    sim.bag_info.insert(a, second);

    let moves: Vec<_> = sim
        .bag_items
        .keys()
        .filter_map(|&(bag, slot)| match bag {
            bag if bag == a => Some(((a, slot), (b, slot))),
            bag if bag == b => Some(((b, slot), (a, slot))),
            _ => None,
        })
        .collect();
    move_bag_observations(sim, &moves);
    let items: Vec<_> = moves
        .iter()
        .filter_map(|&(from, to)| Some((to, sim.inventory_mut().remove_bag_item(from)?)))
        .collect();
    sim.bag_items.extend(items);
}

/// A bag of the inventory goes into the slot, and the one there takes its place. What is inside
/// stays, so the new bag needs a slot for each item.
fn replace(state: &mut LuaState, source: (i32, i32), bag: i32) -> LuaResult<()> {
    let replaced = {
        let mut sim = borrow_state_mut(state)?;
        if has_room_for_contents(&sim, source, bag) {
            let old = slot_bag_item(&sim, bag);
            let new = sim.inventory_mut().remove_bag_item(source);
            if let Some(old) = &old {
                sim.bag_items.insert(source, old.clone());
            }
            if let Some(new) = new {
                equip_bag(&mut sim, bag, new);
            }
            Some(old.is_some())
        } else {
            None
        }
    };
    let Some(removed) = replaced else {
        return refuse(state, "DESTROY_NONEMPTY_BAG");
    };
    cancel_cursor_payload(state)?;
    let change = BagChange {
        removed,
        added: true,
    };
    classic_bag_slots::publish_bag_change(state, bag, change)?;
    publish_bag_receipt(state, source.0)
}

fn has_room_for_contents(sim: &SimState, source: (i32, i32), bag: i32) -> bool {
    let size = sim
        .bag_items
        .get(&source)
        .and_then(|item| bag_capacity(item.item_id))
        .map_or(0, |(size, _)| size);
    let last = sim.bag_items.keys().filter(|slot| slot.0 == bag);
    last.map(|slot| slot.1)
        .max()
        .is_none_or(|last| last <= size)
}

/// Put an equipped bag into a slot of another one. A bag there takes its place on the bag bar.
pub(super) fn unequip(state: &mut LuaState, bag: i32, target: (i32, i32)) -> LuaResult<()> {
    let other = borrow_state(state)?
        .bag_items
        .get(&target)
        .map(|item| item.item_id);
    if let Some(other) = other {
        if !is_bag(other) {
            return refuse(state, "CANT_SWAP");
        }
        if !bag_fits_container(other, bag) {
            return refuse(state, wrong_slot(bag));
        }
        return replace(state, target, bag);
    }
    let taken = if target.0 == bag {
        None
    } else {
        take_bag(&mut *borrow_state_mut(state)?, bag)
    };
    let Some(item) = taken else {
        return refuse(state, "BAG_IN_BAG");
    };
    borrow_state_mut(state)?.bag_items.insert(target, item);
    cancel_cursor_payload(state)?;
    let change = BagChange {
        removed: true,
        added: false,
    };
    classic_bag_slots::publish_bag_change(state, bag, change)?;
    publish_bag_receipt(state, target.0)
}
