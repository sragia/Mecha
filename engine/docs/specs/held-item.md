# The held item of 12.2

An item on the cursor stays in its slot, grey and locked, until a drop gives it another place. Code: `src/c_api/held_item.rs`, `held_item/drops.rs` (bags and equipment), `held_item/equipped_bags.rs` (the bag bar), `item_spell/item_equip/by_hand.rs`. Only with the feature `retail-12-2-0`; the other clients use [the shared transfer](cursor-item-transfer.md), which takes the item out of its slot at pickup.

## Pickup and cancel

- [x] VERIFIED (Retail 70688, clean room 122): the pickup locks the slot (`ITEM_LOCK_CHANGED`, `ITEM_LOCKED`, then the cursor events), and `ClearCursor()` unlocks it and clears the cursor. The item never moved, so no `BAG_UPDATE` and no `PLAYER_EQUIPMENT_CHANGED` follow.
- [x] A bag item, a worn item, an equipped bag, a part of a stack and a keystone work alike. While a part is held the slot shows the whole stack.
- [x] INFERRED: something new on the cursor returns the held item first. A locked slot cannot be picked up or dropped on.

## Drops

INFERRED where nothing else is said. The simulator answers at once; a server needs a moment, in which the client locks both slots.

- [x] Bag to bag: a free slot takes the item, an equal stack takes what it has room for, another item changes places. One `BAG_UPDATE` for each changed bag, then `BAG_UPDATE_DELAYED`. The cursor is empty afterwards (wiki, `C_Container.PickupContainerItem`: "the two items will be exchanged").
- [x] Equipment by hand, also in the direction of the bag: `PLAYER_EQUIPMENT_CHANGED(slot, hasCurrent)` with `true` when the slot is empty now (wiki). An item that binds when equipped stays on the cursor while the game asks. In combat only weapons change.
- [x] Equipped bags change places with everything in them. A bag goes into another one only when it is empty.
- [x] A refused drop returns the item to its slot with the game's message, such as `ERR_WRONG_SLOT`, `ERR_NOT_EQUIPPABLE`, `ERR_SPLIT_FAILED`, `ERR_BAG_IN_BAG`, `ERR_SLOT_ONLY_REAGENTBAG` or `ERR_NOT_IN_COMBAT`. Letters are different: they leave a refused item on the cursor (VERIFIED, clean room 122).
- [x] `DeleteCursorItem()` destroys the held units and nothing else.

## Verbs for all clients

Merchants, letters, trades, the guild bank, keystones, scrapping and equipment sets were written for an item that has left its slot. `with_item_taken` takes it out while such a verb runs and puts what is left back afterwards, so the interface hears of one change.

## Known gaps

- An item offered in a trade leaves the bag. In the game it stays there, locked.
- An item of the guild bank that is dropped on an occupied bag slot has no slot of its own while it is held.

Tests: `tests/conformance/MechaConformance/tests/21-bags-and-cursor.lua`, `tests/cursor_return.rs`, `tests/inventory_verbs.rs`, `tests/container_split_use.rs`, `tests/mail_verbs.rs`.
