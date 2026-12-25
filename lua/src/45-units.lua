-- The creatures and enemy players around the player. The engine gives them tokens, nameplates, targets
-- and casts, and lets them lose health; this file says who is there. As in the game, a unit shows its
-- nameplate in combat, as the target, or always with the CVar nameplateShowAll.

local MOST = 20

-- The list starts again after the last one. `health` is the part that is left.
local CREATURES = {
	{ name = "Mecha Enforcer", npc = 90101, class = 1, health = 0.7 },
	{ name = "Mecha Arcanist", npc = 90102, class = 8, health = 1 },
	{ name = "Mecha Scrapper", npc = 90103, class = 4, health = 0.45 },
	{ name = "Mecha Overseer", npc = 90104, class = 2, health = 0.9 },
	{ name = "Mecha Gnat", npc = 90105, class = 1, health = 0.3, classification = "minus" },
}
-- What the player has put on the first two, and a buff that an addon can offer to remove.
local AURAS = {
	{ { spell = 589, duration = 16 }, { spell = 980, duration = 18, stacks = 6 } },
	{ { spell = 589, duration = 16 }, { spell = 11426, duration = 60, helpful = true, dispel = "Magic" } },
}

local function creatures()
	local list = {}
	for _, unit in ipairs(A_Admin.GetWorldUnits()) do
		if unit.hostile and not unit.token then
			list[#list + 1] = unit.guid
		end
	end
	return list
end

local function addCreature(index)
	local kind = CREATURES[(index - 1) % #CREATURES + 1]
	local _, place = IsInInstance()
	local strong = place == "party" or place == "raid"
	local health = kind.classification and 500000 or strong and 25000000 or 4000000
	local guid = A_Admin.AddWorldUnit({
		name = kind.name, npc = kind.npc, class = kind.class, healthMax = health, health = health * kind.health,
		classification = kind.classification or strong and "elite" or "normal",
	})
	for _, aura in ipairs(AURAS[index] or {}) do
		A_Admin.AddWorldUnitAura(guid, aura)
	end
end

-- Mecha.SetEnemies(count) -> { GUID, ... }: 0 to 20 creatures around the player, besides a boss or
-- arena opponents.
local function setEnemies(count)
	if type(count) ~= "number" or count % 1 ~= 0 or count < 0 or count > MOST then
		error(("Mecha.SetEnemies: expected a whole number from 0 to %d"):format(MOST), 0)
	end
	local list = creatures()
	for i = #list, count + 1, -1 do
		A_Admin.RemoveWorldUnit(list[i])
	end
	for i = #list + 1, count do
		addCreature(i)
	end
	return creatures()
end
Mecha.SetEnemies = I.entry(setEnemies)
Mecha.GetEnemies = I.entry(creatures)

-- Scenarios: a number of creatures, and with `combat` a fight with the first of them as the target.
function I.state.addEnemies(count, combat)
	local first = setEnemies(count)[1]
	if combat then
		if first then
			A_Admin.TargetWorldUnit(first)
		end
		I.state.enterCombat()
	end
	return first
end

-- Mecha.AddUnit(def) -> GUID. def: name, level, class (ID), health, healthMax, classification ("normal",
-- "elite", "rare", "minus", "worldboss"), player = true for a player, hostile = false for a friendly
-- unit, token ("boss1", "arena2"), spec (ID, of an arena opponent), distance in yards.
-- UnitTokenFromGUID gives a token for the GUID.
Mecha.AddUnit = I.entry(function(def)
	def = I.clean(def or {})
	def.name = def.name or "Mecha Test Unit"
	return A_Admin.AddWorldUnit(def)
end)

-- The other functions take a token, such as "target" or "nameplate1", or a GUID.
Mecha.RemoveUnit = I.entry(function(unit)
	A_Admin.RemoveWorldUnit(unit)
end)
Mecha.SetUnitHealth = I.entry(function(unit, health, healthMax)
	A_Admin.SetWorldUnitHealth(unit, health, healthMax)
end)

-- Mecha.StartCast(unit, spellID, seconds [, { channel = true, interruptible = false }])
-- From then on the units cast nothing by themselves until Mecha.Reset().
Mecha.StartCast = I.entry(function(unit, spellID, seconds, opts)
	opts = I.clean(opts or {})
	A_Admin.SetWorldUnitCasts(false)
	A_Admin.StartWorldUnitCast(unit, spellID, seconds, opts.channel == true, opts.interruptible ~= false)
end)
-- Mecha.StopCast(unit [, interruptedBy]): complete, or interrupted by a unit.
Mecha.StopCast = I.entry(function(unit, interruptedBy)
	A_Admin.StopWorldUnitCast(unit, interruptedBy and (UnitGUID(interruptedBy) or interruptedBy))
end)

-- Mecha.Cast(spell): the player casts a spell, by ID or name, at the target. It has the events, the
-- cast bar, the cooldown, the charges and the cost of the game. The player gets the power for it
-- first; Mecha.PressKey casts only what the player can pay for, as in the game.
Mecha.Cast = I.entry(function(spell)
	local info = A_Admin.GiveSpellCost and C_Spell.GetSpellInfo(spell)
	if info then
		A_Admin.GiveSpellCost(info.spellID)
	end
	if type(spell) == "number" then
		CastSpellByID(spell)
	else
		CastSpellByName(spell)
	end
end)
-- Mecha.SetCooldown(spellID, seconds): starts a cooldown of the player, or ends it with 0 seconds.
Mecha.SetCooldown = I.entry(function(spellID, seconds)
	A_Admin.SetSpellCooldown(spellID, seconds)
end)
