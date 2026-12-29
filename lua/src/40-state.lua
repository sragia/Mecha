-- Game state transitions. Each fires the events the client would, in order.
--
-- `I.ctx` mirrors the inputs of A_Admin.SetRestrictionContext: the engine takes them all at once.

local TYPE = { Combat = 0, Encounter = 1, ChallengeMode = 2, PvPMatch = 3, Map = 4, Chat = 5 }
I.restrictionTypes = TYPE

I.ctx = { encounter = false, pvp = 0, map = false }

local function pushContext()
	local ctx = I.ctx
	A_Admin.SetRestrictionContext(ctx.encounter, 0, ctx.pvp, ctx.map and 1 or 0, 0, ctx.map)
end

local function setChatRestrictions(enabled)
	-- The chat restriction only follows its context while this CVar is on.
	if enabled then
		if I.chatCVar == nil then
			-- The CVar is not in the client's list, so SetCVar refuses it without a registration.
			C_CVar.RegisterCVar("addonChatRestrictionsEnabled")
			I.chatCVar = C_CVar.GetCVar("addonChatRestrictionsEnabled") or false
		end
		C_CVar.SetCVar("addonChatRestrictionsEnabled", "1")
	elseif I.chatCVar ~= nil then
		C_CVar.SetCVar("addonChatRestrictionsEnabled", I.chatCVar or "0")
		I.chatCVar = nil
	end
end

-- Mecha.Restrictions() -> { Combat = bool, Encounter = bool, ... } as the client reports them.
Mecha.Restrictions = I.entry(function()
	local out = {}
	for name, kind in pairs(TYPE) do
		out[name] = C_RestrictedActions.IsAddOnRestrictionActive(kind)
	end
	return out
end)

-- Combat ---------------------------------------------------------------------------------------

local probe = CreateFrame("Frame")
probe:RegisterEvent("PLAYER_REGEN_DISABLED")
probe:SetScript("OnEvent", function()
	I.lockdownDuringRegenEvent = InCombatLockdown()
end)

local function enterCombat()
	if not InCombatLockdown() then
		A_Admin.SetInCombat(true)
		I.fire("UNIT_FLAGS", "player")
	end
end

local function leaveCombat()
	if InCombatLockdown() then
		A_Admin.SetInCombat(false)
		I.fire("UNIT_FLAGS", "player")
	end
end

Mecha.EnterCombat = I.entry(enterCombat)
Mecha.LeaveCombat = I.entry(leaveCombat)

-- Instances ------------------------------------------------------------------------------------

-- info: name, type, difficulty, maxPlayers, zoneID, restricted (default true)
local function changeWorld(apply)
	I.fire("PLAYER_LEAVING_WORLD")
	A_Admin.ClearWorldUnits()
	apply()
	I.fire("PLAYER_ENTERING_WORLD", false, false)
	I.fire("UPDATE_INSTANCE_INFO")
	I.fire("PLAYER_DIFFICULTY_CHANGED")
end

local function enterInstance(info)
	I.homeZone = I.homeZone or GetZoneText()
	changeWorld(function()
		A_Admin.SetInstanceInfo(info.name, info.type, info.difficulty, info.maxPlayers)
		A_Admin.SetInInstance(true)
		I.ctx.map = info.restricted ~= false
		setChatRestrictions(I.ctx.map)
		pushContext()
		A_Admin.SetZone(info.name, info.zoneID or 0)
	end)
	I.inInstance = true
end

local function leaveInstance()
	if not I.inInstance then
		return
	end
	changeWorld(function()
		A_Admin.SetInstanceInfo("", "none", 0, 0)
		A_Admin.SetInInstance(false)
		I.ctx.map = false
		pushContext()
		setChatRestrictions(false)
		A_Admin.SetZone(I.homeZone or "", 0)
	end)
	I.inInstance = nil
end

Mecha.EnterInstance = I.entry(function(info)
	enterInstance(I.clean(info))
end)
Mecha.LeaveInstance = I.entry(leaveInstance)

-- Encounters -----------------------------------------------------------------------------------

-- In a raid the tanks and damage dealers target the boss, as they would in the fight.
local function targetBoss(target)
	for i = 2, IsInRaid() and GetNumGroupMembers() or 0 do
		local unit = "raid" .. i
		if not target or (UnitGroupRolesAssigned(unit) ~= "HEALER" and UnitIsConnected(unit) and not UnitIsDead(unit)) then
			A_Admin.SetUnitTarget(unit, target)
		end
	end
end

local function startEncounter(info)
	if I.encounter then
		error("an encounter is already in progress", 0)
	end
	info = I.clean(info or {})
	local _, _, difficulty, _, maxPlayers = GetInstanceInfo()
	I.encounter = {
		id = info.id or 1,
		name = info.name or "Mecha Test Boss",
		difficulty = info.difficulty or difficulty,
		size = info.size or (IsInRaid() and GetNumGroupMembers()) or maxPlayers,
	}
	local e = I.encounter
	-- The level of a raid boss is hidden.
	local boss = A_Admin.AddWorldUnit({
		name = e.name, npc = 90100, token = "boss1", level = IsInRaid() and -1 or UnitLevel("player") + 2,
		classification = IsInRaid() and "worldboss" or "elite",
		health = info.health or 900000000, healthMax = info.maxHealth or 1000000000,
	})
	A_Admin.TargetWorldUnit(boss)
	targetBoss("target")
	enterCombat()
	I.ctx.encounter = true
	I.fire("ENCOUNTER_START", e.id, e.name, e.difficulty, e.size)
	pushContext()
	I.fire("INSTANCE_ENCOUNTER_ENGAGE_UNIT")
