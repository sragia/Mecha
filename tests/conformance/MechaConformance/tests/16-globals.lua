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

C.done()
