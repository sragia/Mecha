-- The lines of C_TooltipInfo for spells and auras, as the client of 12.2 answered them.
local C = MechaConformance
local PROBE = "client:12.2.0.71601-probe9.json "

-- "type left" and, for a line with a right side, "| right". Without the name of the spell.
local function lines(id)
	local list = {}
	for index, line in ipairs(C_TooltipInfo.GetSpellByID(id).lines) do
		if index > 1 and line.type ~= 34 then
			list[#list + 1] = line.type .. " " .. line.leftText .. (line.rightText and " | " .. line.rightText or "")
		end
	end
	return table.concat(list, "; ")
end

C.documented("tooltip-data.name-has-an-empty-grey-right-side", PROBE .. "tooltip.spell.133", function()
	local name = C_TooltipInfo.GetSpellByID(133).lines[1]
	C.eq(name.rightText, "", "right text")
	C.eq(name.rightColor:GenerateHexColor(), "ff808080", "right colour")
end)

C.documented("tooltip-data.lines-without-a-text", PROBE .. "tooltip.spell.25771, tooltip.spell.6603, tooltip.spell.251463", function()
	C.eq(lines(25771), "0  | ; 0 Instant | ", "Forbearance")
	C.eq(lines(6603), "0  | ", "Auto Attack")
	C.eq(lines(251463), "0  | ; 0  | ", "a hidden cast text")
	C.eq(C_TooltipInfo.GetSpellByID(25771).lines[2].rightColor:GenerateHexColor(), "ffffffff", "right colour")
end)

C.documented("tooltip-data.passive", PROBE .. "tooltip.spell.82242", function()
	C.eq(lines(82242), "0  | ; 33 Passive", "Parry")
end)

C.documented("tooltip-data.combo-point-cost", PROBE .. "tooltip.spell.1943, tooltip.spell-numbers.1943", function()
	C.eq(C_TooltipInfo.GetSpellByID(1943).lines[2].leftText, "25 Energy\n1 to 5 Combo |4Point:Points;", "two costs")
	local points = C_Spell.GetSpellPowerCost(1943)[2]
	C.eq(points.cost, 1, "cost for a character without combo points")
	C.eq(points.minCost, 1, "lowest cost")
end)

C.documented("tooltip-data.hours-keep-the-plural-escape", PROBE .. "tooltip.spell.1459", function()
	local found
	for _, line in ipairs(C_TooltipInfo.GetSpellByID(1459).lines) do
		found = found or line.type == 34 and line.leftText:match("for 1 |4hour:hrs;")
	end
	C.eq(found, "for 1 |4hour:hrs;", "description")
end)

C.documented("tooltip-data.aura-lines", PROBE .. "tooltip.aura.1", function()
	local data = C_TooltipInfo.GetUnitAura("player", 1, "HELPFUL")
	C.eq(data.lines[1].type, 0, "name")
	C.eq(data.lines[2].type, 0, "text")
	C.eq(data.lines[1].rightText, nil, "right side of the name")
end)

C.done()
