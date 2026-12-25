local C = MechaConformance
local DOC = "doc:CooldownViewerDocumentation.lua "
local BLIZZARD = "lua:Blizzard_CooldownViewer/CooldownViewer.lua "
local Category = Enum.CooldownViewerCategory
local VIEWERS = {
	{ "EssentialCooldownViewer", Category.Essential }, { "UtilityCooldownViewer", Category.Utility },
	{ "BuffIconCooldownViewer", Category.TrackedBuff }, { "BuffBarCooldownViewer", Category.TrackedBar },
}

-- The game window of a person starts with the CVar the person chose, the tests with the client's default.
local function withViewers(fn)
	C.secure([[C_CVar.SetCVar("cooldownViewerEnabled", "1")]])
	local ok, err = pcall(fn)
	C.secure([[C_CVar.SetCVar("cooldownViewerEnabled", "0")]])
	if not ok then
		error(err, 0)
	end
end

local function shownItems(viewer)
	local items = {}
	for _, item in ipairs({ viewer:GetChildren() }) do
		if item.GetCooldownID and item:GetCooldownID() and item:IsShown() then
			items[#items + 1] = item
		end
	end
	return items
end

C.documented("cooldowns.available", DOC .. "IsCooldownViewerAvailable", function()
	C.eq((C_CooldownViewer.IsCooldownViewerAvailable()), true, "available")
end)

C.documented("cooldowns.entries-describe-themselves", DOC .. "GetCooldownViewerCooldownInfo", function()
	for name, category in pairs(Category) do
		for _, id in ipairs(C_CooldownViewer.GetCooldownViewerCategorySet(category, true)) do
			local info = C_CooldownViewer.GetCooldownViewerCooldownInfo(id)
			C.eq(info.cooldownID, id, name .. " " .. id .. ": cooldownID")
			C.eq(info.category, category, name .. " " .. id .. ": category")
			C.eq(info.spellID ~= nil or info.spellCategoryID ~= nil or info.equipSlot ~= nil, true, name .. " " .. id .. ": has a source")
			C.eq(info.hasAura or not info.selfAura, true, name .. " " .. id .. ": selfAura needs an aura")
			C.eq(#C_CooldownViewer.GetValidAlertTypes(id) > 0, true, name .. " " .. id .. ": alerts")
		end
	end
end)

C.documented("cooldowns.unlearned-entries-on-request", DOC .. "GetCooldownViewerCategorySet allowUnlearned", function()
	for _, viewer in ipairs(VIEWERS) do
		local known = C_CooldownViewer.GetCooldownViewerCategorySet(viewer[2])
		local all = C_CooldownViewer.GetCooldownViewerCategorySet(viewer[2], true)
		C.eq(#known > 0, true, viewer[1] .. ": known entries")
		C.eq(#all >= #known, true, viewer[1] .. ": all entries")
		for _, id in ipairs(known) do
			C.eq(tContains(all, id), true, viewer[1] .. ": known entry in the list of all")
			C.eq(C_CooldownViewer.GetCooldownViewerCooldownInfo(id).isKnown, true, viewer[1] .. " " .. id .. ": isKnown")
		end
	end
end)

C.inferred("cooldowns.known-spells-belong-to-the-character", BLIZZARD .. "GetSpellID", function()
	for _, id in ipairs(C_CooldownViewer.GetCooldownViewerCategorySet(Category.Essential)) do
		local info = C_CooldownViewer.GetCooldownViewerCooldownInfo(id)
		if info.spellID then
			local spell = info.overrideSpellID or info.spellID
			C.eq(C_SpellBook.IsSpellInSpellBook(spell, Enum.SpellBookSpellBank.Player, true), true, C_Spell.GetSpellName(spell) or tostring(spell))
		end
	end
end)

C.documented("cooldowns.unknown-entry", DOC .. "GetCooldownViewerCooldownInfo MayReturnNothing", function()
	C.eq(select("#", C_CooldownViewer.GetCooldownViewerCooldownInfo(1)), 0, "number of return values")
end)

C.inferred("cooldowns.blizzard-viewers", "lua:Blizzard_CooldownViewer/CooldownViewerSettingsDataProvider.lua (HideByDefault)", function()
	withViewers(function()
		Mecha.AdvanceTime(0.5)
		for index = 1, 2 do
			local name, category = unpack(VIEWERS[index])
			local expected = 0
			for _, id in ipairs(C_CooldownViewer.GetCooldownViewerCategorySet(category)) do
				local flags = C_CooldownViewer.GetCooldownViewerCooldownInfo(id).flags
				expected = expected + (FlagsUtil.IsSet(flags, Enum.CooldownSetSpellFlags.HideByDefault) and 0 or 1)
			end
			C.eq(_G[name]:IsVisible(), true, name .. " is visible")
			C.eq(#shownItems(_G[name]), expected, name .. ": icons")
		end
	end)
end)

C.inferred("cooldowns.icon-follows-the-cooldown", BLIZZARD .. "SPELL_UPDATE_COOLDOWN", function()
	withViewers(function()
		Mecha.AdvanceTime(0.5)
		local item
		for _, candidate in ipairs(shownItems(EssentialCooldownViewer)) do
			local spell = candidate:GetSpellID()
			if (GetSpellBaseCooldown(spell) or 0) > 5000 and not C_Spell.GetSpellCharges(spell) then
				item = item or candidate
			end
		end
		C.eq(item ~= nil, true, "precondition: an icon of a spell with a cooldown")
		C.eq(item:GetCooldownFrame():IsShown(), false, "cooldown before the cast")
		Mecha.SetCooldown(item:GetSpellID(), 30)
		Mecha.AdvanceTime(0.2)
		C.eq(item:GetCooldownFrame():IsShown(), true, "cooldown after the cast")
	end)
end)

C.inferred("cooldowns.no-errors-in-a-fight", BLIZZARD .. "OnEvent", function()
	withViewers(function()
		assertNoErrors(function()
			Mecha.ApplyScenario("raid-boss")
			Mecha.AdvanceTime(5)
		end)
	end)
end)

C.done()
