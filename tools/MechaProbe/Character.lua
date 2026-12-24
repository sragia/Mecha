-- What the character knows: talents, spell book and power. Asked once, by /mechaprobe. Only ids and numbers.
local _, probe = ...
local ask = probe.ask
local BANK = Enum.SpellBookSpellBank.Player

local function character()
	ask("character.class", function() return (UnitClassBase("player")), PlayerUtil.GetCurrentSpecID(), UnitLevel("player") end)

	-- Is a talent a known spell, and is it in the book? k known, b in the book, e in the book without counting overrides. With one example each.
	ask("character.talents", function()
		local config = C_ClassTalents.GetActiveConfigID()
		local counts, examples, list = {}, {}, {}
		for _, id in ipairs(C_Traits.GetTreeNodes(C_Traits.GetConfigInfo(config).treeIDs[1])) do
			local node = C_Traits.GetNodeInfo(config, id)
			for _, entryID in ipairs(node.isVisible and node.entryIDs or {}) do
				local entry = C_Traits.GetEntryInfo(config, entryID)
				local talent = entry.definitionID and C_Traits.GetDefinitionInfo(entry.definitionID)
				local spell = talent and talent.spellID
				if spell then
					local chosen = node.currentRank > 0 and node.activeEntry and node.activeEntry.entryID == entryID
					local key = (node.subTreeID and (node.subTreeActive and "hero " or "other hero ") or "") .. (chosen and "chosen " or "open ")
						.. (C_Spell.IsSpellPassive(spell) and "passive " or "active ") .. (C_SpellBook.IsSpellKnown(spell) and "k" or "-")
						.. (C_SpellBook.IsSpellInSpellBook(spell) and "b" or "-") .. (C_SpellBook.IsSpellInSpellBook(spell, BANK, false) and "e" or "-")
					counts[key], examples[key] = (counts[key] or 0) + 1, examples[key] or spell
				end
			end
		end
		for key, count in pairs(counts) do list[#list + 1] = ("%s=%d (%d)"):format(key, count, examples[key]) end
		table.sort(list)
		return table.concat(list, "; ")
	end)

	ask("character.book-lines", function()
		local list = {}
		for line = 1, C_SpellBook.GetNumSpellBookSkillLines() do
			local info = C_SpellBook.GetSpellBookSkillLineInfo(line)
			list[line] = strjoin(" ", tostringall(info.itemIndexOffset, info.numSpellBookItems, info.isGuild, info.shouldHide, info.specID, info.offSpecID))
		end
		return table.concat(list, "; ")
	end)
	-- The general line, the class and the specialization. Per slot type:action:spell, then p for passive and o for another specialization.
	for line = 1, math.min(3, C_SpellBook.GetNumSpellBookSkillLines()) do
		ask("character.book." .. line, function()
			local info, list = C_SpellBook.GetSpellBookSkillLineInfo(line), {}
			for slot = info.itemIndexOffset + 1, info.itemIndexOffset + info.numSpellBookItems do
				local item = C_SpellBook.GetSpellBookItemInfo(slot, BANK)
				list[#list + 1] = item and strjoin(":", tostringall(item.itemType, item.actionID, item.spellID)) .. (item.isPassive and "p" or "") .. (item.isOffSpec and "o" or "") or "nil"
			end
			return table.concat(list, " ")
		end)
	end

	ask("character.power", function()
		local kind, token = UnitPowerType("player")
		local list = {}
		for i = 0, 40 do
			local max = UnitPowerMax("player", i)
			if issecretvalue(max) then list[#list + 1] = i .. "=secret" elseif max and max > 0 then list[#list + 1] = i .. "=" .. max end
		end
		return kind, token, table.concat(list, " ")
	end)
end
probe.once.character = character
