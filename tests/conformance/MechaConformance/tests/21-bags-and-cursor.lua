-- Items on the cursor: they stay in their slot, locked, until they have another place.
local C = MechaConformance
local MEASURED = "client:wow-ui-sim docs/specs/cursor-item-transfer.md (Retail 70688, clean room 122)"
local PICKUP = "wiki:API C_Container.PickupContainerItem"
local BY_HAND = "wiki:API PickupInventoryItem"
local pick, split = C_Container.PickupContainerItem, C_Container.SplitContainerItem
local HEARTHSTONE, WATER, BREAD, SHORTSWORD, BAG = 6948, 159, 4540, 25, 21841
local HEAD, CHEST, MAIN_HAND, FIRST_BAG, THIRD_BAG, REAGENT_BAG = 1, 5, 16, 31, 33, 35

local EVENTS = {
	"CURSOR_CHANGED", "ITEM_LOCK_CHANGED", "ITEM_LOCKED", "ITEM_UNLOCKED", "BAG_UPDATE", "BAG_UPDATE_DELAYED",
	"PLAYER_EQUIPMENT_CHANGED", "EQUIP_BIND_CONFIRM", "DELETE_ITEM_CONFIRM", "UI_ERROR_MESSAGE",
}

-- Runs fn and returns the events it causes and the last message to the player.
local function heard(fn)
	local all, message = {}, nil
	local frame = CreateFrame("Frame")
	FrameUtil.RegisterFrameForEvents(frame, EVENTS)
	frame:SetScript("OnEvent", function(_, event, ...)
		if event == "UI_ERROR_MESSAGE" then
			message = select(2, ...)
		else
			all[#all + 1] = strjoin(" ", event, tostringall(...))
		end
	end)
	fn()
	frame:UnregisterAllEvents()
	return table.concat(all, ", "), message
end

-- "1:6948 2:159x5*": slot, item, count, and a star for a locked slot.
local function bag(id)
	local out = {}
	for slot = 1, C_Container.GetContainerNumSlots(id) do
		local info = C_Container.GetContainerItemInfo(id, slot)
		if info then
			local count = info.stackCount > 1 and "x" .. info.stackCount or ""
			out[#out + 1] = slot .. ":" .. info.itemID .. count .. (info.isLocked and "*" or "")
		end
	end
	return table.concat(out, " ")
end

local function empty(what)
	C.eq(GetCursorInfo(), nil, "on the cursor " .. what)
end

-- Every case starts with the same things in the backpack and the first bag.
local function case(basis, id, evidence, fn)
	C[basis](id, evidence, function()
		ClearCursor()
		C.secure([[
			A_Admin.ClearBags()
			A_Admin.AddBagItem(0, 1, 6948, 1)
			A_Admin.AddBagItem(0, 2, 159, 5)
			A_Admin.AddBagItem(0, 3, 4540, 5)
			A_Admin.AddBagItem(1, 1, 2840, 12)
		]])
		fn()
		ClearCursor()
	end)
end

local function refused(message, what, fn)
	local before = bag(0) .. "/" .. bag(1)
	local _, said = heard(fn)
	C.eq(said, message, what)
	C.eq(bag(0) .. "/" .. bag(1), before, "the bags after " .. what)
	empty("after " .. what)
end

case("documented", "cursor.item-keeps-its-slot", MEASURED, function()
	local events = heard(function() pick(0, 1) end)
	C.eq(events, "ITEM_LOCK_CHANGED 0 1, ITEM_LOCKED 0 1, CURSOR_CHANGED false 1 0 0", "events of the pickup")
	C.eq(bag(0), "1:6948* 2:159x5 3:4540x5", "the backpack")
	local kind, id, link = GetCursorInfo()
	C.eq(kind, "item", "kind")
	C.eq(id, HEARTHSTONE, "item")
	C.eq(link, C_Container.GetContainerItemLink(0, 1), "link")
	C.eq(CursorHasItem(), true, "CursorHasItem")
	events = heard(ClearCursor)
	C.eq(events, "ITEM_LOCK_CHANGED 0 1, ITEM_UNLOCKED 0 1, CURSOR_CHANGED true 0 1 0", "events of ClearCursor")
	C.eq(bag(0), "1:6948 2:159x5 3:4540x5", "the backpack afterwards")
	empty("after ClearCursor")
end)

case("inferred", "bags.move-and-swap", PICKUP, function()
	pick(0, 1)
	local events = heard(function() pick(0, 9) end)
	C.eq(bag(0), "2:159x5 3:4540x5 9:6948", "moved")
	C.eq(events, "ITEM_LOCK_CHANGED 0 1, ITEM_UNLOCKED 0 1, CURSOR_CHANGED true 0 1 0, BAG_UPDATE 0, BAG_UPDATE_DELAYED", "events")
	pick(0, 9)
	events = heard(function() pick(1, 1) end)
	C.eq(bag(0) .. "/" .. bag(1), "2:159x5 3:4540x5 9:2840x12/1:6948", "changed places")
	C.eq(events:match("BAG_UPDATE.*"), "BAG_UPDATE 0, BAG_UPDATE 1, BAG_UPDATE_DELAYED", "events of both bags")
	empty("after the change")
	events = heard(function() pick(0, 2) pick(0, 2) end)
	C.eq(events:find("BAG_UPDATE"), nil, "a click on the item's own slot changes nothing")
	empty("after the second click")
end)

case("inferred", "bags.split-and-merge", "wiki:API C_Container.SplitContainerItem", function()
	split(0, 2, 2)
	C.eq(bag(0), "1:6948 2:159x5* 3:4540x5", "the stack stays whole while a part is held")
	pick(0, 12)
	C.eq(bag(0), "1:6948 2:159x3 3:4540x5 12:159x2", "a part in a free slot")
	split(0, 2, 1)
	pick(0, 12)
	C.eq(bag(0), "1:6948 2:159x2 3:4540x5 12:159x3", "a part on a stack")
	pick(0, 12)
	pick(0, 2)
	C.eq(bag(0), "1:6948 2:159x5 3:4540x5", "a stack on a stack")
	refused(ERR_SPLIT_FAILED, "a part on another item", function() split(0, 2, 1) pick(0, 3) end)
end)

case("inferred", "bags.bag-buttons", "wiki:API PutItemInBag; wiki:API PutItemInBackpack", function()
	C.eq(PutItemInBackpack(), false, "PutItemInBackpack without an item")
	pick(1, 1)
	C.eq(PutItemInBackpack(), true, "PutItemInBackpack")
	C.eq(bag(0), "1:6948 2:159x5 3:4540x5 4:2840x12", "the first free slot")
	pick(0, 4)
	C.eq(PutItemInBag(FIRST_BAG), true, "PutItemInBag")
	C.eq(bag(1), "1:2840x12", "the first bag")
end)

case("inferred", "cursor.one-thing-at-a-time", MEASURED, function()
	pick(0, 1)
	pick(0, 1)
	pick(0, 3)
	C_Spell.PickupSpell(6603)
	C.eq(bag(0), "1:6948 2:159x5 3:4540x5", "the item is back in its slot")
	C.eq((GetCursorInfo()), "spell", "the spell")
	pick(0, 3)
	C.eq((GetCursorInfo()), "item", "the item again")
	C.eq(bag(0), "1:6948 2:159x5 3:4540x5*", "and its lock")
end)

case("documented", "equipment.by-hand", "wiki:PLAYER_EQUIPMENT_CHANGED (true when the slot is empty now)", function()
	local head = GetInventoryItemID("player", HEAD)
	PickupInventoryItem(HEAD)
	C.eq(GetInventoryItemID("player", HEAD), head, "still worn")
	C.eq(IsInventoryItemLocked(HEAD), true, "locked")
	local events = heard(function() pick(0, 9) end)
	C.eq(GetInventoryItemID("player", HEAD), nil, "taken off")
	C.eq(C_Container.GetContainerItemID(0, 9), head, "in the backpack")
	C.eq(events:match("PLAYER_EQUIPMENT_CHANGED %d+ %a+"), "PLAYER_EQUIPMENT_CHANGED 1 true", "the event of an empty slot")
	pick(0, 9)
	events = heard(function() PickupInventoryItem(HEAD) end)
	C.eq(GetInventoryItemID("player", HEAD), head, "worn again")
	C.eq(events:match("PLAYER_EQUIPMENT_CHANGED %d+ %a+"), "PLAYER_EQUIPMENT_CHANGED 1 false", "the event of a full slot")
	C.eq(bag(0), "1:6948 2:159x5 3:4540x5", "the backpack")
	PickupInventoryItem(HEAD)
	AutoEquipCursorItem()
	C.eq(GetInventoryItemID("player", HEAD), head, "AutoEquipCursorItem")
	empty("after AutoEquipCursorItem")
end)

case("inferred", "equipment.refused", BY_HAND, function()
	refused(ERR_WRONG_SLOT, "a helmet on the chest", function()
		PickupInventoryItem(HEAD)
		PickupInventoryItem(CHEST)
	end)
	refused(ERR_NOT_EQUIPPABLE, "water on the head", function()
		pick(0, 2)
		PickupInventoryItem(HEAD)
	end)
	C.eq(IsInventoryItemLocked(HEAD), false, "the lock is gone")
end)

case("inferred", "equipment.in-combat", BY_HAND .. " (only weapons change in combat)", function()
	Mecha.EnterCombat()
	-- As the character window does it: addon code may not touch the equipment in combat.
	refused(ERR_NOT_IN_COMBAT, "taking a helmet off in combat", function()
		C.secure("PickupInventoryItem(1) C_Container.PickupContainerItem(0, 9)")
	end)
	local weapon = GetInventoryItemID("player", MAIN_HAND)
	C.secure("PickupInventoryItem(16) C_Container.PickupContainerItem(0, 9)")
	C.eq(C_Container.GetContainerItemID(0, 9), weapon, "the weapon in the backpack")
	C.secure("C_Container.PickupContainerItem(0, 9) PickupInventoryItem(16)")
	C.eq(GetInventoryItemID("player", MAIN_HAND), weapon, "the weapon in the hand")
end)

case("inferred", "equipment.bind-confirmation", "lua:Blizzard_StaticPopup_Game EQUIP_BIND; doc:EQUIP_BIND_CONFIRM", function()
	local weapon = GetInventoryItemID("player", MAIN_HAND)
	C.secure("A_Admin.AddBagItem(0, 9, 25, 1)")
	pick(0, 9)
	local events = heard(function() PickupInventoryItem(MAIN_HAND) end)
	C.eq(events:find("EQUIP_BIND_CONFIRM") ~= nil, true, "EQUIP_BIND_CONFIRM")
	local _, dialog = StaticPopup_Visible("EQUIP_BIND")
	C.eq(dialog ~= nil, true, "the question")
	C.eq(select(2, GetCursorInfo()), SHORTSWORD, "still on the cursor")
	Mecha.Click(dialog:GetButton1())
	C.eq(GetInventoryItemID("player", MAIN_HAND), SHORTSWORD, "worn after the answer")
	C.eq(C_Container.GetContainerItemID(0, 9), weapon, "the former weapon in the slot of the new one")
	pick(0, 9)
	PickupInventoryItem(MAIN_HAND)
	C.eq(GetInventoryItemID("player", MAIN_HAND), weapon, "changed back")
end)

case("inferred", "bags.equipped-bags", "wiki:API PickupBagFromSlot", function()
	PickupBagFromSlot(FIRST_BAG)
	C.eq(select(2, GetCursorInfo()), BAG, "the bag on the cursor")
	C.eq(bag(1), "1:2840x12", "its contents stay")
	PickupBagFromSlot(THIRD_BAG)
	C.eq(bag(1) .. "/" .. bag(3), "/1:2840x12", "the contents move with the bag")
	refused(ERR_BAG_IN_BAG, "a full bag in the backpack", function()
		PickupBagFromSlot(THIRD_BAG)
		pick(0, 9)
	end)
	refused(ERR_SLOT_ONLY_REAGENTBAG, "a bag in the slot for reagents", function()
		PickupBagFromSlot(FIRST_BAG)
		PutItemInBag(REAGENT_BAG)
	end)
	C.secure("A_Admin.AddBagItem(0, 10, 176398, 1)")
	pick(0, 10)
	PutItemInBag(REAGENT_BAG)
	C.eq(C_Container.GetContainerNumSlots(5) > 0, true, "a reagent bag in its slot")
	PickupBagFromSlot(REAGENT_BAG)
	DeleteCursorItem()
	C.eq(C_Container.GetContainerNumSlots(5), 0, "destroyed")
	PickupBagFromSlot(FIRST_BAG)
	pick(0, 9)
	C.eq(C_Container.GetContainerNumSlots(1), 0, "an empty bag comes off")
	pick(0, 9)
	PutItemInBag(FIRST_BAG)
	C.eq(C_Container.GetContainerNumSlots(1), 16, "and goes on again")
	C.eq(bag(0), "1:6948 2:159x5 3:4540x5", "the backpack")
end)

case("inferred", "cursor.delete", "wiki:API DeleteCursorItem", function()
	split(0, 2, 2)
	DeleteCursorItem()
	C.eq(bag(0), "1:6948 2:159x3 3:4540x5", "only the held part")
	pick(0, 3)
	DeleteCursorItem()
	C.eq(bag(0), "1:6948 2:159x3", "a stack")
	empty("after it is destroyed")
	PickupBagFromSlot(FIRST_BAG)
	local _, message = heard(DeleteCursorItem)
	C.eq(message, ERR_DESTROY_NONEMPTY_BAG, "a full bag")
	C.eq(bag(1), "1:2840x12", "its contents")
end)

case("inferred", "cursor.sell-and-send", "wiki:API PickupMerchantItem; wiki:API ClickSendMailItemButton", function()
	C.secure("A_Admin.OpenMerchant()")
	pick(0, 3)
	PickupMerchantItem(0)
	C.eq(bag(0), "1:6948 2:159x5", "sold")
	empty("after the sale")
	CloseMerchant()
	C.secure("A_Admin.OpenMailbox()")
	pick(0, 2)
	ClickSendMailItemButton(1)
	C.eq(select(2, GetSendMailItem(1)), WATER, "attached")
	C.eq(bag(0), "1:6948 2:159x5*", "an attachment stays in the bag, locked")
	empty("after the attachment")
	ClickSendMailItemButton(1, true)
	C.eq(bag(0), "1:6948 2:159x5", "removed from the letter")
	CloseMail()
end)

case("inferred", "bags.with-the-mouse", "lua:Blizzard_ItemButton and Blizzard_UIPanels_Game ContainerFrameItemButton", function()
	local function button(bagID, slot)
		for _, frame in ipairs(ContainerFrameContainer.ContainerFrames) do
			for _, item in frame:EnumerateValidItems() do
				if frame:IsShown() and item:GetBagID() == bagID and item:GetID() == slot then return item end
			end
		end
		error(("no button for slot %d of bag %d"):format(slot, bagID))
	end
	OpenAllBags()
	Mecha.AdvanceTime(0)
	Mecha.Drag(button(0, 1), button(0, 9))
	C.eq(bag(0), "2:159x5 3:4540x5 9:6948", "dragged to a free slot")
	Mecha.Click(button(0, 9))
	C.eq(button(0, 9).icon:IsDesaturated(), true, "the slot of a held item is grey")
	Mecha.Click(button(0, 2))
	C.eq(bag(0), "2:6948 3:4540x5 9:159x5", "clicked to another item")
	Mecha.Drag(button(0, 3), MainMenuBarBackpackButton)
	C.eq(bag(0), "1:4540x5 2:6948 9:159x5", "dragged to the button of the backpack")
	local events = heard(function() Mecha.Drag(button(0, 1), WorldFrame) end)
	C.eq(events:find("DELETE_ITEM_CONFIRM") ~= nil, true, "dropped on the world: DELETE_ITEM_CONFIRM")
	C.eq(select(2, GetCursorInfo()), BREAD, "still held while the dialog asks")
	StaticPopup_Hide("DELETE_ITEM")
	StaticPopup_Hide("DELETE_GOOD_ITEM")
	ClearCursor()
	C.eq(bag(0), "1:4540x5 2:6948 9:159x5", "not destroyed")
	CloseAllBags()
end)

C.done()
