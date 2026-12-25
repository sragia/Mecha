local C = MechaConformance
local DOC = "doc:DamageMeterDocumentation.lua "
local BLIZZARD = "lua:Blizzard_DamageMeter/"
local Meter, Session = Enum.DamageMeterType, Enum.DamageMeterSessionType

-- Runs fn while the addon counts the events of the damage meter: { [event] = { payload, ... } }.
local function recorded(fn)
	local seen, frame = {}, CreateFrame("Frame")
	for _, event in ipairs({ "DAMAGE_METER_COMBAT_SESSION_UPDATED", "DAMAGE_METER_CURRENT_SESSION_UPDATED", "DAMAGE_METER_RESET" }) do
		seen[event] = {}
		frame:RegisterEvent(event)
	end
	frame:SetScript("OnEvent", function(_, event, ...)
		table.insert(seen[event], { ... })
	end)
	fn()
	frame:UnregisterAllEvents()
	return seen
end

local function fight(seconds)
	Mecha.ApplyScenario("raid-boss")
	Mecha.AdvanceTime(seconds)
end

C.documented("meter.available", DOC .. "IsDamageMeterAvailable", function()
	C.eq((C_DamageMeter.IsDamageMeterAvailable()), true, "available")
end)

C.documented("meter.numbers-are-secret-in-combat", DOC .. "SecretWhenInCombat", function()
	fight(5)
	local session = C_DamageMeter.GetCombatSessionFromType(Session.Current, Meter.DamageDone)
	assertSecret(session.totalAmount)
	assertSecret(session.maxAmount)
	local source = session.combatSources[1]
	assertSecret(source.totalAmount)
	assertSecret(source.name)
	assertNotSecret(source.classFilename)
	assertNotSecret(source.isLocalPlayer)
end)

C.inferred("meter.secret-numbers-fill-a-bar", BLIZZARD .. "DamageMeterEntry.lua UpdateStatusBar", function()
	fight(5)
	local session = C_DamageMeter.GetCombatSessionFromType(Session.Current, Meter.DamageDone)
	local bar = CreateFrame("StatusBar", nil, UIParent)
	bar:SetSize(100, 10)
	C.allowed(function()
		bar:SetMinMaxValues(0, session.maxAmount)
		bar:SetValue(session.combatSources[1].totalAmount)
	end, "a status bar with the numbers of the meter")
end)

C.inferred("meter.a-fight-adds-up", BLIZZARD .. "DamageMeterSessionWindow.lua Refresh", function()
	fight(10)
	Mecha.LeaveCombat()
	Mecha.AdvanceTime(1)
	for _, name in ipairs({ "DamageDone", "HealingDone", "DamageTaken" }) do
		local session = C_DamageMeter.GetCombatSessionFromType(Session.Current, Meter[name])
		local sum, last, players = 0, math.huge, 0
		for _, source in ipairs(session.combatSources) do
			C.eq(source.totalAmount <= last, true, name .. ": sorted by amount")
			sum, last = sum + source.totalAmount, source.totalAmount
			players = players + (source.isLocalPlayer and 1 or 0)
		end
		C.eq(#session.combatSources > 1, true, name .. ": more than one source")
		C.eq(players, 1, name .. ": rows of the player")
		C.eq(session.maxAmount, session.combatSources[1].totalAmount, name .. ": maxAmount")
		C.eq(math.abs(session.totalAmount - sum) <= 1, true, name .. ": totalAmount")
	end
end)

C.inferred("meter.the-spells-of-a-source-add-up", BLIZZARD .. "DamageMeterSourceWindow.lua Refresh", function()
	fight(10)
	Mecha.LeaveCombat()
	Mecha.AdvanceTime(1)
	local session = C_DamageMeter.GetCombatSessionFromType(Session.Current, Meter.DamageDone)
	local first = session.combatSources[1]
	local source = C_DamageMeter.GetCombatSessionSourceFromType(Session.Current, Meter.DamageDone, first.sourceGUID, first.sourceCreatureID)
	local sum = 0
	for _, spell in ipairs(source.combatSpells) do
		sum = sum + spell.totalAmount
		C.eq(type(C_Spell.GetSpellName(spell.spellID)), "string", "name of spell " .. spell.spellID)
	end
	C.eq(math.abs(sum - first.totalAmount) <= 1, true, "sum of the spells")
end)

C.inferred("meter.events-of-a-fight", BLIZZARD .. "DamageMeter.lua OnEvent", function()
	local seen = recorded(function()
		fight(3)
	end)
	C.eq(#seen.DAMAGE_METER_CURRENT_SESSION_UPDATED, 1, "new sessions")
	local kinds = {}
	for _, payload in ipairs(seen.DAMAGE_METER_COMBAT_SESSION_UPDATED) do
		kinds[payload[1]] = true
	end
	C.eq(kinds[Meter.DamageDone], true, "update for damage")
	C.eq(kinds[Meter.HealingDone], true, "update for healing")
end)

C.documented("meter.each-fight-is-a-session", DOC .. "GetAvailableCombatSessions", function()
	C_DamageMeter.ResetAllCombatSessions()
	for _ = 1, 2 do
		fight(3)
		Mecha.LeaveCombat()
		Mecha.AdvanceTime(1)
	end
	local sessions = C_DamageMeter.GetAvailableCombatSessions()
	C.eq(#sessions, 2, "sessions")
	C.eq(sessions[2].sessionID > sessions[1].sessionID, true, "session IDs count up")
	local both = C_DamageMeter.GetCombatSessionFromType(Session.Overall, Meter.DamageDone).totalAmount
	local first = C_DamageMeter.GetCombatSessionFromID(sessions[1].sessionID, Meter.DamageDone).totalAmount
	local second = C_DamageMeter.GetCombatSessionFromID(sessions[2].sessionID, Meter.DamageDone).totalAmount
	C.eq(math.abs(both - first - second) <= 1, true, "the overall session holds both fights")
end)

C.documented("meter.reset", DOC .. "ResetAllCombatSessions", function()
	fight(3)
	Mecha.LeaveCombat()
	Mecha.AdvanceTime(1)
	local seen = recorded(C_DamageMeter.ResetAllCombatSessions)
	C.eq(#seen.DAMAGE_METER_RESET, 1, "DAMAGE_METER_RESET")
	C.eq(#C_DamageMeter.GetAvailableCombatSessions(), 0, "sessions")
	C.eq(#C_DamageMeter.GetCombatSessionFromType(Session.Overall, Meter.DamageDone).combatSources, 0, "sources")
end)

C.inferred("meter.blizzard-window", BLIZZARD .. "DamageMeter.lua IsDamageMeterEnabled", function()
	C.secure([[C_CVar.SetCVar("damageMeterEnabled", "1")]])
	local ok, err = pcall(function()
		assertNoErrors(function()
			fight(5)
		end)
		C.eq(DamageMeter:IsShown(), true, "Blizzard's damage meter is shown")
	end)
	C.secure([[C_CVar.SetCVar("damageMeterEnabled", "0")]])
	if not ok then
		error(err, 0)
	end
end)

C.done()
