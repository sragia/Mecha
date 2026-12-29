//! The clicks on items of 12.2.
//!
//! The held item stays in its slot, greyed out and locked, until it has another place:
//! `cursor_hold` has that state for every client (VERIFIED, clean room 122). 12.2 adds the game's
//! error messages and the moves of equipped bags. See `docs/specs/held-item.md`.

#[cfg(feature = "retail-12-2-0")]
pub(crate) mod drops;
#[cfg(feature = "retail-12-2-0")]
mod equipped_bags;

#[cfg(feature = "retail-12-2-0")]
use crate::c_api::cursor_hold;
#[cfg(feature = "retail-12-2-0")]
pub(crate) use crate::c_api::cursor_hold::held_slot;
#[cfg(feature = "retail-12-2-0")]
use crate::c_api::item_location::ItemSlot;
#[cfg(feature = "retail-12-2-0")]
use crate::lua_api::globals::real::cursor_model;
#[cfg(feature = "retail-12-2-0")]
use crate::lua_api::globals::trade_verbs::rejoin_split_stack;
#[cfg(feature = "retail-12-2-0")]
use crate::lua_api::methods::borrow_state_mut;
#[cfg(feature = "retail-12-2-0")]
use crate::lua_api::state::SimState;
#[cfg(feature = "retail-12-2-0")]
use rilua::LuaResult;
#[cfg(feature = "retail-12-2-0")]
use rilua::vm::state::LuaState;
#[cfg(feature = "retail-12-2-0")]
use sim_inventory::BagItem;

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
        cursor_hold::cursor_of(&sim, slot, Some(count))
    };
    if let Some(cursor) = cursor {
        cursor_model::place_held(state, cursor)?;
    }
    Ok(None)
}

/// Join the item with the rest of its stack in the slot, or fill the empty slot.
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
