//! Shared bag/cursor/equipment transfers for C_Container and legacy globals.
//!
//! Bag payloads retain links and durability. Equipment enchants and gems are outside this transfer model.

use crate::c_api::classic_bag_slots;
use crate::c_api::cursor_hold;
use crate::c_api::item_location::{ItemSlot, location_number};
use crate::c_api::item_spell::item_equip::{is_selected_for_mail, merge_records};
use crate::c_api::item_spell::item_use_confirm::use_item_at;
use crate::lua_api::globals::combat_verbs::read_unit_argument;
use crate::lua_api::globals::real::merchant_purchases::{Destination, checkout_held_offer};
use crate::lua_api::methods::borrow_state;
use crate::lua_api::state::classic_bag_layout;
use crate::lua_api::state::{EquippedItem, SimState};
use crate::lua_bridge::{stack_val, table_set_rust_fn_static};
use rilua::vm::state::LuaState;
use rilua::{LuaResult, Val};
use sim_inventory::BagItem;

pub(crate) fn register(state: &mut LuaState) -> LuaResult<()> {
    let container = super::ensure_namespace(state, "C_Container")?;
    table_set_rust_fn_static(
        state,
        container,
        "PickupContainerItem",
        pickup_container_item,
    )?;
    table_set_rust_fn_static(state, container, "SplitContainerItem", split_container_item)?;
    table_set_rust_fn_static(state, container, "UseContainerItem", use_container_item)
}

// Simulator-authored validation: finite integer arguments only; no coercion.
fn read_integer_argument(state: &LuaState, index: i32) -> Option<i32> {
    match stack_val(state, index) {
        Val::Num(value) => {
            let in_range = value >= i32::MIN as f64 && value <= i32::MAX as f64;
            (in_range && value.fract() == 0.0).then_some(value as i32)
        }
        _ => None,
    }
}

