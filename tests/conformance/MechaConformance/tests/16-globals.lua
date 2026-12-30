local C = MechaConformance
-- The globals that a client of 12.2.0.71509 has, as Ketho's addon wrote them down.
local DUMP = "client:github.com/Ketho/BlizzardInterfaceResources/tree/ptr2/Resources/"

local function present(names)
	local found = {}
	for name in names:gmatch("%S+") do
		if _G[name] ~= nil or rawget(_G, name) ~= nil then found[#found + 1] = name end
	end
	return table.concat(found, " ")
end

C.documented("globals.no-libraries-of-plain-lua", DUMP .. "GlobalAPI.lua", function()
	C.eq(present("debug io os package require dofile loadfile load module"), "", "libraries")
	C.eq(table.unpack, nil, "table.unpack")
	C.eq(math.mod, nil, "math.mod")
	C.eq(type(unpack) .. type(debugstack) .. type(date) .. type(table.concat), "functionfunctionfunctionfunction", "what is there")
end)

C.documented("globals.no-functions-of-older-clients", DUMP .. "GlobalAPI.lua", function()
	C.eq(present([[
		UnitBuff UnitDebuff UnitAura GetSpellInfo GetSpellLink GetMouseFocus GetAddOnMetadata SendAddonMessage
		GetContainerItemInfo GetContainerNumSlots UseContainerItem PickupContainerItem GetNumPartyMembers
		GetNumRaidMembers GetLootMethod GetFactionInfoByID GetWatchedFactionInfo GetSkillLineInfo GetNumTalentTabs
		InterfaceOptions_AddCategory IsSpellInRange IsCurrentSpell PickupSpell GetQuestLogTitle FireEvent]]), "", "old functions")
	for name in pairs(_G) do
		if name == "UnitBuff" or name == "debug" then error(name .. " is in pairs(_G)") end
	end
end)

-- `mecha check` lists what an addon uses and the client lacks. For that the engine has to know what it took away.
C.documented("globals.old-functions-are-known-as-missing", DUMP .. "GlobalAPI.lua", function()
	for name in ("UnitBuff UnitAura GetMouseFocus IsSpellInRange IsCurrentSpell PickupSpell os"):gmatch("%S+") do
		C.eq(C.secure("return A_Admin.IsHostGlobal(...)", name), true, name)
	end
	C.eq(C.secure("return A_Admin.IsHostGlobal(...)", "UnitName"), false, "a function that the client has")
end)

C.documented("globals.no-constants-of-older-clients", DUMP .. "GlobalAPI.lua, LuaEnum.lua", function()
	C.eq(present([[
		LE_ITEM_QUALITY_COMMON LE_QUEST_TAG_TYPE_PVP LE_SCRIPT_BINDING_TYPE_EXTRINSIC LE_WORLD_QUEST_QUALITY_RARE
		MIRRORTIMER_NUMTIMERS MAX_NUM_TALENTS GAME_LOCALE C_Vignettes]]), "", "old constants")
	C.eq(Constants.InventoryConstants.NumBankBagSlots, nil, "the bags of the old bank")
	C.eq(Constants.InventoryConstants.NumBagSlots, 4, "a constant that is still there")
	C.eq(Enum.ItemQuality.Common, 1, "what replaced LE_ITEM_QUALITY_COMMON")
	-- Fixture.lua set it while the addon loaded.
	C.eq(MAX_PLAYER_LEVEL, 77, "an addon's own value under an old name")
end)

C.documented("globals.colours-and-texts-of-the-client", "client:wago.tools/db2/GlobalColor and GlobalStrings, build 12.2.0.71601", function()
	C.eq(NORMAL_FONT_COLOR:GenerateHexColor(), "ffffd200", "a colour")
	C.eq(HOUSING_GROUPED_TEXT_COLOR:GenerateHexColor(), "ff7483ff", "a colour that is new in 12.2")
	C.eq(ERR_NOT_IN_COMBAT, "You can't do that while in combat", "a text")
	C.eq(CHARACTER_SELECT_SHOW_REWARDS, nil, "a text of the character selection")
	C.eq(MECHA_CONFORMANCE_NOT_THERE_COLOR, nil, "a colour that the client does not have")
	C.eq(ERR_MECHA_CONFORMANCE_NOT_THERE, nil, "a text that the client does not have")
end)

C.documented("globals.deprecated-functions-of-blizzard-stay", "ui:Blizzard_DeprecatedChatInfo/Deprecated_ChatInfo.lua", function()
	C.eq(GetCVarBool("loadDeprecationFallbacks"), true, "the default of the CVar")
	for _, name in ipairs({ "SendChatMessage", "DoEmote", "GetSpecialization", "GetSpecializationInfo", "IsPlayerSpell", "GetActionInfo" }) do
		C.eq(type(_G[name]), "function", name)
	end
	C.eq(GetSpecialization, C_SpecializationInfo.GetSpecialization, "the same function")
end)

C.documented("globals.an-addon-may-use-the-names", DUMP .. "GlobalAPI.lua", function()
	local before = rawget(_G, "GetMouseFocus")
	GetMouseFocus = function() return "own" end
	C.eq(GetMouseFocus(), "own", "own function")
	debug = "own"
	C.eq(debug, "own", "own value")
	-- Blizzard's templates still work: a method called through a secure handler.
	local handler = CreateFrame("Frame", nil, UIParent, "SecureHandlerBaseTemplate")
	handler.Answer = function(_, value) handler.answered = value end
	handler:Execute([[ self:CallMethod("Answer", 5) ]])
	C.eq(handler.answered, 5, "CallMethod")
	GetMouseFocus, debug = before, nil
end)

C.documented("globals.addon-metadata", "ui:Blizzard_AddOnList/AddonList.lua AddonList_Update; wiki:API C_AddOns.GetAddOnMetadata", function()
	local get = C_AddOns.GetAddOnMetadata
	C.eq(get("MechaConformance", "Title"), "Mecha Conformance", "title")
	C.eq(get("MechaConformance", "X-Token"), "@project-version@", "a token that only a packager knows")
	C.eq(get("MechaConformance", "Version"), nil, "a field that is not there")
	C.eq(get("MechaConformance", "Group"), "MechaConformance", "an addon without others like it")
end)

C.documented("globals.slots-of-the-bank-tabs", "wiki:API C_Container.ContainerIDToInventoryID; wiki:InventorySlotID", function()
	local slot, bag = C_Container.ContainerIDToInventoryID, Enum.BagIndex
	C.eq(slot(bag.CharacterBankTab_1), 64, "first tab of the character's bank")
	C.eq(slot(bag.CharacterBankTab_6), 69, "sixth tab of the character's bank")
	C.eq(slot(bag.AccountBankTab_1), 101, "first tab of the warband's bank")
	C.eq(slot(bag.AccountBankTab_5), 105, "fifth tab of the warband's bank")
	C.eq(slot(bag.Backpack), nil, "the backpack")
end)

C.documented("globals.widget-containers-have-their-lists", "ui:Blizzard_UIWidgets/Blizzard_UIWidgetManager.lua RegisterForWidgetSet", function()
	for _, name in ipairs({ "UIWidgetTopCenterContainerFrame", "UIWidgetBelowMinimapContainerFrame" }) do
		C.eq(type(_G[name].widgetFrames), "table", name)
	end
	C.eq(C_UIWidgetManager.GetWidgetSetInfo(-5), nil, "a set that the client does not have")
end)

-- The close button of this window is declared with parentKey="$parent.CloseButton", and addons that skin it read that key.
C.documented("globals.parent-key-as-written", "ui:Blizzard_TokenUI/Blizzard_TokenUI.xml TokenFramePopup; addon:ElvUI", function()
	C_AddOns.LoadAddOn("Blizzard_TokenUI")
	C.eq(type(TokenFramePopup["$parent.CloseButton"]), "table", "the key with the $parent")
	C.eq(rawget(TokenFramePopup, "CloseButton"), nil, "the key without it")
end)

local function holds(condition) return (SecureCmdOptionParse("[" .. condition .. "] yes; no")) == "yes" end

C.documented("macro.equipped-types", "client:12.2.0.71601-probe9.json macro.equipped:Cloth and macro.worn:Cloth", function()
	-- The breastplate of the simulated paladin.
	for _, name in ipairs({ "Plate", "plate", "Cloth/Plate", "Armor" }) do C.eq(holds("equipped:" .. name), true, name) end
	C.eq(holds("worn:Plate"), true, "worn")
	C.eq(holds("equipped:Leather"), false, "leather")
	C.eq(holds("noequipped:Leather"), true, "no leather")
end)

C.documented("macro.known-names", "wiki:Macro conditionals#known:name, known:spellID", function()
	local name = C_Spell.GetSpellName(6603)
	C.eq(holds("known:6603"), true, "ID")
	C.eq(holds("known:" .. name), true, name)
	C.eq(holds("known:No Such Spell"), false, "an unknown name")
end)

C.documented("macro.cursor", "wiki:Macro conditionals#cursor", function()
	C.eq(holds("cursor"), false, "empty")
	C_Spell.PickupSpell(6603)
	C.eq(holds("cursor"), true, "with a spell")
	ClearCursor()
	C.eq(holds("cursor"), false, "empty again")
end)

C.inferred("macro.groups", "wiki:Macro conditionals#party, raid", function()
	Mecha.ApplyScenario("party-dungeon")
	C.eq(holds("@party1,party"), true, "party member")
	C.eq(holds("@party1,raid"), false, "no raid")
	C.eq(holds("@player,party"), false, "the player is not in it")
	Mecha.ApplyScenario("raid")
	C.eq(holds("@raid2,raid"), true, "raid member")
	Mecha.Reset()
end)

C.inferred("macro.pvpcombat", "wiki:Macro conditionals#pvpcombat", function()
	C.eq(holds("pvpcombat"), false, "open world")
	Mecha.ApplyScenario("pvp-arena")
	C.eq(holds("pvpcombat"), true, "arena")
	Mecha.Reset()
end)

C.documented("macro.state-driver-of-a-bar", "ui:Blizzard_FrameXML/SecureStateDriver.lua", function()
	local bar = CreateFrame("Frame", nil, UIParent, "SecureHandlerStateTemplate")
	RegisterStateDriver(bar, "page", "[possessbar] possess; [overridebar] override; main")
	Mecha.AdvanceTime(0.5)
	C.eq(bar:GetAttribute("state-page"), "main", "at first")
	A_Admin.SetPossessBarVisible(true)
	Mecha.AdvanceTime(0.5)
	C.eq(bar:GetAttribute("state-page"), "possess", "with the possess bar")
	A_Admin.SetPossessBarVisible(false)
	UnregisterStateDriver(bar, "page")
end)

C.documented("camera.info", "client:12.2.0.71601-probe9 default.GetUICameraInfo", function()
	local values = { GetUICameraInfo(82) }
	C.eq(#values, 10, "values")
	assertTrue(math.abs(values[1] - 3.2697367668152) < 1e-9, "x of 82")
	C.eq(values[8], -1, "variation of 82")
	C.eq(values[10], false, "centre of 82")
	C.eq((select(10, GetUICameraInfo(238))), true, "centre of 238")
	C.eq((GetUICameraInfo(0)), 0, "no such camera")
end)

C.documented("unit.no-battle-pet", "client:12.2.0.71601-probe9 unit.*", function()
	C.eq(UnitBattlePetType("player"), nil, "type")
	C.eq(UnitExists("boss5"), false, "nobody")
	C.eq((UnitDistanceSquared("boss5")), 0, "distance to nobody")
	C.eq((select(2, UnitDistanceSquared("boss5"))), false, "not known")
end)

C.inferred("unit.distance-in-a-group", "wiki:API UnitDistanceSquared", function()
	Mecha.ApplyScenario("party-dungeon")
	local distance, checked = UnitDistanceSquared("party1")
	C.eq(checked, true, "known")
	C.eq(distance < 40 * 40, true, "within the range of heals")
	Mecha.Reset()
end)

C.done()
