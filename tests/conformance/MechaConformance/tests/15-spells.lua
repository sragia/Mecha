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

-- A spell's tooltip, line by line: "left" or "left | right".
local function tooltip(id)
	local shown = {}
	for _, line in ipairs(C_TooltipInfo.GetSpellByID(id).lines) do
		shown[#shown + 1] = line.leftText .. (line.rightText and " | " .. line.rightText or "")
	end
	return shown
end

C.inferred("spells.tooltip-lines", "client:GlobalStrings SPELL_RANGE and SPELL_RECAST_TIME_SEC", function()
	local CRUSADER_STRIKE, BLESSING_OF_PROTECTION, FIREBALL, PARRY = 35395, 1022, 133, 82242
	local mana
	for _, cost in ipairs(C_Spell.GetSpellPowerCost(CRUSADER_STRIKE)) do
		mana = (cost.requiredAuraID == 0 or cost.hasRequiredAura) and cost.cost or mana
	end
	local strike = tooltip(CRUSADER_STRIKE)
	-- The empty right sides are measured: client:12.2.0.71601-probe9.json tooltip.spell.*.
	C.eq(strike[1], "Crusader Strike | ", "name")
	C.eq(strike[2], BreakUpLargeNumbers(mana) .. " Mana | Melee Range", "cost and range")
	C.eq(strike[3], "Instant | 6 sec recharge", "cast time and recharge")
	C.eq(strike[4], "Max 2 Charges", "charges")
	C.eq(strike[5], C_Spell.GetSpellDescription(CRUSADER_STRIKE), "description")
	C.eq(tooltip(AVENGERS_SHIELD)[2], "30 yd range | ", "range without a cost")
	C.eq(tooltip(DIVINE_SHIELD)[2], " | ", "neither: the line of cost and range is empty")
	C.eq(tooltip(DIVINE_SHIELD)[3], "Instant | 5 min cooldown", "cast time and cooldown")
	C.eq(tooltip(BLESSING_OF_PROTECTION)[3], "Instant | 5 min cooldown", "a single charge")
	C.eq(tooltip(FIREBALL)[3]:match("%S+ sec cast | "), tooltip(FIREBALL)[3], "a cast time")
	C.eq(tooltip(PARRY)[2], " | ", "a passive spell has no cost and no range")
	C.eq(tooltip(PARRY)[3], "Passive", "a passive spell")
end)

C.inferred("spells.descriptions-with-numbers", "client:Spell.Description_lang", function()
	local count = 0
	for line = 1, C_SpellBook.GetNumSpellBookSkillLines() do
		local info = C_SpellBook.GetSpellBookSkillLineInfo(line)
		for slot = info.itemIndexOffset + 1, info.itemIndexOffset + info.numSpellBookItems do
			local item = C_SpellBook.GetSpellBookItemInfo(slot, Enum.SpellBookSpellBank.Player)
			local text = item.spellID and C_Spell.GetSpellDescription(item.spellID) or ""
			C.eq(text:match("%$[%a%d{@?<].*"), nil, item.name)
			count = count + 1
		end
	end
	C.eq(count > 50, true, "number of spells")
	C.eq(C_Spell.GetSpellDescription(DIVINE_SHIELD):match("for 8 sec") ~= nil, true, "a duration")
end)

C.done()
