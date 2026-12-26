//! Clicks on slots of the bags and of the character: take an item up, or drop the held one.
//!
//! INFERRED where nothing else is said: the simulator answers at once, while a server needs a
//! moment, in which the client locks both slots.

use std::collections::BTreeSet;

use super::equipped_bags;
use super::{held_slot, hold};
use crate::c_api::classic_bag_slots::bag_of_slot;
use crate::c_api::container_inventory::{matching_stack_room, read_cursor_bag_item};
use crate::c_api::item_location::ItemSlot;
use crate::c_api::item_spell::cursor_slot_compatibility::{auto_equip_slot, equipment_slots};
use crate::c_api::item_spell::item_equip::{self, is_locked_at};
use crate::c_api::item_upgrade_eligibility::move_bag_observations;
use crate::c_api::new_items::publish_bag_receipts;
use crate::lua_api::globals::inventory_verbs::cancel_cursor_payload;
use crate::lua_api::globals::missing_surface::professions::primary_profession_skill_lines;
use crate::lua_api::globals::state_backed_queries::dispatch_named_game_error;
use crate::lua_api::methods::{borrow_state, borrow_state_mut};
use crate::lua_api::state::{CursorInfo, SimState};
use rilua::LuaResult;
use rilua::vm::state::LuaState;
use sim_inventory::BagItem;

/// The name of a game error without `ERR_`.
pub(super) type Refusal = &'static str;

/// `PickupContainerItem`. `false`: the cursor holds an item that has no slot of its own, such as
/// one of the guild bank, which the shared transfer drops.
pub(crate) fn click_bag_slot(state: &mut LuaState, target: (i32, i32)) -> LuaResult<bool> {
    let slot = ItemSlot::Bag(target.0, target.1);
    match held_or_shared(state)? {
        Cursor::Shared => return Ok(false),
        Cursor::Free => hold(state, slot, None)?,
        Cursor::Holds(source) => drop_in_bag(state, source, target)?,
    }
    Ok(true)
}

/// `PickupInventoryItem` and `PickupBagFromSlot`; the result is that of [`click_bag_slot`].
pub(crate) fn click_equipment_slot(state: &mut LuaState, slot: i32) -> LuaResult<bool> {
    match held_or_shared(state)? {
        Cursor::Shared => return Ok(false),
        Cursor::Free => hold(state, ItemSlot::Equipment(slot), None)?,
        Cursor::Holds(source) => drop_on_equipment_slot(state, source, slot)?,
    }
    Ok(true)
}

/// `EquipCursorItem`; without a slot `AutoEquipCursorItem`. The result is that of
/// [`click_bag_slot`].
pub(crate) fn equip_held(state: &mut LuaState, slot: Option<i32>) -> LuaResult<bool> {
    let source = match held_or_shared(state)? {
        Cursor::Shared => return Ok(false),
        Cursor::Free => return Ok(true),
        Cursor::Holds(source) => source,
    };
    let slot = match slot {
        Some(slot) => Some(slot),
        None => auto_equip_slot(state)?,
    };
    match slot {
        Some(slot) => drop_on_equipment_slot(state, source, slot)?,
        None => refuse(state, "NOT_EQUIPPABLE")?,
    }
    Ok(true)
}

/// `PutItemInBackpack` and `PutItemInBag` for an item that is not a bag: the first free slot.
/// `None` is the result of [`click_bag_slot`] that the shared verb does it.
pub(crate) fn store_held(state: &mut LuaState, bag: i32) -> LuaResult<Option<bool>> {
    match held_or_shared(state)? {
        Cursor::Shared => Ok(None),
        Cursor::Free => Ok(Some(false)),
        Cursor::Holds(source) => store_in_bag(state, source, bag).map(|()| Some(true)),
    }
}

/// `PutItemInBag` on the slot of an equipped bag; the result is that of [`store_held`].
pub(crate) fn put_in_bag_slot(state: &mut LuaState, slot: i32) -> LuaResult<Option<bool>> {
    let source = match held_or_shared(state)? {
        Cursor::Shared => return Ok(None),
        Cursor::Free => return Ok(Some(false)),
        Cursor::Holds(source) => source,
    };
    let bag = bag_of_slot(&*borrow_state(state)?, slot);
    if let Some(bag) = bag {
        equipped_bags::drop_on_slot(state, source, bag, slot)?;
    }
    Ok(Some(true))
}

