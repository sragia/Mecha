-- Scenario registry.
--
-- A gap is something the scenario should produce but the engine does not. `probe` returns true once
-- the engine models it, false while it does not, nil when the current state cannot tell. A gap stays
-- listed unless its probe has returned true.

local scenarios, order = {}, {}

-- Blizzard code reads public values where an addon gets a secret.
local function secretForAddons(query, unit)
	return Mecha.RunTainted(function() return issecretvalue(query(unit)) end)
end

I.gaps = {
	healthSecret = {
		"UnitHealth returns public numbers; 12.2 documents them as always secret (UnitDocumentation.lua, SecretReturns)",
		function() return secretForAddons(UnitHealth, "player") end,
	},
	powerSecret = {
		"UnitPower returns public numbers for power types that are not flagged never-secret (SecretWhenUnitPowerRestricted)",
		function() return secretForAddons(UnitPower, "player") end,
	},
	targetHealthMaxSecret = {
		"UnitHealthMax of a non-player unit is public (SecretWhenUnitHealthMaxRestricted)",
		function() return I.enemyTarget() and secretForAddons(UnitHealthMax, "target") end,
	},
	identitySecret = {
		"name and GUID of a non-group unit stay public on a restricted map (SecretWhenUnitIdentityRestricted)",
		function() return I.enemyTarget() and I.ctx.map and secretForAddons(UnitGUID, "target") end,
	},
	cooldownsSecret = {
		"cooldowns stay public under combat, encounter, keystone and PvP restrictions (SecretWhenCooldownsRestricted)",
		function() return I.anyRestriction() and C_Secrets.ShouldCooldownsBeSecret() end,
	},
	chatLockdown = {
		"C_ChatInfo.InChatMessagingLockdown() stays false although the chat restriction is active",
		function()
			if C_RestrictedActions.IsAddOnRestrictionActive(I.restrictionTypes.Chat) then
				return C_ChatInfo.InChatMessagingLockdown() == true
			end
		end,
	},
	capabilities = {
		"12.2 secret capabilities: secretwrapwithcaps returns nothing and no setter checks its required capability",
		function()
			-- A client without capabilities, such as Forever, has nothing to simulate here.
			if not Enum.SecretCapability then
				return true
			end
			return type(secretwrapwithcaps) == "function" and issecretvalue((secretwrapwithcaps(2, 1)))
		end,
	},
	regenOrder = {
		"lockdown is already active while PLAYER_REGEN_DISABLED fires; in game it starts after the event",
		function()
			if I.lockdownDuringRegenEvent ~= nil then
				return not I.lockdownDuringRegenEvent
			end
		end,
	},
	bossUnits = {
		"boss1-boss5 do not exist; the boss is available as target only",
		function() return I.encounter and UnitExists("boss1") end,
	},
	raidMembers = { "raid members stand still: they do not move, cast or lose health by themselves, and they have no pets" },
	enemies = {
		"enemies stand in fixed places: their nameplates neither overlap nor stack, and no camera moves them; one group member has all their threat; there is no combat log or damage meter data",
	},
	inferredOrder = { "event order of entering an instance and of a PvP match is inferred; combat, encounter and keystone events follow a client of 12.2.0.71601" },
	assumedRaidBoss = { "ASSUMED, not measured: a raid encounter restricts as much as the measured Mythic+ boss" },
	assumedRaid = { "ASSUMED, not measured: a raid outside an encounter restricts as much as the measured dungeon outside an encounter" },
	loadingScreen = { "entering an instance fires the world events only; there is no reload of zone data or map" },
	pvpMap = { "whether a PvP map sets the Map restriction is inferred from the chat lockdown rule" },
	battlegroundScore = { "the battleground has no score, flags or bases, and its scoreboard is empty" },
	ghost = { "releasing the spirit and the ghost form are not part of this scenario" },
	vehicleBar = {
		"the vehicle action bar is empty and HasVehicleActionBar() is false, so the override bar does not show",
		function() return I.inVehicle and HasVehicleActionBar() end,
	},
	vehicleUnit = {
		"there is no 'vehicle' unit with its own health and power",
		function() return I.inVehicle and UnitExists("vehicle") end,
	},
	auraSpells = { "auras use made-up spell IDs, so per-spell secrecy flags and tooltips do not apply" },
}

function I.enemyTarget()
	if UnitExists("target") and not UnitIsPlayer("target") then
		return true
	end
end

function I.anyRestriction()
	for kind = 0, 3 do
		if C_RestrictedActions.IsAddOnRestrictionActive(kind) then
			return true
		end
	end
end

local modelled = {}
local function gapsOf(scenario)
	local list = {}
	for _, key in ipairs(scenario.gaps) do
		local gap = I.gaps[key] or error("unknown gap " .. key)
		if gap[2] and not modelled[key] then
			local ok, result = pcall(gap[2])
			modelled[key] = ok and result == true or nil
		end
		if not modelled[key] then
			list[#list + 1] = gap[1]
		end
	end
	for _, text in ipairs(scenario.mismatches or {}) do
		list[#list + 1] = text
	end
	return list
end

-- def: name, description, restrictions (types that must be active), gaps, apply(opts, state)
function I.scenario(def)
	scenarios[def.name] = def
	order[#order + 1] = def.name
	table.sort(order)
end

Mecha.ListScenarios = I.entry(function()
	local list = {}
	for i, name in ipairs(order) do
		local def = scenarios[name]
		list[i] = { name = name, description = def.description, unmodelled = gapsOf(def) }
	end
	return list
end)

local function reset()
	I.resetState()
	I.current = nil
end
Mecha.Reset = I.entry(reset)

-- Compares the restrictions the client reports with the ones the scenario stands for.
local function checkRestrictions(def, opts)
	local expected = {}
	for _, name in ipairs(def.restrictions or {}) do
		expected[name] = true
	end
	if def.adjust then
		def.adjust(expected, opts)
	end
	def.mismatches = {}
	for name, kind in pairs(I.restrictionTypes) do
		local active = C_RestrictedActions.IsAddOnRestrictionActive(kind)
		if active ~= (expected[name] or false) then
			def.mismatches[#def.mismatches + 1] = ("restriction %s is %s but should be %s"):format(
				name, active and "active" or "inactive", expected[name] and "active" or "inactive")
		end
	end
	table.sort(def.mismatches)
end

-- Mecha.ApplyScenario(name [, opts]) -> { name, description, unmodelled }
-- Leaves the previous scenario first. opts.quiet stops the unmodelled list from being logged.
Mecha.ApplyScenario = I.entry(function(name, opts)
	local def = scenarios[name]
	if not def then
		error(("unknown scenario %q; known: %s"):format(tostring(name), table.concat(order, ", ")), 0)
	end
	opts = I.clean(opts or {})
	reset()
	def.apply(opts, I.state)
	I.current = name
	checkRestrictions(def, opts)
	local unmodelled = gapsOf(def)
	if not opts.quiet then
		I.log("scenario " .. name)
		for _, text in ipairs(unmodelled) do
			I.log("  unmodelled: " .. text)
		end
	end
	return { name = name, description = def.description, unmodelled = unmodelled }
end)

Mecha.CurrentScenario = I.entry(function()
	return I.current
end)
