//! The item on the cursor of 12.2.
//!
//! It stays in its slot, greyed out and locked, until it has another place: `ClearCursor` only
//! takes the lock away (VERIFIED, clean room 122). The shared verbs were written for an item that
//! leaves its slot at pickup, so [`with_item_taken`] takes it out for as long as one of them runs.
//! See `docs/specs/held-item.md`.

#[cfg(feature = "retail-12-2-0")]
pub(crate) mod drops;
#[cfg(feature = "retail-12-2-0")]
mod equipped_bags;

use crate::c_api::c_challenge_mode::{held_keystone_slot, release_cursor_keystone};
use crate::c_api::classic_bag_slots::{self, BagChange, bag_of_slot};
use crate::c_api::container_inventory::{swap_bag_slot_and_cursor, swap_equipped_item_from_cursor};
use crate::c_api::cursor_return;
use crate::c_api::item_location::ItemSlot;
use crate::c_api::item_spell::item_equip::{dispatch_lock_transition, is_locked_at};
use crate::c_api::item_upgrade_eligibility;
use crate::c_api::new_items::publish_bag_receipt;
use crate::lua_api::globals::real::cursor_model::{self, BagCursorDetails};
use crate::lua_api::globals::trade_verbs::rejoin_split_stack;
use crate::lua_api::methods::{borrow_state, borrow_state_mut};
use crate::lua_api::state::{CursorInfo, SimState};
use rilua::LuaResult;
use rilua::vm::state::LuaState;
use sim_inventory::BagItem;

/// The slot of the held item, as long as the item is in it.
pub(crate) fn held_slot(sim: &SimState) -> Option<ItemSlot> {
    let Some(CursorInfo::Item { item_id, .. }) = &sim.cursor_item else {
        return None;
    };
    let slot = (sim.cursor_storage.held_slot).or_else(|| held_keystone_slot(sim))?;
    (slot.item_id(sim) == Some(*item_id)).then_some(slot)
}

/// Who tells the interface that the slot of the item changed.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Announce {
    Here,
    /// The verb does it itself.
    Verb,
}

/// The state of a slot before a verb took the item out of it.
struct Taken {
    slot: ItemSlot,
    before: Contents,
    /// `CursorStorage::placements`: a verb that puts something else on the cursor changes it.
    placements: u64,
}

/// Item, count and link of a slot.
type Contents = Option<(u32, i32, Option<String>)>;

/// Run a verb that takes the held item from the cursor. It finds the item out of its slot. An item
/// that the verb leaves on the cursor is in its slot again afterwards, and one that a drop has
/// displaced takes the slot.
///
/// An equipped bag with contents does not leave its slot: `None`, and the verb does not run.
pub(crate) fn with_item_taken<T>(
    state: &mut LuaState,
    announce: Announce,
    verb: impl FnOnce(&mut LuaState) -> LuaResult<T>,
) -> LuaResult<Option<T>> {
    let slot = held_slot(&*borrow_state(state)?);
    let Some(slot) = slot else {
        return verb(state).map(Some);
    };
    let taken = take(&mut *borrow_state_mut(state)?, slot);
    let Some(taken) = taken else {
        return Ok(None);
    };
    let result = verb(state);
    settle(state, &taken, announce)?;
    result.map(Some)
}

fn contents(sim: &SimState, slot: ItemSlot) -> Contents {
    let item_id = slot.item_id(sim)?;
    let (count, link) = match slot {
        ItemSlot::Bag(bag, index) => {
            let item = sim.bag_items.get(&(bag, index))?;
            (item.stack_count, item.hyperlink.clone())
        }
        ItemSlot::Equipment(index) => {
            let worn = sim.player.equipped_items.get(&index);
            (1, worn.and_then(|item| item.hyperlink.clone()))
        }
    };
    Some((item_id, count, link))
}