/// `SplitContainerItem`: the slot shows the whole stack until the part has another place.
/// Always `true`: the shared verb has nothing left to do.
pub(crate) fn split(state: &mut LuaState, source: (i32, i32), amount: i32) -> LuaResult<bool> {
    let splits = {
        let sim = borrow_state(state)?;
        let count = sim.bag_items.get(&source).map(|item| item.stack_count);
        sim.cursor_item.is_none() && count.is_some_and(|count| (1..count).contains(&amount))
    };
    if splits {
        hold(state, ItemSlot::Bag(source.0, source.1), Some(amount))?;
    }
    Ok(true)
}

enum Cursor {
    Free,
    Holds(ItemSlot),
    /// An item that has left its slot, as in the shared verbs.
    Shared,
}

fn held_or_shared(state: &LuaState) -> LuaResult<Cursor> {
    let sim = borrow_state(state)?;
    Ok(match held_slot(&sim) {
        Some(slot) => Cursor::Holds(slot),
        None if read_cursor_bag_item(&sim).is_some() => Cursor::Shared,
        None => Cursor::Free,
    })
}

/// The item goes back to its slot, with the game's message.
pub(super) fn refuse(state: &mut LuaState, refusal: Refusal) -> LuaResult<()> {
    cancel_cursor_payload(state)?;
    dispatch_named_game_error(
        state,
        &format!("LE_GAME_ERR_{refusal}"),
        &format!("ERR_{refusal}"),
    )
}

pub(super) fn drop_in_bag(
    state: &mut LuaState,
    source: ItemSlot,
    target: (i32, i32),
) -> LuaResult<()> {
    let slot = ItemSlot::Bag(target.0, target.1);
    if source == slot {
        return cancel_cursor_payload(state).map(drop);
    }
    let reachable = {
        let sim = borrow_state(state)?;
        (1..=sim.inventory().bag_num_slots(target.0)).contains(&target.1)
            && !is_locked_at(&sim, slot)
    };
    if !reachable {
        return Ok(());
    }
    match source {
        ItemSlot::Bag(bag, index) => move_between_bags(state, (bag, index), target),
        ItemSlot::Equipment(worn) => {
            let bag = bag_of_slot(&*borrow_state(state)?, worn);
            match bag {
                Some(bag) => equipped_bags::unequip(state, bag, target),
                None => take_off(state, worn, target),
            }
        }
    }
}

fn move_between_bags(
    state: &mut LuaState,
    source: (i32, i32),
    target: (i32, i32),
) -> LuaResult<()> {
    let moved = {
        let mut sim = borrow_state_mut(state)?;
        let count = match sim.cursor_item {
            Some(CursorInfo::Item { stack_count, .. }) => stack_count,
            _ => return Ok(()),
        };
        move_stack(&mut sim, source, count, target)
    };
    if let Err(refusal) = moved {
        return refuse(state, refusal);
    }
    cancel_cursor_payload(state)?;
    publish_bag_receipts(state, BTreeSet::from([source.0, target.0]))
}

/// Move `count` items of a stack. An equal stack takes what it has room for, and another item
/// changes places.
fn move_stack(
    sim: &mut SimState,
    source: (i32, i32),
    count: i32,
    target: (i32, i32),
) -> Result<(), Refusal> {
    let Some(stack) = sim.bag_items.get(&source).cloned() else {
        return Ok(());
    };
    let count = count.min(stack.stack_count);
    let is_part = count < stack.stack_count;
    bag_takes(sim, target.0, stack.item_id)?;
    let Some(there) = sim.bag_items.get(&target).cloned() else {
        if is_part {
            shrink(sim, source, count);
            let part = BagItem {
                owned_identity: None,
                stack_count: count,
                ..stack
            };
            sim.bag_items.insert(target, part);
        } else {
            exchange(sim, source, target);
        }
        return Ok(());
    };
    let held = BagItem {
        stack_count: count,
        ..stack
    };
    match matching_stack_room(sim, &held, &there) {
        Some(room) if room > 0 => {
            let moved = count.min(room);
            shrink(sim, source, moved);
            if let Some(there) = sim.bag_items.get_mut(&target) {
                there.stack_count += moved;
            }
            Ok(())
        }
        _ if is_part => Err("SPLIT_FAILED"),
        _ => {
            bag_takes(sim, source.0, there.item_id)?;
            exchange(sim, source, target);
            Ok(())
        }
    }
}

