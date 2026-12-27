-- The lines of tooltips: kinds, texts and colors. Asked once, by /mechaprobe. Texts of the game only, no names of players.
local _, probe = ...
local ask = probe.ask
local BANK = Enum.SpellBookSpellBank.Player

-- Runes, combo points, channels, an empowered cast, a nearest range, a single charge, a debuff, a buff of a class, a passive spell.
local SPELLS = { 133, 5143, 49020, 1943, 22568, 257044, 357208, 100, 1022, 35395, 25771, 1459, 21562, 6603, 8690, 82242 }
local SLOTS = { INVSLOT_CHEST, INVSLOT_TRINKET1, INVSLOT_MAINHAND }

local function hex(color)
	if not color then return "-" end
	local r, g, b = color:GetRGB()
	return ("%02x%02x%02x"):format(Round(r * 255), Round(g * 255), Round(b * 255))
end

local function text(value)
	if issecretvalue(value) then return "<secret>" end
	-- "<Made by ...>" has the name of a player.
	return value and ("%q"):format(value:gsub("<.->", "<>")) or "nil"
end

-- Per line: kind, left text and color, right text and color, w for a text that wraps.
local function lines(data)
	if not data then return "no data" end
	local list = {}
	for index, line in ipairs(data.lines) do
		local right = line.rightText and (" | %s %s"):format(text(line.rightText), hex(line.rightColor)) or ""
		list[index] = ("%s %s %s%s%s"):format(tostring(line.type), text(line.leftText), hex(line.leftColor), right, line.wrapText and " w" or "")
	end
	return table.concat(list, "\n")
end

local function spell(id)
	ask("tooltip.spell." .. id, function() return lines(C_TooltipInfo.GetSpellByID(id)) end)
	ask("tooltip.spell-numbers." .. id, function()
		local info, charges = C_Spell.GetSpellInfo(id), C_Spell.GetSpellCharges(id)
		local costs = {}
		for index, cost in ipairs(C_Spell.GetSpellPowerCost(id) or {}) do
			costs[index] = strjoin(" ", tostringall(cost.type, cost.cost, cost.minCost, cost.costPercent, cost.costPerSec, cost.requiredAuraID, cost.hasRequiredAura))
		end
		return info and info.castTime, info and info.minRange, info and info.maxRange, charges and charges.maxCharges, charges and charges.cooldownDuration,
			GetSpellBaseCooldown(id), table.concat(costs, "; ")
	end)
end

-- What a tooltip frame makes of it: text, color and size of its lines.
local function shown(name, method, ...)
	local arguments = { ... }
	ask("tooltip.shown." .. name, function()
		local frame = MechaProbeLines or CreateFrame("GameTooltip", "MechaProbeLines", nil, "GameTooltipTemplate")
		frame:SetOwner(UIParent, "ANCHOR_NONE")
		frame:SetPoint("TOPLEFT")
		frame[method](frame, unpack(arguments))
		local list = { ("%.1f x %.1f"):format(frame:GetWidth(), frame:GetHeight()) }
		for index = 1, frame:NumLines() do
			for _, side in ipairs({ "Left", "Right" }) do
				local part = _G["MechaProbeLinesText" .. side .. index]
				if part and part:IsShown() then
					list[#list + 1] = ("%s%d %s %.2f %.2f %.2f %.1f x %.1f"):format(side, index, text(part:GetText()), part:GetTextColor(), select(2, part:GetTextColor()), select(3, part:GetTextColor()), part:GetWidth(), part:GetHeight())
				end
			end
		end
		frame:Hide()
		return table.concat(list, "\n")
	end)
end

function probe.once.tooltips()
	ask("tooltip.haste", function() return GetHaste(), UnitSpellHaste("player") end)
	for _, id in ipairs(SPELLS) do spell(id) end
	-- The spells of the character that can be cast, and a few passive ones.
	local passive = 0
	for line = 1, math.min(3, C_SpellBook.GetNumSpellBookSkillLines()) do
		local info = C_SpellBook.GetSpellBookSkillLineInfo(line)
		for slot = info.itemIndexOffset + 1, info.itemIndexOffset + info.numSpellBookItems do
			local item = C_SpellBook.GetSpellBookItemInfo(slot, BANK)
			if item and item.spellID then
				passive = passive + (item.isPassive and 1 or 0)
				if not item.isPassive or passive <= 6 then spell(item.spellID) end
			end
		end
	end
	-- Where auras are secret, such as in combat, there is nothing to read.
	for index = 1, C_Secrets.ShouldAurasBeSecret() and 0 or 8 do
		local aura = C_UnitAuras.GetAuraDataByIndex("player", index, "HELPFUL")
		if not aura then break end
		ask("tooltip.aura." .. index, function() return aura.spellId, aura.duration, aura.expirationTime - GetTime(), aura.dispelName, lines(C_TooltipInfo.GetUnitAura("player", index, "HELPFUL")) end)
	end
	for _, slot in ipairs(SLOTS) do
		ask("tooltip.item." .. slot, function() return GetInventoryItemLink("player", slot), lines(C_TooltipInfo.GetInventoryItem("player", slot)) end)
	end
	shown("spell", "SetSpellByID", 133)
	shown("aura", "SetUnitAura", "player", 1, "HELPFUL")
end
