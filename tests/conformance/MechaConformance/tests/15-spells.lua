local C = MechaConformance
local SPELLS = "doc:SpellDocumentation.lua "
local WIKI = "wiki:API_C_Spell.GetSpellInfo"
local FLASH_OF_LIGHT, AVENGERS_SHIELD, DIVINE_SHIELD = 19750, 31935, 642

-- The answers of a call as text; a table by its plain fields.
local function answer(fn, ...)
	local results = { pcall(fn, ...) }
	for index, value in ipairs(results) do
		if type(value) == "table" then
			local fields = {}
			for key, field in pairs(value) do
				if key ~= "dataInstanceID" and type(field) ~= "table" and type(field) ~= "userdata" then
					fields[#fields + 1] = tostring(key) .. "=" .. tostring(field)
				end
			end
			table.sort(fields)
			value = table.concat(fields, ",")
		end
		results[index] = type(value) == "userdata" and "userdata" or tostring(value)
	end
	return table.concat(results, " | ")
end

-- Every documented function whose first argument is a spell: { "C_Spell.GetSpellInfo" = function }.
local function spellFunctions()
	C_AddOns.LoadAddOn("Blizzard_APIDocumentationGenerated")
	local found = {}
	for _, system in ipairs(APIDocumentation.systems) do
		for _, info in ipairs(system.Functions or {}) do
			local argument = info.Arguments and info.Arguments[1]
			local space = system.Namespace and _G[system.Namespace]
			if space and argument and argument.Type == "SpellIdentifier" then
				found[system.Namespace .. "." .. info.Name] = space[info.Name]
			end
		end
	end
	return found
end

C.documented("spells.by-name-and-link", WIKI, function()
	local name, link = C_Spell.GetSpellName(FLASH_OF_LIGHT), C_Spell.GetSpellLink(FLASH_OF_LIGHT)
	C.eq(name, "Flash of Light", "name")
	local count = 0
	for full, fn in pairs(spellFunctions()) do
		count = count + 1
		local expected = answer(fn, FLASH_OF_LIGHT)
		C.eq(answer(fn, name), expected, full .. " by name")
		C.eq(answer(fn, link), expected, full .. " by link")
		C.eq(answer(fn, tostring(FLASH_OF_LIGHT)), expected, full .. " by a number as text")
	end
	C.eq(count > 60, true, "number of functions")
end)

C.documented("spells.names-of-own-spells-only", WIKI, function()
	C.eq(C_Spell.GetSpellInfo("Fireball"), nil, "GetSpellInfo of a mage's spell by name")
	C.eq(C_Spell.GetSpellName("Fireball"), nil, "GetSpellName of a mage's spell by name")
	C.eq(C_Spell.GetSpellInfo(133).name, "Fireball", "by ID")
	C.eq(C_Spell.GetSpellInfo("flash of light").spellID, FLASH_OF_LIGHT, "in lower case")
end)

C.inferred("spells.harmful-and-helpful", SPELLS .. "IsSpellHarmful", function()
	local function kind(id)
		return (C_Spell.IsSpellHarmful(id) and "harmful " or "") .. (C_Spell.IsSpellHelpful(id) and "helpful" or "")
	end
	C.eq(kind(FLASH_OF_LIGHT), "helpful", "a heal")
	C.eq(kind(AVENGERS_SHIELD), "harmful ", "an attack")
	C.eq(kind(DIVINE_SHIELD), "helpful", "a spell on the player")
	C.eq(kind(47540), "harmful helpful", "Penance")
end)

C.done()
