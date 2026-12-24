-- Talents: what the simulator still guesses. Read-only. No loadout names, config IDs or builds are stored.
-- Asked once, by /mechaprobe.
local _, probe = ...
local ask = probe.ask

local function talents()
	local config = C_ClassTalents.GetActiveConfigID()
	local tree = config and C_Traits.GetConfigInfo(config).treeIDs[1]
	local spec = PlayerUtil.GetCurrentSpecID()
	local nodes = {}
	for _, id in ipairs(tree and C_Traits.GetTreeNodes(tree) or {}) do nodes[#nodes + 1] = C_Traits.GetNodeInfo(config, id) end
	local function words(...) return strjoin(" ", tostringall(...)) end
	local function bits(...) local s = ""; for i = 1, select("#", ...) do s = s .. ((select(i, ...)) and "1" or "0") end; return s end
	local function tally(add) -- counts the keys that add(count) names, as "key=count"
		local counts, list = {}, {}
		add(function(key) counts[key] = (counts[key] or 0) + 1 end)
		for key, count in pairs(counts) do list[#list + 1] = key .. "=" .. count end
		table.sort(list)
		return table.concat(list, " ")
	end
	local function costs(list) local s = {}; for _, cost in ipairs(list or {}) do s[#s + 1] = cost.ID .. "x" .. cost.amount end; return table.concat(s, "+") end

	-- The client's hash of each class tree (it is part of every talent string).
	ask("talents.hash", function()
		local all = {}
		for _, id in ipairs({ 850, 790, 774, 852, 795, 750, 786, 658, 720, 1000, 793, 854, 872 }) do
			local hex = {}
			for i, byte in ipairs(C_Traits.GetTreeHash(id) or {}) do hex[i] = ("%02x"):format(byte) end
			all[#all + 1] = id .. ":" .. table.concat(hex)
		end
		return table.concat(all, " ")
	end)
	-- Order and level of the hero trees of every specialization.
	ask("talents.hero-specs", function()
		local all = {}
		for class = 1, 13 do
			for index = 1, C_SpecializationInfo.GetNumSpecializationsForClassID(class) do
				local id = GetSpecializationInfoForClassID(class, index)
				local trees, level = C_ClassTalents.GetHeroTalentSpecsForClassSpec(nil, id)
				all[#all + 1] = ("%d:%s@%s"):format(id, trees and table.concat(trees, ",") or "none", tostring(level))
			end
		end
		return table.concat(all, " ")
	end)
	-- posX is documented as "center": the mean of the nodes or the middle of the outermost ones?
	ask("talents.sub-trees", function()
		local all = {}
		for id = 1, 150 do
			local info = C_Traits.GetSubTreeInfo(config, id)
			if info then all[#all + 1] = words(id, info.posX, info.posY, info.isActive, info.traitCurrencyID, "n" .. #info.subTreeSelectionNodeIDs) end
		end
		return table.concat(all, "; ")
	end)
	-- When is an edge active? Key: source has a rank, source is full, target has a rank, the edge is active; then type and style.
	ask("talents.edges", function()
		local byID = {}
		for _, node in ipairs(nodes) do byID[node.ID] = node end
		return tally(function(count)
			for _, node in ipairs(nodes) do
				for _, edge in ipairs(node.isVisible and node.visibleEdges or {}) do
					local target = byID[edge.targetNode]
					count(bits(node.currentRank > 0, node.currentRank >= node.maxRanks, target and target.currentRank > 0, edge.isActive) .. "/" .. edge.type .. "/" .. edge.visualStyle)
				end
			end
		end)
	end)
	-- Key: hero tree active (A), not chosen (N) or no hero tree (-), then purchased, granted, visible, available, edges met, can purchase, can refund,
	-- repurchasable, error, committed entries.
	ask("talents.node-flags", function()
		return tally(function(count)
			for _, node in ipairs(nodes) do
				local hero = not node.subTreeID and "-" or node.subTreeActive and "A" or "N"
				count(hero .. bits(node.ranksPurchased > 0, node.currentRank > node.ranksPurchased, node.isVisible, node.isAvailable, node.meetsEdgeRequirements,
					node.canPurchaseRank, node.canRefundRank, node.isCascadeRepurchasable, node.isDisplayError, #node.entryIDsWithCommittedRanks > 0))
			end
		end)
	end)
	-- Points of the class, the specialization and each hero tree, chosen or not.
	ask("talents.currencies", function()
		local all = {}
		for _, info in ipairs(C_Traits.GetTreeCurrencyInfo(config, tree, false)) do all[#all + 1] = words(info.traitCurrencyID, info.quantity, info.maxQuantity, info.spent) end
		return UnitLevel("player"), table.concat(all, "; "), words(C_ClassTalents.HasUnspentTalentPoints()), words(C_ClassTalents.HasUnspentHeroTalentPoints())
	end)
	ask("talents.tree-info", function()
		local info, all, gates = C_Traits.GetTreeInfo(config, tree), {}, {}
		for key, value in pairs(info) do if type(value) ~= "table" then all[#all + 1] = key .. "=" .. tostring(value) end end
		for _, gate in ipairs(info.gates) do gates[#gates + 1] = gate.topLeftNodeID .. ":" .. gate.conditionID end
		table.sort(all)
		return table.concat(all, " "), table.concat(gates, " ")
	end)
	-- Is spentAmountRequired the total or what is still missing? The gates of the own tree.
	ask("talents.gates", function()
		local all = {}
		for _, gate in ipairs(C_Traits.GetTreeInfo(config, tree).gates) do
			local cond = C_Traits.GetConditionInfo(config, gate.conditionID)
			all[#all + 1] = words(cond.condID, cond.type, cond.isMet, cond.isGate, cond.isAlwaysMet, cond.isSufficient, cond.spentAmountRequired, cond.traitCurrencyID, cond.playerLevel, cond.tooltipFormat)
		end
		return table.concat(all, "; ")
	end)
	-- "Requires $@spellname6343 talent" (Warrior): does the client fill in the name, and does it answer for another class?
	ask("talents.condition-text", function()
		local one, two = C_Traits.GetConditionInfo(config, 41329), C_Traits.GetConditionInfo(config, 41323)
		return one and one.tooltipFormat, one and one.isMet, two and two.tooltipFormat, two and two.isMet
	end)
	-- A node of another specialization, of another class (Mage or Warrior), none, and an ID that does not exist.
	ask("talents.foreign-nodes", function()
		local hidden
		for _, node in ipairs(nodes) do if not node.isVisible then hidden = hidden or node.ID end end
		local all, other = {}, C_Traits.GetTreeNodes(tree == 658 and 850 or 658)
		for _, id in ipairs({ hidden or 0, other and other[1] or 0, 0, 999999999 }) do
			local node = C_Traits.GetNodeInfo(config, id)
			all[#all + 1] = node and words(id == node.ID, node.ID == 0, node.posX, node.posY, node.type, node.maxRanks, node.currentRank, node.isVisible, #node.entryIDs, #node.visibleEdges) or "nil"
		end
		return table.concat(all, "; ")
	end)
	-- Does the text follow the rank? Up to three talents with several ranks; game text only.
	ask("talents.description", function()
		local all = {}
		for _, node in ipairs(nodes) do
			if #all < 3 and node.isVisible and node.maxRanks > 1 and node.type == 0 then
				local entry = node.entryIDs[1]
				all[#all + 1] = entry .. ": " .. tostring(C_Traits.GetTraitDescription(entry, 1)):sub(1, 160) .. " | " .. tostring(C_Traits.GetTraitDescription(entry, node.maxRanks)):sub(1, 160)
			end
		end
		return table.concat(all, " || ")
	end)
	-- Chosen talents that replace a spell: old, new, then what each function says about the old one and the new one.
	ask("talents.overrides", function()
		local all = {}
		for _, node in ipairs(nodes) do
			local entry = node.currentRank > 0 and node.activeEntry and C_Traits.GetEntryInfo(config, node.activeEntry.entryID)
			local talent = entry and entry.definitionID and C_Traits.GetDefinitionInfo(entry.definitionID)
			local old, new = talent and talent.overriddenSpellID, talent and talent.spellID
			if old and new and #all < 15 then
				all[#all + 1] = words(old, new, "now", C_SpellBook.FindSpellOverrideByID(old), C_Spell.GetOverrideSpell(old), "base", C_SpellBook.FindBaseSpellByID(new),
					"known", bits(C_SpellBook.IsSpellKnown(old), C_SpellBook.IsSpellKnown(new)), "book", bits(C_SpellBook.IsSpellInSpellBook(old), C_SpellBook.IsSpellInSpellBook(new)),
					"passive", bits(C_Spell.IsSpellPassive(new)))
			end
		end
		return table.concat(all, "; ")
	end)
	-- Spell book slots whose spell is not the one they hold: line, held, shown.
	ask("talents.book-overrides", function()
		local all = {}
		for line = 1, C_SpellBook.GetNumSpellBookSkillLines() do
			local info = C_SpellBook.GetSpellBookSkillLineInfo(line)
			for slot = info.itemIndexOffset + 1, info.itemIndexOffset + info.numSpellBookItems do
				local item = C_SpellBook.GetSpellBookItemInfo(slot, Enum.SpellBookSpellBank.Player)
				if item and item.spellID and item.actionID ~= item.spellID then all[#all + 1] = words(line, item.actionID, item.spellID, item.itemType) end
			end
		end
		return table.concat(all, "; ")
	end)
	-- Is the active config one of the saved loadouts? Only yes or no, no IDs and no names.
	ask("talents.loadouts", function()
		local saved, info = C_ClassTalents.GetConfigIDsBySpecID(spec), C_Traits.GetConfigInfo(config)
		return #saved, tContains(saved, config), tContains(saved, C_ClassTalents.GetLastSelectedSavedConfigID(spec) or 0), info.type, #info.treeIDs, info.usesSharedActionBars,
			C_ClassTalents.GetHasStarterBuild(), C_ClassTalents.GetStarterBuildActive(), C_ClassTalents.GetNextStarterBuildPurchase()
	end)
	-- What a node of each kind costs. Key: node type, purchased, granted, hero tree.
	ask("talents.costs", function()
		return tally(function(count)
			for _, node in ipairs(nodes) do
				if node.isVisible then count(node.type .. bits(node.ranksPurchased > 0, node.currentRank > node.ranksPurchased, node.subTreeID) .. ":" .. costs(C_Traits.GetNodeCost(config, node.ID))) end
			end
		end)
	end)
end
probe.once.talents = talents