end

local function endEncounter(success)
	local e = I.encounter
	if not e then
		return
	end
	I.encounter = nil
	I.ctx.encounter = false
	I.fire("ENCOUNTER_END", e.id, e.name, e.difficulty, e.size, success and 1 or 0, {})
	pushContext()
	if success then
		I.fire("BOSS_KILL", e.id, e.name)
	end
	if UnitExists("boss1") then
		A_Admin.RemoveWorldUnit("boss1")
	end
	I.fire("INSTANCE_ENCOUNTER_ENGAGE_UNIT")
	targetBoss(nil)
	A_Admin.ClearTarget()
	leaveCombat()
end

Mecha.StartEncounter = I.entry(startEncounter)
Mecha.EndEncounter = I.entry(function(success)
	endEncounter(success ~= false)
end)

-- Keystones ------------------------------------------------------------------------------------

local KEY_MAP = 90001

local function startKeystone(info)
	info = I.clean(info or {})
	local timeLimit = info.timeLimit or 1800
	A_Admin.SetChallengeModeMapInfo(KEY_MAP, {
		name = info.name or "Mecha Test Dungeon", id = KEY_MAP, timeLimit = timeLimit,
		backgroundTexture = 0, mapID = info.mapID or KEY_MAP,
	})
	A_Admin.StartChallengeRun({
		mapChallengeModeID = KEY_MAP, eventMapID = info.mapID or KEY_MAP, level = info.level or 10,
		affixIDs = info.affixes or {}, wasActiveKeystoneCharged = true,
		numDeaths = info.deaths or 0, timeLost = (info.deaths or 0) * 5,
	})
	A_Admin.StartWorldElapsedTimer(1, info.name or "Mecha Test Dungeon", 1, info.elapsed or 0)
	A_Admin.SetScenarioCriteria(
		{ stepID = 1, title = info.name or "Mecha Test Dungeon", description = "" }, {
			{ criteriaID = 90002, description = "Mecha Test Boss defeated", criteriaType = 165,
				quantity = 0, totalQuantity = 1, quantityString = "0" },
			{ criteriaID = 90003, description = "Enemy Forces", isWeightedProgress = true,
				quantity = info.forces or 0, totalQuantity = 100,
				quantityString = (info.forces or 0) .. "%" },
		})
	I.keystone = { level = info.level or 10 }
end

local function clearKeystone()
	if I.keystone then
		I.keystone = nil
		A_Admin.ClearChallengeRun()
	end
end

Mecha.StartKeystone = I.entry(startKeystone)
Mecha.CompleteKeystone = I.entry(function()
	local key = I.keystone
	if not key then
		error("no keystone run is active", 0)
	end
	I.keystone = nil
	A_Admin.CompleteChallengeRun({
		mapChallengeModeID = KEY_MAP, level = key.level, time = 1500000, onTime = true,
		keystoneUpgradeLevels = 1, practiceRun = false, oldOverallDungeonScore = 0,
		newOverallDungeonScore = 0, isEligibleForScore = false, isMapRecord = false,
		isAffixRecord = false, members = {},
	})
end)

-- PvP ------------------------------------------------------------------------------------------

local MATCH = Enum.PvPMatchState or { Inactive = 0, Waiting = 1, StartUp = 2, Engaged = 3 }
local OPPONENTS = {
	{ name = "Enemymage", class = 8, spec = 64 }, { name = "Enemyrogue", class = 4, spec = 259 },
	{ name = "Enemypriest", class = 5, spec = 256 }, { name = "Enemywarrior", class = 1, spec = 71 },
	{ name = "Enemydruid", class = 11, spec = 105 },
}

local function setMatchState(stage)
	A_Admin.SetBattlefieldScoreboard(("{\"stage\":%d}"):format(stage))
	I.ctx.pvp = stage
	pushContext()
end

