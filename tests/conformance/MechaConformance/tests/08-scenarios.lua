local C = MechaConformance
local TYPES = "doc:RestrictedActionsConstantsDocumentation.lua AddOnRestrictionType"

local function restrictions()
	local out = {}
	for name, active in pairs(Mecha.Restrictions()) do
		if active then
			out[#out + 1] = name
		end
	end
	table.sort(out)
	return table.concat(out, " ")
end

-- Fixture.lua opened them. Blizzard's UI closes the windows once, as the first to hear of the new world.
C.inferred("login.windows-of-addons", "lua:Blizzard_Game/Shared/EventImplementation.lua HandlePlayerEnteringWorld", function()
	C.eq(MechaConfWindow_PLAYER_LOGIN:IsShown(), false, "opened at PLAYER_LOGIN")
	C.eq(MechaConfWindow_PLAYER_ENTERING_WORLD:IsShown(), true, "opened at PLAYER_ENTERING_WORLD")
end)

-- scenario, options, active restrictions
local situations = {
	{ "solo-idle", {}, "" }, { "combat", {}, "Combat" }, { "party-dungeon", {}, "Map" },
	{ "party-dungeon", { combat = true }, "Combat Map" }, { "mythic-plus", {}, "ChallengeMode Chat Map" },
	{ "mythic-plus", { combat = true }, "ChallengeMode Chat Combat Map" },
	{ "mythic-plus", { boss = true }, "ChallengeMode Chat Combat Encounter Map" }, { "raid-boss", {}, "Chat Combat Encounter Map" },
	{ "raid", {}, "Map" }, { "raid", { combat = true }, "Combat Map" }, -- assumed: as in a dungeon, no raid was measured
	{ "pvp-arena", {}, "Chat Combat Map PvPMatch" }, { "pvp-arena", { combat = false }, "Chat Map PvPMatch" },
	{ "pvp-battleground", {}, "Chat Combat Map PvPMatch" },
	{ "dead", {}, "" }, { "vehicle", {}, "" }, { "max-auras", {}, "" }, { "max-auras", { combat = true }, "Combat" },
}
for _, row in ipairs(situations) do
	local name, opts, expected = unpack(row)
	local option, value = next(opts)
	local id = option and ("%s.%s-%s"):format(name, option, tostring(value)) or name
	C.documented("scenario." .. id, TYPES, function()
		Mecha.ApplyScenario(name, opts)
		C.eq(restrictions(), expected, "active restrictions")
		C.eq(InCombatLockdown(), expected:find("Combat") ~= nil, "InCombatLockdown")
		Mecha.AdvanceTime(0.5)
		Mecha.Reset()
		C.eq(restrictions(), "", "restrictions after Reset")
		C.eq((IsInInstance()), false, "in an instance after Reset")
	end)
	C.inferred("scenario.no-blizzard-ui-errors." .. id, "lua:Blizzard UI (raises no errors in these situations in game)", function()
		assertNoErrors(function()
			Mecha.ApplyScenario(name, opts)
			Mecha.AdvanceTime(3)
			Mecha.Reset()
			Mecha.AdvanceTime(0.5)
		end)
	end)
end

C.inferred("scenario.situations", "Mecha: every scenario is in the list above", function()
	local listed = {}
	for _, row in ipairs(situations) do
		listed[row[1]] = true
	end
	for _, scenario in ipairs(Mecha.ListScenarios()) do
		C.eq(listed[scenario.name], true, scenario.name)
	end
end)

C.documented("scenario.dead-state", "doc:UnitDocumentation.lua UnitIsDead", function()
	Mecha.ApplyScenario("dead")
	C.eq(UnitIsDead("player"), true, "UnitIsDead")
	C.eq(UnitIsDeadOrGhost("player"), true, "UnitIsDeadOrGhost")
	Mecha.Resurrect()
	C.eq(UnitIsDead("player"), false, "after Resurrect")
end)

C.documented("scenario.arena-state", "doc:PvpInfoDocumentation.lua IsArena; wiki:API IsInInstance", function()
	Mecha.ApplyScenario("pvp-arena")
	C.eq(select(2, IsInInstance()), "arena", "instance type")
	C.eq(C_PvP.IsArena(), true, "C_PvP.IsArena")
	C.eq(UnitExists("arena1"), true, "arena1 exists")
	C.eq(GetNumArenaOpponentSpecs(), 3, "GetNumArenaOpponentSpecs")
	C.eq(GetArenaOpponentSpec(1), 64, "spec of arena1")
	Mecha.Reset()
	C.eq(GetNumArenaOpponentSpecs(), 0, "GetNumArenaOpponentSpecs after Reset")
end)

C.documented("scenario.battleground-state", "doc:PvpInfoDocumentation.lua IsBattleground; wiki:API IsInInstance", function()
	Mecha.ApplyScenario("pvp-battleground")
	C.eq(select(2, IsInInstance()), "pvp", "instance type")
	C.eq(C_PvP.IsBattleground(), true, "C_PvP.IsBattleground")
	C.eq(C_PvP.IsArena(), false, "C_PvP.IsArena")
	C.eq(IsInRaid(), true, "IsInRaid")
	C.eq(UnitExists("arena1"), false, "arena1 exists")
end)

C.documented("scenario.mythic-plus-state", "doc:ChallengeModeInfoDocumentation.lua", function()
	Mecha.ApplyScenario("mythic-plus", { level = 12 })
	C.eq(C_ChallengeMode.IsChallengeModeActive(), true, "IsChallengeModeActive")
	C.eq((C_ChallengeMode.GetActiveKeystoneInfo()), 12, "level")
end)

-- Every probed group had roles, whether it came from the group finder or was made by hand.
C.documented("scenario.party-roles", "client:12.2.0.71601-probe3.json and -probe4a.json unit.player and unit.party1.UnitGroupRolesAssigned", function()
	Mecha.ApplyScenario("solo-idle")
	C.eq(UnitGroupRolesAssigned("player"), "NONE", "a player alone")
	for _, row in ipairs({ { "party-dungeon", {} }, { "mythic-plus", { boss = true } } }) do
		Mecha.ApplyScenario(row[1], row[2])
		for _, unit in ipairs({ "player", "party1", "party2", "party3", "party4" }) do
			C.eq(UnitGroupRolesAssigned(unit) == "NONE", false, row[1] .. ", " .. unit .. " has no role")
		end
	end
end)

C.inferred("scenario.party-role-mix", "client:12.2.0.71601-probe3.json unit.party1.UnitGroupRolesAssigned (HEALER beside a TANK); the members are the simulator's", function()
	Mecha.ApplyScenario("party-dungeon")
	local counts = GetGroupMemberCounts()
	C.eq(strjoin(" ", counts.TANK, counts.HEALER, counts.DAMAGER, counts.NOROLE), "1 1 3 0", "tanks, healers, damage dealers, without a role")
	local spec = C_SpecializationInfo.GetSpecialization()
	C.eq(UnitGroupRolesAssigned("player"), (select(5, C_SpecializationInfo.GetSpecializationInfo(spec))), "role of the player")
end)

C.documented("scenario.keystone-completion-lifts-restriction", TYPES .. ".ChallengeMode (active and incomplete)", function()
	Mecha.ApplyScenario("mythic-plus")
	Mecha.CompleteKeystone()
	C.eq(Mecha.Restrictions().ChallengeMode, false, "ChallengeMode restriction")
end)

C.documented("scenario.encounter-end-lifts-restriction", TYPES .. ".Encounter (actively participating)", function()
	Mecha.ApplyScenario("raid-boss")
	Mecha.EndEncounter(true)
	C.eq(restrictions(), "Map", "restrictions after the kill")
end)

-- opts.size changes the raid; Reset brings the party back.
C.inferred("scenario.raid-size", "wiki:UnitId raidN; wiki:API GetRaidRosterInfo; roster rows are the simulator's", function()
	local before = { GetNumGroupMembers(), IsInRaid(), UnitName("party1") }
	for _, row in ipairs({ { "raid", nil, 30 }, { "raid", 10, 10 }, { "raid-boss", nil, 20 }, { "raid-boss", 25, 25 } }) do
		local name, size, expected = row[1], row[2], row[3]
		Mecha.ApplyScenario(name, { size = size })
		C.eq(IsInRaid(), true, name .. " IsInRaid")
		C.eq(GetNumGroupMembers(), expected, name .. " members")
		C.eq(UnitExists("raid" .. expected), true, name .. " last unit")
		C.eq(select(2, IsInInstance()), "raid", name .. " instance type")
	end
	Mecha.Reset()
	C.eq(GetNumGroupMembers(), before[1], "members after Reset")
	C.eq(IsInRaid(), before[2], "IsInRaid after Reset")
	C.eq(UnitName("party1"), before[3], "party1 after Reset")
end)

-- The header works on in combat, because its own secure code reacts to the roster.
C.inferred("scenario.raid-secure-header", "lua:SecureGroupHeaders.lua SecureGroupHeader_Update; roster rows are the simulator's", function()
	Mecha.ApplyScenario("raid", { size = 10 })
	local header = CreateFrame("Frame", nil, UIParent, "SecureGroupHeaderTemplate")
	header:SetPoint("CENTER")
	for name, value in pairs({
		template = "SecureUnitButtonTemplate", showRaid = true, point = "TOP",
		groupBy = "ASSIGNEDROLE", groupingOrder = "TANK,HEALER,DAMAGER,NONE",
	}) do
		header:SetAttribute(name, value)
	end
	local function roles()
		local out, index = {}, 1
		while header:GetAttribute("child" .. index) do
			local child = header:GetAttribute("child" .. index)
			if child:IsShown() then
				out[#out + 1] = UnitGroupRolesAssigned(child:GetAttribute("unit")):sub(1, 1)
			end
			index = index + 1
		end
		return table.concat(out)
	end
	header:Show()
	C.eq(roles(), "TT" .. "HH" .. ("D"):rep(6), "10 players by role")
	Mecha.EnterCombat()
	assertNotBlocked(function() Mecha.SetRaidSize(20) end)
	C.eq(roles(), "TT" .. "HHHH" .. ("D"):rep(14), "20 players, changed in combat")
	Mecha.LeaveCombat()
	header:Hide()
end)

-- How many creatures stand there is the simulator's choice. The client shows their plates in combat, or
-- always with nameplateShowAll.
C.inferred("scenario.enemies", "wiki:UnitId nameplateN; wiki:CVar nameplateShowAll; the units are the simulator's", function()
	for _, row in ipairs({
		{ "solo-idle", {}, 0 }, { "combat", {}, 3 }, { "combat", { enemies = 7 }, 7 }, { "party-dungeon", {}, 0 },
		{ "party-dungeon", { combat = true }, 5 }, { "mythic-plus", { combat = true }, 5 }, { "mythic-plus", { boss = true }, 1 },
		{ "raid", { combat = true }, 5 }, { "raid-boss", {}, 4 }, { "pvp-arena", {}, 3 }, { "pvp-battleground", {}, 4 },
	}) do
		local name, opts, expected = unpack(row)
		Mecha.ApplyScenario(name, opts)
		C.eq(#C_NamePlate.GetNamePlates(), expected, name .. " nameplates")
		for i = 1, expected do
			C.eq(UnitCanAttack("player", "nameplate" .. i), true, ("%s: nameplate%d can be attacked"):format(name, i))
		end
		C.eq(UnitExists("nameplate" .. expected + 1), false, name .. ": one more unit")
	end
	Mecha.Reset()
	C.eq(#C_NamePlate.GetNamePlates(), 0, "nameplates after Reset")
end)

-- The client's default for useLegacyBossFrames is 1; with 0 the boss frames are compact unit frames.
C.inferred("scenario.boss-frames", "lua:Blizzard_UnitFrame/Mainline/TargetFrame.lua BossTargetFrameMixin, BossFrame/BossFrame.lua BossFrameContainerMixin", function()
	local before = C_CVar.GetCVar("useLegacyBossFrames")
	for _, row in ipairs({ { "1", BossTargetFrameContainer, BossFrameContainer }, { "0", BossFrameContainer, BossTargetFrameContainer } }) do
		local value, used, other = unpack(row)
		C_CVar.SetCVar("useLegacyBossFrames", value)
		Mecha.ApplyScenario("raid-boss")
		C.eq(used:IsVisible(), true, "useLegacyBossFrames " .. value .. ": its container")
		C.eq(other:IsVisible(), false, "useLegacyBossFrames " .. value .. ": the other container")
		Mecha.Reset()
		C.eq(used:IsVisible(), false, "useLegacyBossFrames " .. value .. ": after Reset")
	end
	C_CVar.SetCVar("useLegacyBossFrames", before)
end)

C.documented("scenario.nameplate-events", "doc:NamePlateDocumentation.lua NAME_PLATE_UNIT_ADDED, NAME_PLATE_UNIT_REMOVED", function()
	local log, frame = {}, CreateFrame("Frame")
	frame:RegisterEvent("NAME_PLATE_UNIT_ADDED")
	frame:RegisterEvent("NAME_PLATE_UNIT_REMOVED")
	frame:SetScript("OnEvent", function(_, event, unit)
		local plate = C_NamePlate.GetNamePlateForUnit(unit)
		log[#log + 1] = (event:find("ADDED") and "+" or "-") .. unit:match("%d+$") .. (plate and "" or " without a plate")
	end)
	Mecha.ApplyScenario("combat", { enemies = 2 })
	Mecha.SetEnemies(1)
	Mecha.Reset()
	C.eq(table.concat(log, " "), "+1 +2 -2 -1", "plates")
end)

C.documented("mecha.units", "doc:UnitDocumentation.lua UNIT_SPELLCAST_START, UNIT_SPELLCAST_INTERRUPTED, UNIT_SPELLCAST_SUCCEEDED, UNIT_HEALTH", function()
	Mecha.ApplyScenario("combat", { enemies = 0 })
	local guid = Mecha.AddUnit({ name = "Mecha Test Unit", level = 7, healthMax = 200 })
	local unit = UnitTokenFromGUID(guid)
	C.eq(unit, "nameplate1", "token")
	C.eq(UnitName(unit), "Mecha Test Unit", "name")
	C.eq(UnitLevel(unit), 7, "level")
	local seen, frame = {}, CreateFrame("Frame")
	for _, event in ipairs({ "UNIT_SPELLCAST_START", "UNIT_SPELLCAST_INTERRUPTED", "UNIT_SPELLCAST_SUCCEEDED", "UNIT_HEALTH" }) do
		frame:RegisterUnitEvent(event, unit)
	end
	frame:SetScript("OnEvent", function(_, event) seen[#seen + 1] = event:match("[^_]+$") end)
	Mecha.StartCast(unit, 133, 2)
	C.eq(issecretvalue((UnitCastingInfo(unit))), true, "a cast in combat is secret")
	Mecha.StopCast(unit, "player")
	C.eq(UnitCastingInfo(unit), nil, "after the interrupt")
	Mecha.StartCast(unit, 133, 2)
	Mecha.AdvanceTime(2.2)
	Mecha.SetUnitHealth(unit, 50)
	C.eq(table.concat(seen, " "), "START INTERRUPTED START SUCCEEDED HEALTH", "events")
	Mecha.RemoveUnit(guid)
	C.eq(UnitExists(unit), false, "exists after RemoveUnit")
end)

C.documented("scenario.aura-count", "doc:UnitAuraDocumentation.lua GetUnitAuras", function()
	Mecha.ApplyScenario("max-auras")
	C.eq(#C_UnitAuras.GetUnitAuras("player", "HARMFUL"), 40, "debuffs")
	Mecha.Reset()
	C.eq(#C_UnitAuras.GetUnitAuras("player", "HARMFUL"), 0, "debuffs after Reset")
end)

C.documented("mecha.wait-for-event", "doc:RestrictedActionsDocumentation.lua; wiki:PLAYER_REGEN_DISABLED", function()
	Mecha.WaitForEvent("PLAYER_REGEN_DISABLED", 1, Mecha.EnterCombat)
	C.eq(Mecha.WaitForEvent("UNIT_FLAGS", 1, Mecha.LeaveCombat), "player", "event argument")
	C.raises(function() Mecha.WaitForEvent("PLAYER_REGEN_DISABLED", 0.2) end, "waiting for an event that does not fire")
end)

C.documented("mecha.click-and-hover", "doc:SimpleButtonAPIDocumentation.lua OnClick; doc:SimpleFrameAPIDocumentation.lua OnEnter, OnLeave", function()
	local log = {}
	local button = CreateFrame("Button", nil, UIParent)
	button:SetSize(20, 20)
	button:SetPoint("CENTER")
	button:EnableMouse(true)
	button:RegisterForClicks("LeftButtonUp", "RightButtonUp")
	button:SetScript("OnClick", function(_, which) log[#log + 1] = which .. tostring(issecure()) end)
	button:SetScript("OnEnter", function() log[#log + 1] = "enter" end)
	button:SetScript("OnLeave", function() log[#log + 1] = "leave" end)
	Mecha.Hover(button)
	Mecha.Click(button)
	Mecha.Click(button, "RightButton")
	Mecha.Unhover()
	C.eq(log[1], "enter", "first script")
	C.eq(log[2], "LeftButtonfalse", "click, run as addon code")
	C.eq(log[3], "RightButtonfalse", "right click")
	C.eq(log[#log], "leave", "last script")
end)

-- A dropdown of Blizzard's is an intrinsic frame: the script that opens it is not the one that GetScript returns.
C.documented("mecha.menus", "ui:Blizzard_Menu/DropdownButton.xml OnMouseDown_Intrinsic", function()
	local chosen
	local function choose(value) chosen = value end
	local function isChosen(value) return chosen == value end
	local dropdown = CreateFrame("DropdownButton", nil, UIParent, "WowStyle1DropdownTemplate")
	dropdown:SetPoint("CENTER")
	dropdown:SetupMenu(function(_, root)
		root:CreateRadio("One", isChosen, choose, 1)
		root:CreateRadio("|cffff0000Two|r", isChosen, choose, 2)
		root:CreateButton("More"):CreateButton("Three", choose, 3)
	end)
	C.raises(function() Mecha.ChooseFromMenu("Two") end, "without an open menu")
	Mecha.Click(dropdown)
	C.eq(dropdown:IsMenuOpen(), true, "open after a click")
	Mecha.ChooseFromMenu("Two")
	C.eq(chosen, 2, "an entry")
	Mecha.Click(dropdown)
	local message = C.raises(function() Mecha.ChooseFromMenu("Four") end, "an unknown entry")
	C.eq(message:find("the menu has One, Two, More", 1, true) ~= nil, true, message)
	Mecha.ChooseFromMenu("More", "Three")
	C.eq(chosen, 3, "an entry of a submenu")
	C.eq(dropdown:IsMenuOpen(), false, "open afterwards")
end)

C.documented("mecha.run-tainted-owner", "wiki:API issecurevariable", function()
	Mecha.RunTainted("OtherAddon", function() MechaConfOther = 1 end)
	assertTainted("MechaConfOther", "OtherAddon")
end)

C.done()