fn take(sim: &mut SimState, slot: ItemSlot) -> Option<Taken> {
    let before = contents(sim, slot);
    let item = match slot {
        ItemSlot::Bag(bag, index) => take_from_bag(sim, (bag, index)),
        ItemSlot::Equipment(index) => match bag_of_slot(sim, index) {
            Some(bag) => classic_bag_slots::take_bag(sim, bag),
            None => swap_equipped_item_from_cursor(sim, index, true).flatten(),
        },
    }?;
    sim.cursor_storage.held_slot = None;
    release_cursor_keystone(sim);
    if let Some(CursorInfo::Item { owned_identity, .. }) = &mut sim.cursor_item {
        *owned_identity = item.owned_identity;
    }
    sim.cursor_storage.bag_details = Some(BagCursorDetails::new(slot.cursor_origin(), &item));
    Some(Taken {
        slot,
        before,
        placements: sim.cursor_storage.placements,
    })
}

/// The held part of a stack, or all of it.
fn take_from_bag(sim: &mut SimState, slot: (i32, i32)) -> Option<BagItem> {
    let held = held_count(sim)?;
    let stack = sim.bag_items.get_mut(&slot)?;
    if held >= stack.stack_count {
        return swap_bag_slot_and_cursor(sim, slot.0, slot.1).1;
    }
    stack.stack_count -= held;
    Some(BagItem {
        owned_identity: None,
        stack_count: held,
        ..stack.clone()
    })
}

fn held_count(sim: &SimState) -> Option<i32> {
    match sim.cursor_item {
        Some(CursorInfo::Item { stack_count, .. }) => Some(stack_count),
        _ => None,
    }
}

fn settle(state: &mut LuaState, taken: &Taken, announce: Announce) -> LuaResult<()> {
    let displaced = {
        let mut sim = borrow_state_mut(state)?;
        let untouched = sim.cursor_storage.placements == taken.placements;
        let item = cursor_return::extracted_item(&sim).map(|(_, item)| item);
        let stored = item.is_some_and(|item| put_back(&mut sim, taken.slot, item));
        if untouched && stored {
            sim.cursor_storage.bag_details = None;
            sim.cursor_storage.held_slot = Some(taken.slot);
            return Ok(());
        }
        stored
    };
    if displaced {
        cursor_model::clear(state)?;
    }
    let (locked, changed) = {
        let sim = borrow_state(state)?;
        let changed = contents(&sim, taken.slot) != taken.before;
        (is_locked_at(&sim, taken.slot), changed)
    };
    if !locked {
        dispatch_lock_transition(state, taken.slot, false)?;
    }
    if changed && announce == Announce::Here {
        publish_change(state, taken.slot, taken.before.is_some())?;
    }
    Ok(())
}

/// Store the item in the slot, or join it with the rest of its stack there. `false`: the slot has
/// no room for it.
pub(crate) fn put_back(sim: &mut SimState, slot: ItemSlot, item: BagItem) -> bool {
    match slot {
        ItemSlot::Bag(bag, index) => {
            let joined = match sim.bag_items.get(&(bag, index)) {
                Some(rest) => rejoin_split_stack(sim, rest, &item),
                None => {
                    item_upgrade_eligibility::swap_with_cursor(sim, slot);
                    Some(item)
                }
            };
            let Some(stack) = joined else { return false };
            sim.bag_items.insert((bag, index), stack);
            true
        }
        ItemSlot::Equipment(_) if slot.item_id(sim).is_some() => false,
        ItemSlot::Equipment(index) => match bag_of_slot(sim, index) {
            Some(bag) => {
                let fits = classic_bag_slots::is_bag(item.item_id);
                if fits {
                    classic_bag_slots::equip_bag(sim, bag, item);
                }
                fits
            }
            None => swap_equipped_item_from_cursor(sim, index, false).is_some(),
        },
    }
}