-- info: size, the arena opponents, or with `battleground` the enemy players around the player
local function startMatch(info)
	I.match = true
	A_Admin.SetBattlefieldArena(not info.battleground)
	A_Admin.SetPvPMatch({ brawl = false, soloShuffle = false, factional = info.battleground == true })
	A_Admin.SetPvPEnabled(true)
	I.fire("PLAYER_ENTERING_BATTLEGROUND")
	for i = 1, info.size or 3 do
		local o = OPPONENTS[(i - 1) % #OPPONENTS + 1]
		local token = not info.battleground and "arena" .. i or nil
		A_Admin.AddWorldUnit({ name = o.name, player = true, class = o.class, spec = o.spec, token = token })
	end
	setMatchState(MATCH.StartUp or 2)
	I.fire("PVP_MATCH_ACTIVE")
	setMatchState(MATCH.Engaged or 3)
	I.fire("PVP_MATCH_STATE_CHANGED")
end

local function endMatch()
	if not I.match then
		return
	end
	setMatchState(MATCH.Inactive or 0)
	I.fire("PVP_MATCH_INACTIVE")
	I.fire("PVP_MATCH_STATE_CHANGED")
	A_Admin.ClearWorldUnits()
	A_Admin.SetBattlefieldArena(false)
	A_Admin.SetPvPEnabled(false)
	I.match = nil
end
Mecha.EndArena = I.entry(endMatch)

-- Death ----------------------------------------------------------------------------------------

local function die(info)
	I.maxHealth = UnitHealthMax("player")
	A_Admin.SetPlayerHealth(0, I.maxHealth)
	A_Admin.SetReleaseTimeRemaining(info.releaseTime or 360)
	I.fire("PLAYER_DEAD")
	leaveCombat()
	I.dead = true
end

local function resurrect()
	if not I.dead then
		return
	end
	I.dead = nil
	A_Admin.SetReleaseTimeRemaining(0)
	A_Admin.SetPlayerHealth(I.maxHealth, I.maxHealth)
	I.fire("PLAYER_ALIVE")
end

Mecha.Die = I.entry(function(info)
	die(I.clean(info or {}))
end)
Mecha.Resurrect = I.entry(resurrect)

-- Vehicles -------------------------------------------------------------------------------------

local VEHICLE_GUID = "Vehicle-0-0-0-0-90001-0000000001"

local function enterVehicle()
	I.fire("UNIT_ENTERING_VEHICLE", "player", true, true, 0, VEHICLE_GUID, true, false)
	A_Admin.EnterVehicle({
		seats = { { controlType = "Root", ejectable = false, canSwitch = false } },
		playerSeat = 1, indicatorID = 0, vehicleGUID = VEHICLE_GUID, showVehicleFrame = true,
		mayChooseExit = true, hasPitch = false, hidesPetFrame = true, hasComboPoints = false,
	})
	I.fire("UPDATE_VEHICLE_ACTIONBAR")
	I.inVehicle = true
end

local function exitVehicle()
	if I.inVehicle then
		I.inVehicle = nil
		I.fire("UNIT_EXITING_VEHICLE", "player")
		VehicleExit()
		I.fire("UPDATE_VEHICLE_ACTIONBAR")
	end
end

Mecha.EnterVehicle = I.entry(enterVehicle)
Mecha.ExitVehicle = I.entry(exitVehicle)

-- Auras and group ------------------------------------------------------------------------------

I.auras = {}
local function addAura(kind, spellID, name, duration, stacks, dispel)
	if kind == "HARMFUL" then
		A_Admin.AddDebuff(spellID, name, "136207", duration, stacks, dispel)
	else
		A_Admin.AddBuff(spellID, name, 135987, duration, stacks)
	end
	I.auras[spellID] = kind
end

local function clearAuras()
	for spellID in pairs(I.auras) do
		A_Admin.RemoveBuff(spellID)
	end
	I.auras = {}
end

local function rememberGroup()
	I.homeGroup = I.homeGroup or { raid = IsInRaid(), members = GetNumGroupMembers() }
end

local function setParty(size)
	rememberGroup()
	A_Admin.SetPartySize(size)
end

-- total counts the player; 0 leaves the raid.
local function setRaid(total)
	rememberGroup()
	A_Admin.SetRaidSize(total)
end

local function restoreGroup()
	local home = I.homeGroup
	if home then
		I.homeGroup = nil
		if home.raid then
			A_Admin.SetRaidSize(home.members)
		else
			A_Admin.SetPartySize(math.max(home.members - 1, 0))
		end
	end
end

Mecha.SetRaidSize = I.entry(setRaid)

local MYTHIC_RAID = 16
local function raidLimit(difficulty)
	return difficulty == MYTHIC_RAID and 20 or 30
end

I.state = {
	enterCombat = enterCombat, enterInstance = enterInstance, startEncounter = startEncounter,
	startKeystone = startKeystone, startMatch = startMatch, die = die, enterVehicle = enterVehicle,
	addAura = addAura, setParty = setParty, setRaid = setRaid, raidLimit = raidLimit,
}

-- Ends everything a scenario or transition started, in the order the client would. One failing step
-- must not leave the others in place for the next test.
local steps = {
	exitVehicle, resurrect, endEncounter, leaveCombat, clearKeystone, endMatch, leaveInstance, clearAuras,
	function()
		A_Admin.ClearSpellCooldowns()
	end,
	function()
		A_Admin.ClearWorldUnits()
		A_Admin.SetWorldUnitCasts(true)
		if UnitExists("target") then
			A_Admin.ClearTarget()
		end
	end,
	restoreGroup,
}
I.resetState = function()
	local errors = {}
	for _, step in ipairs(steps) do
		local ok, err = pcall(step)
		if not ok then
			errors[#errors + 1] = tostring(err)
		end
	end
	if #errors > 0 then
		error("Mecha.Reset: " .. table.concat(errors, "; "), 0)
	end
end