pub(crate) fn split_container_item(state: &mut LuaState) -> LuaResult<u32> {
    let (Some(bag), Some(slot), Some(amount)) = (
        read_integer_argument(state, 1),
        read_integer_argument(state, 2),
        read_integer_argument(state, 3),
    ) else {
        return Ok(0);
    };
<<<<<<< ce63f9166c312ce47db5a1c9aeb37959fedffe5d
    #[cfg(feature = "retail-12-2-0")]
    if super::held_item::drops::split(state, (bag, slot), amount)? {
        return Ok(0);
    }
    let item = split_bag_stack(&mut *borrow_state_mut(state)?, (bag, slot), amount);
    if let Some(item) = item {
        cursor_model::place_bag_item(state, item, bag, slot)?;
        if crate::client_profile::ACTIVE.uses_retail_model()
            || classic_bag_layout::layout().is_some()
        {
            classic_bag_slots::publish_slot_change(state, bag, slot)?;
        }
=======
    // VERIFIED (clean room 172): the amount is 1 to the full count, which is a normal pickup.
    let accepted = {
        let sim = borrow_state(state)?;
        sim.cursor_item.is_none()
            && sim
                .bag_items
                .get(&(bag, slot))
                .is_some_and(|item| (1..=item.stack_count).contains(&amount))
    };
    if accepted {
        cursor_hold::pick_up(state, ItemSlot::Bag(bag, slot), Some(amount))?;
>>>>>>> 93e99daa8cfe8803d7dfdef9794b9b8b6307e151
    }
    Ok(0)
}

/// `/use 13` and `/use 0 3` give their numbers as text: Wrath `FrameXML/ChatFrame.lua:987-1007`,
/// other clients `Blizzard_ChatFrameBase/Shared/ChatFrameUtil.lua`.
fn read_use_argument(state: &LuaState, index: i32) -> Option<i32> {
    let number = location_number(state, stack_val(state, index))?;
    let in_range = number >= f64::from(i32::MIN) && number <= f64::from(i32::MAX);
    (in_range && number.fract() == 0.0).then_some(number as i32)
}

// A merchant or bank transfers the item and an equippable item is equipped; else its use spell is cast.
pub(crate) fn use_container_item(state: &mut LuaState) -> LuaResult<u32> {
    let (Some(bag), Some(slot)) = (read_use_argument(state, 1), read_use_argument(state, 2)) else {
        return Ok(0);
    };
<<<<<<< ce63f9166c312ce47db5a1c9aeb37959fedffe5d
    if refuses_use(&*borrow_state(state)?, ItemSlot::Bag(bag, slot)) {
=======
    // VERIFIED (answer 260, Retail and Mists): an item on the cursor cannot be used; it stays held.
    // INFERRED: an item in the outgoing letter cannot be used, sold or banked.
    let reserved = {
        let sim = borrow_state(state)?;
        let slot = ItemSlot::Bag(bag, slot);
        is_selected_for_mail(&sim, slot) || cursor_hold::locks(&sim, slot)
    };
    if reserved {
>>>>>>> 93e99daa8cfe8803d7dfdef9794b9b8b6307e151
        return Ok(0);
    }
    if classic_bag_slots::transfer_at_bank(state, bag, slot)? {
        return Ok(0);
    }
    if crate::lua_api::globals::real::merchant_purchases::sell_player_bag_slot(state, (bag, slot))?
    {
        return Ok(0);
    }
    #[cfg(any(feature = "retail-12-1-5", feature = "client-wowforever"))]
    {
        if try_bank_or_letter_use(state, (bag, slot))? {
            return Ok(0);
        }
    }
    if crate::lua_api::globals::real::legacy_auction::use_bag_item(state, (bag, slot))? {
        return Ok(0);
    }
    if crate::c_api::item_spell::item_equip::equip_used_bag_item(state, (bag, slot))? {
        return Ok(0);
    }
    let unit = read_unit_argument(state, 3);
    use_item_at(state, ItemSlot::Bag(bag, slot), unit.as_deref())?;
    Ok(0)
}

/// INFERRED: an item on the cursor or in the outgoing letter cannot be used, sold or banked.
fn refuses_use(sim: &SimState, slot: ItemSlot) -> bool {
    is_selected_for_mail(sim, slot) || super::held_item::held_slot(sim) == Some(slot)
}

#[cfg(any(feature = "retail-12-1-5", feature = "client-wowforever"))]
fn try_bank_or_letter_use(state: &mut LuaState, slot: (i32, i32)) -> LuaResult<bool> {
    let bank = read_integer_argument(state, 4);
    if super::forever_startup::bank_access::use_container_slot(state, slot, bank)? {
        return Ok(true);
    }
    crate::lua_api::globals::real::interaction_dialogs::open_copied_letter(state, slot)
}

/// `UseInventoryItem(slot, target)`.
pub(crate) fn use_inventory_item(state: &mut LuaState) -> LuaResult<u32> {
    if let Some(slot) = read_use_argument(state, 1) {
        // VERIFIED (answer 260, Retail and Mists): the cursor gives its payload back first, also
        // an item from a bag. The use then reads the lock of the slot.
        let holds_something = borrow_state(state)?.cursor_item.is_some();
        if holds_something {
            crate::lua_api::globals::inventory_verbs::cancel_cursor_payload(state)?;
        }
        // INFERRED: a use by slot asks the same prompts as a use from a bag.
        let unit = read_unit_argument(state, 2);
        use_item_at(state, ItemSlot::Equipment(slot), unit.as_deref())?;
    }
    Ok(0)
}

fn read_slot_argument(state: &LuaState, index: i32) -> Option<i32> {
    match stack_val(state, index) {
        Val::Num(value) => Some(value as i32),
        _ => None,
    }
}

pub(crate) fn pickup_container_item(state: &mut LuaState) -> LuaResult<u32> {
    let (Some(bag), Some(slot)) = (read_slot_argument(state, 1), read_slot_argument(state, 2))
    else {
        return Ok(0);
    };
<<<<<<< ce63f9166c312ce47db5a1c9aeb37959fedffe5d
    if is_selected_for_mail(&*borrow_state(state)?, ItemSlot::Bag(bag, slot)) {
        return Ok(0);
    }
    #[cfg(not(feature = "retail-12-2-0"))]
    super::c_challenge_mode::lift_cursor_keystone(state)?;
    #[cfg(all(feature = "retail-12-1-5", not(feature = "retail-12-2-0")))]
    if super::scenario_observations::mount_equipment::locked_at_source(
        &*borrow_state(state)?,
        (bag, slot),
    ) {
        return Ok(0);
    }
    #[cfg(feature = "client-wowforever")]
    if super::item_spell::item_equip::is_locked_at(
        &*crate::lua_api::methods::borrow_state(state)?,
        ItemSlot::Bag(bag, slot),
    ) {
        return Ok(0);
    }
=======
>>>>>>> 93e99daa8cfe8803d7dfdef9794b9b8b6307e151
    if super::merchant_repair::repair_bag_click(state, (bag, slot))? {
        return Ok(0);
    }
    transfer_bag_slot(state, bag, slot)?;
    Ok(0)
}

fn transfer_bag_slot(state: &mut LuaState, bag: i32, slot: i32) -> LuaResult<()> {
    if checkout_held_offer(state, Destination::BagSlot(bag, slot))? {
        return Ok(());
    }
<<<<<<< ce63f9166c312ce47db5a1c9aeb37959fedffe5d
    #[cfg(feature = "retail-12-2-0")]
    if super::held_item::drops::click_bag_slot(state, (bag, slot))? {
        return Ok(());
    }
    let refused = refuses_held_item(&*borrow_state(state)?, bag);
    if refused || try_merge_bag_stack(state, bag, slot)? {
        return Ok(());
    }
    let (dropping, displaced) = swap_bag_slot_and_cursor(&mut *borrow_state_mut(state)?, bag, slot);
    if let Some(item) = displaced {
        place_displaced_item(state, item, CursorItemOrigin::Bag { bag, slot })?;
    } else if dropping {
        cursor_model::clear(state)?;
=======
    pick_up_or_drop(state, ItemSlot::Bag(bag, slot))
}

fn pick_up_or_drop(state: &mut LuaState, slot: ItemSlot) -> LuaResult<()> {
    let holds_item = cursor_hold::held_item(&*borrow_state(state)?).is_some();
    if holds_item {
        cursor_hold::drop_on(state, slot)
>>>>>>> 93e99daa8cfe8803d7dfdef9794b9b8b6307e151
    } else {
        cursor_hold::pick_up(state, slot, None)
    }
}

/// INFERRED: available space for matching fungible payloads within the catalog limit.
pub(crate) fn matching_stack_room(
    sim: &SimState,
    incoming: &BagItem,
    dest: &BagItem,
) -> Option<i32> {
    let limit = sim.item_info(incoming.item_id)?.stackable as i32;
    if limit <= 1 || !stack_payloads_match(sim, incoming, dest) {
        return None;
    }
    Some(limit.saturating_sub(dest.stack_count).max(0))
}

/// An identity alone keeps no stacks apart (INFERRED: each native item has a GUID and stacks
/// merge). The records of the identity do.
fn stack_payloads_match(sim: &SimState, a: &BagItem, b: &BagItem) -> bool {
    a.item_id == b.item_id
        && merge_records(sim, a.owned_identity) == merge_records(sim, b.owned_identity)
        && a.hyperlink == b.hyperlink
        && a.durability == b.durability
        && a.applied_transmog == b.applied_transmog
}

<<<<<<< ce63f9166c312ce47db5a1c9aeb37959fedffe5d
pub(crate) fn restore_cursor_to_empty_bag_slot(
    state: &mut LuaState,
    bag: i32,
    slot: i32,
) -> LuaResult<bool> {
    {
        let mut sim = borrow_state_mut(state)?;
        if sim.bag_items.contains_key(&(bag, slot)) || read_cursor_bag_item(&sim).is_none() {
            return Ok(false);
        }
        swap_bag_slot_and_cursor(&mut sim, bag, slot);
    }
    Ok(true)
}

pub(super) fn swap_bag_slot_and_cursor(
    sim: &mut SimState,
    bag: i32,
    slot: i32,
) -> (bool, Option<BagItem>) {
    let held = read_cursor_bag_item(sim);
    let dropping = held.is_some();
    item_upgrade_eligibility::swap_with_cursor(sim, ItemSlot::Bag(bag, slot));
    let displaced = match held {
        Some(item) => sim.inventory_mut().insert_new_bag_item((bag, slot), item),
        None => sim.inventory_mut().remove_bag_item((bag, slot)),
    };
    (dropping, displaced)
}

#[cfg(any(feature = "retail-12-1-5", feature = "client-wowforever"))]
pub(crate) fn bag_item_on_cursor_at(sim: &SimState, bag: i32, slot: i32) -> Option<BagItem> {
    let CursorInfo::Item { origin, .. } = sim.cursor_item.as_ref()? else {
        return None;
    };
    if *origin != (CursorItemOrigin::Bag { bag, slot }) {
        return None;
    }
    read_cursor_bag_item(sim)
}

/// The held item that a drop may store. A merchant offer still belongs to the
/// merchant, and a staged item, a removed keystone or an item of `held_item` is still in its slot,
/// so a drop would double them.
pub(crate) fn read_cursor_bag_item(sim: &SimState) -> Option<BagItem> {
    if sim.item_equip.staged.is_some() || sim.cursor_storage.held_slot.is_some() {
        return None;
    }
    let CursorInfo::Item {
        item_id,
        stack_count,
        applied_transmog,
        owned_identity,
        origin,
    } = sim.cursor_item.as_ref()?
    else {
        return None;
    };
    // While an attach announces itself, the letter already owns the item in its slot.
    match *origin {
        CursorItemOrigin::Merchant { .. } => return None,
        CursorItemOrigin::Bag { bag, slot }
            if is_selected_for_mail(sim, ItemSlot::Bag(bag, slot))
                || sim.keystone.cursor_location == Some(KeystoneLocation::Bag(bag, slot)) =>
        {
            return None;
        }
        _ => {}
    }
    let details = sim
        .cursor_storage
        .bag_details
        .as_ref()
        .filter(|details| details.origin == *origin && details.item_id == *item_id);
    Some(BagItem {
        item_id: *item_id,
        stack_count: *stack_count,
        hyperlink: details.and_then(|details| details.hyperlink.clone()),
        durability: details.and_then(|details| details.durability),
        applied_transmog: *applied_transmog,
        owned_identity: *owned_identity,
    })
}

=======
>>>>>>> 93e99daa8cfe8803d7dfdef9794b9b8b6307e151
pub(crate) fn pickup_inventory_item(state: &mut LuaState) -> LuaResult<u32> {
    let Some(slot) = read_slot_argument(state, 1) else {
        return Ok(0);
    };
    if super::merchant_repair::repair_equipped_click(state, slot)? {
        return Ok(0);
    }
    if checkout_held_offer(state, Destination::Equipment(slot))? {
        return Ok(0);
    }
    #[cfg(feature = "retail-12-2-0")]
    if super::held_item::drops::click_equipment_slot(state, slot)? {
        return Ok(0);
    }
    if container_inventory_pickup(state, slot)? {
        return Ok(0);
    }
    pick_up_or_drop(state, ItemSlot::Equipment(slot))?;
    Ok(0)
}

/// Bag slots, and bank items and keys of the classic clients, are inventory slots too.
fn container_inventory_pickup(state: &mut LuaState, inventory_slot: i32) -> LuaResult<bool> {
    let mirrored =
        classic_bag_layout::layout().and_then(|layout| layout.mirrored_location(inventory_slot));
    if let Some((bag, slot)) = mirrored {
        transfer_bag_slot(state, bag, slot)?;
        return Ok(true);
    }
    let bag = classic_bag_slots::bag_of_slot(&*borrow_state(state)?, inventory_slot);
    if bag.is_some() {
        classic_bag_slots::pickup_bag_slot(state, inventory_slot)?;
    }
    Ok(bag.is_some())
}

pub(crate) fn equip_cursor_item(state: &mut LuaState) -> LuaResult<u32> {
    let Some(slot) = read_slot_argument(state, 1) else {
        return Ok(0);
    };
<<<<<<< ce63f9166c312ce47db5a1c9aeb37959fedffe5d
    #[cfg(feature = "retail-12-2-0")]
    if super::held_item::drops::equip_held(state, Some(slot))? {
        return Ok(0);
    }
    if read_cursor_bag_item(&*borrow_state(state)?).is_none() {
=======
    if cursor_hold::held_item(&*borrow_state(state)?).is_none() {
>>>>>>> 93e99daa8cfe8803d7dfdef9794b9b8b6307e151
        return Ok(0);
    }
    let bag_slot = classic_bag_slots::bag_of_slot(&*borrow_state(state)?, slot);
    if bag_slot.is_some() {
        classic_bag_slots::put_in_bag_slot(state, slot)?;
        return Ok(0);
    }
    cursor_hold::drop_on(state, ItemSlot::Equipment(slot))?;
    Ok(0)
}

pub(crate) fn auto_equip_cursor_item(state: &mut LuaState) -> LuaResult<u32> {
    #[cfg(feature = "retail-12-2-0")]
    if super::held_item::drops::equip_held(state, None)? {
        return Ok(0);
    }
    let Some(slot) = crate::c_api::item_spell::cursor_slot_compatibility::auto_equip_slot(state)?
    else {
        return Ok(0);
    };
    cursor_hold::drop_on(state, ItemSlot::Equipment(slot))?;
    Ok(0)
}

pub(crate) fn equip_payload(sim: &mut SimState, slot: i32, item: BagItem) {
    if let Some(durability) = item.durability {
        sim.equipped_item_durability.insert(slot, durability);
    }
    let equipped = crate::c_api::item_spell::equipped_from_bag_item(&item);
    sim.player.equipped_items.insert(slot, equipped);
}

/// INFERRED (R88h247): refresh the Retail alert after the inventory and cursor agree.
pub(super) fn publish_inventory_alerts(state: &mut LuaState) -> LuaResult<()> {
    if crate::client_profile::ACTIVE.uses_retail_model() {
        use crate::lua_api::globals::state_backed_queries::dispatch_event_now;
        dispatch_event_now(state, "UPDATE_INVENTORY_ALERTS", &[])?;
    }
    Ok(())
}

pub(crate) fn equipped_cursor_payload(
    item: EquippedItem,
    durability: Option<(u32, u32)>,
) -> BagItem {
    BagItem {
        item_id: item.item_id,
        stack_count: 1,
        hyperlink: item.hyperlink,
        durability,
        applied_transmog: item.applied_transmog,
        owned_identity: item.owned_identity,
    }
}