fn shrink(sim: &mut SimState, slot: (i32, i32), count: i32) {
    let Some(stack) = sim.bag_items.get_mut(&slot) else {
        return;
    };
    stack.stack_count -= count;
    if stack.stack_count <= 0 {
        sim.inventory_mut().remove_bag_item(slot);
    }
}

/// Two slots change their items; one of them may be empty.
fn exchange(sim: &mut SimState, source: (i32, i32), target: (i32, i32)) {
    move_bag_observations(sim, &[(source, target), (target, source)]);
    let from_source = sim.inventory_mut().remove_bag_item(source);
    let from_target = sim.inventory_mut().remove_bag_item(target);
    if let Some(item) = from_source {
        sim.bag_items.insert(target, item);
    }
    if let Some(item) = from_target {
        sim.bag_items.insert(source, item);
    }
}

/// The reagent bag takes reagents only.
pub(super) fn bag_takes(sim: &SimState, bag: i32, item_id: u32) -> Result<(), Refusal> {
    let refused = sim_inventory::is_reagent_bag_id(bag)
        && !crate::c_api::item_spell::is_reagent(sim, item_id);
    if refused {
        Err("REAGENTBAG_ITEM_TYPE")
    } else {
        Ok(())
    }
}

/// Into an empty slot, or for something else that can be worn there.
fn take_off(state: &mut LuaState, worn: i32, target: (i32, i32)) -> LuaResult<()> {
    let primaries = primary_profession_skill_lines(state);
    let (other, refusal) = {
        let sim = borrow_state(state)?;
        let other = sim.bag_items.get(&target).map(|item| item.item_id);
        let item = ItemSlot::Equipment(worn).item_id(&sim);
        let refused_by_bag = item.and_then(|item| bag_takes(&sim, target.0, item).err());
        let refusal = refused_by_bag.or_else(|| match other {
            Some(other) => {
                let fits = equipment_slots(&sim, other, primaries).any(|slot| slot == worn);
                (!fits).then_some("CANT_SWAP")
            }
            None => item_equip::refuses_change(&sim, worn),
        });
        (other, refusal)
    };
    if let Some(refusal) = refusal {
        return refuse(state, refusal);
    }
    if other.is_none() {
        return item_equip::unequip(state, worn, target);
    }
    cancel_cursor_payload(state)?;
    item_equip::equip_from(state, ItemSlot::Bag(target.0, target.1), worn)
}

fn drop_on_equipment_slot(state: &mut LuaState, source: ItemSlot, slot: i32) -> LuaResult<()> {
    if source == ItemSlot::Equipment(slot) {
        return cancel_cursor_payload(state).map(drop);
    }
    let bag = bag_of_slot(&*borrow_state(state)?, slot);
    if let Some(bag) = bag {
        return equipped_bags::drop_on_slot(state, source, bag, slot);
    }
    let primaries = primary_profession_skill_lines(state);
    let refusal = {
        let sim = borrow_state(state)?;
        let Some(item) = source.item_id(&sim) else {
            return Ok(());
        };
        let wearable = sim
            .item_kind(item)
            .is_some_and(|kind| kind.inventory_type != 0);
        if !wearable {
            Some("NOT_EQUIPPABLE")
        } else if !equipment_slots(&sim, item, primaries).any(|fits| fits == slot) {
            Some("WRONG_SLOT")
        } else {
            None
        }
    };
    match refusal {
        Some(refusal) => refuse(state, refusal),
        None => item_equip::equip_from(state, source, slot),
    }
}

/// INFERRED from `EquipmentManager_PutItemInInventory`: the first free slot.
pub(super) fn store_in_bag(state: &mut LuaState, source: ItemSlot, bag: i32) -> LuaResult<()> {
    let free = {
        let sim = borrow_state(state)?;
        (1..=sim.inventory().bag_num_slots(bag))
            .find(|&slot| !sim.bag_items.contains_key(&(bag, slot)))
    };
    match free {
        Some(slot) => drop_in_bag(state, source, (bag, slot)),
        None if bag == 0 => refuse(state, "INV_FULL"),
        None => refuse(state, "BAG_FULL"),
    }
}