fn publish_change(state: &mut LuaState, slot: ItemSlot, had_item: bool) -> LuaResult<()> {
    let index = match slot {
        ItemSlot::Bag(bag, _) => return publish_bag_receipt(state, bag),
        ItemSlot::Equipment(index) => index,
    };
    let (bag, has_item) = {
        let sim = borrow_state(state)?;
        (bag_of_slot(&sim, index), slot.item_id(&sim).is_some())
    };
    let Some(bag) = bag else {
        return crate::c_api::item_spell::item_equip::announce_worn_change(state, index);
    };
    let change = BagChange {
        removed: had_item,
        added: has_item,
    };
    classic_bag_slots::publish_bag_change(state, bag, change)
}

/// Put the item of a slot on the cursor, or a part of its stack. The previous thing goes back
/// first. A locked slot, an empty one and a cursor that cannot give up its item change nothing.
#[cfg(feature = "retail-12-2-0")]
pub(crate) fn hold(state: &mut LuaState, slot: ItemSlot, part: Option<i32>) -> LuaResult<()> {
    let cursor = {
        let sim = borrow_state(state)?;
        if is_locked_at(&sim, slot) {
            return Ok(());
        }
        cursor_payload(&sim, slot, part)
    };
    let Some(cursor) = cursor else {
        return Ok(());
    };
    cursor_return::return_then(state, |state| cursor_model::place_held(state, cursor, slot))?;
    Ok(())
}

#[cfg(feature = "retail-12-2-0")]
fn cursor_payload(sim: &SimState, slot: ItemSlot, part: Option<i32>) -> Option<CursorInfo> {
    let item_id = slot.item_id(sim)?;
    let (stack_count, applied_transmog) = match slot {
        ItemSlot::Bag(bag, index) => {
            let item = sim.bag_items.get(&(bag, index))?;
            (item.stack_count, item.applied_transmog)
        }
        ItemSlot::Equipment(index) => {
            let worn = sim.player.equipped_items.get(&index);
            (1, worn.and_then(|item| item.applied_transmog))
        }
    };
    Some(CursorInfo::Item {
        owned_identity: crate::c_api::item_spell::item_equip::identity_at(sim, slot),
        item_id,
        stack_count: part.unwrap_or(stack_count),
        origin: slot.cursor_origin(),
        applied_transmog,
    })
}

/// A shared verb gives the cursor an item that has left its slot, such as the one of a letter. With
/// room in the slot it goes back there and is held like any other. Returns the item without room.
#[cfg(feature = "retail-12-2-0")]
pub(crate) fn hold_at_source(
    state: &mut LuaState,
    item: BagItem,
    origin: crate::lua_api::state::CursorItemOrigin,
) -> LuaResult<Option<BagItem>> {
    use crate::lua_api::state::CursorItemOrigin;
    let slot = match origin {
        CursorItemOrigin::Bag { bag, slot } => ItemSlot::Bag(bag, slot),
        CursorItemOrigin::Equipped { slot } => ItemSlot::Equipment(slot),
        _ => return Ok(Some(item)),
    };
    let count = item.stack_count;
    let cursor = {
        let mut sim = borrow_state_mut(state)?;
        // The cursor may still hold the item that takes the place of this one.
        if held_slot(&sim).is_some() || !store_free(&mut sim, slot, &item) {
            return Ok(Some(item));
        }
        cursor_payload(&sim, slot, Some(count))
    };
    if let Some(cursor) = cursor {
        cursor_model::place_held(state, cursor, slot)?;
    }
    Ok(None)
}

/// Like [`put_back`], for an item that is not on the cursor.
#[cfg(feature = "retail-12-2-0")]
fn store_free(sim: &mut SimState, slot: ItemSlot, item: &BagItem) -> bool {
    let ItemSlot::Bag(bag, index) = slot else {
        return false;
    };
    let stack = match sim.bag_items.get(&(bag, index)) {
        Some(rest) => rejoin_split_stack(sim, rest, item),
        None => Some(item.clone()),
    };
    let Some(stack) = stack else { return false };
    sim.bag_items.insert((bag, index), stack);
    true
}
