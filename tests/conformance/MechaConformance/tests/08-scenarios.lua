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

for _, row in ipairs({
	{ "solo-idle", {}, "" }, { "combat", {}, "Combat" }, { "party-dungeon", {}, "Map" },
	{ "party-dungeon", { combat = true }, "Combat Map" }, { "mythic-plus", {}, "ChallengeMode Chat Map" },
	{ "mythic-plus", { combat = true }, "ChallengeMode Chat Combat Map" }, { "raid-boss", {}, "Chat Combat Encounter Map" },
	{ "raid", {}, "Map" }, { "raid", { combat = true }, "Combat Map" }, -- assumed: as in a dungeon, no raid was measured
	{ "pvp-arena", {}, "Chat Combat Map PvPMatch" }, { "pvp-arena", { combat = false }, "Chat Map PvPMatch" },
	{ "dead", {}, "" }, { "vehicle", {}, "" }, { "max-auras", {}, "" }, { "max-auras", { combat = true }, "Combat" },
}) do
	local name, opts, expected = unpack(row)
	C.documented(("scenario.%s%s"):format(name, next(opts) and ".combat-" .. tostring(opts.combat) or ""), TYPES, function()
		Mecha.ApplyScenario(name, opts)
		C.eq(restrictions(), expected, "active restrictions")
		C.eq(InCombatLockdown(), expected:find("Combat") ~= nil, "InCombatLockdown")
		Mecha.AdvanceTime(0.5)
		Mecha.Reset()
		C.eq(restrictions(), "", "restrictions after Reset")
		C.eq((IsInInstance()), false, "in an instance after Reset")
	end)
end

for _, name in ipairs({ "solo-idle", "combat", "party-dungeon", "mythic-plus", "raid", "raid-boss", "pvp-arena", "dead", "vehicle", "max-auras" }) do
	C.inferred("scenario.no-blizzard-ui-errors." .. name, "lua:Blizzard UI (raises no errors in these situations in game)", function()
		assertNoErrors(function()
			Mecha.ApplyScenario(name)
			Mecha.AdvanceTime(0.5)
		end)
	end)
end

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
	button:SetScript("OnClick", function(_, which) log[#log + 1] = which .. tostring(issecure()) end)
	button:SetScript("OnEnter", function() log[#log + 1] = "enter" end)
	button:SetScript("OnLeave", function() log[#log + 1] = "leave" end)
	Mecha.Hover(button)
	Mecha.Click(button)
	Mecha.Click(button, "RightButton")
	Mecha.Unhover()
	C.eq(log[1], "enter", "first script")
	C.eq(log[2], "LeftButtonfalse", "click, run as addon code")
	C.eq(log[#log], "leave", "last script")
end)

C.documented("mecha.run-tainted-owner", "wiki:API issecurevariable", function()
	Mecha.RunTainted("OtherAddon", function() MechaConfOther = 1 end)
	assertTainted("MechaConfOther", "OtherAddon")
end)

C.done()
