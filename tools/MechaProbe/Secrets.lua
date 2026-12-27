-- Questions about secrets, taint, forbidden frames and groups that the engine answers by inference or by the documentation alone.
-- Read-only, nothing visible, no names.
-- "Alone" needs no group. "Group" lines are useful in a follower dungeon: before a fight, in a fight and at a boss.

local _, probe = ...
local ask, holder, texture, fontString, bar = probe.ask, probe.holder, probe.texture, probe.fontString, probe.bar

-- At load time, outside of the questions: which events announce a group and its roles. Only their order is kept.
local order, groupEvents = {}, CreateFrame("Frame")
for _, event in ipairs({ "GROUP_FORMED", "GROUP_JOINED", "GROUP_ROSTER_UPDATE", "PLAYER_ROLES_ASSIGNED", "ROLE_CHANGED_INFORM", "GROUP_LEFT" }) do groupEvents:RegisterEvent(event) end
groupEvents:SetScript("OnEvent", function(_, event)
	if #order < 30 then order[#order + 1] = ("%.2f %s %s %d"):format(GetTime() % 1000, event, UnitGroupRolesAssigned("player"), GetNumGroupMembers()) end
end)

local UNIT_FUNCTIONS = [[CanInspect GetRaidTargetIndex GetUnitChargedPowerPoints GetUnitHealthModifier GetUnitMaxHealthModifier GetUnitPowerBarInfo GetUnitPowerModifier
GetUnitSpeed GetUnitTotalModifiedMaxHealthPercent IsFalling IsFlying IsSubmerged IsSwimming UnitAffectingCombat UnitArmor UnitAttackPower UnitAttackSpeed UnitCastingDuration
UnitCastingInfo UnitChannelDuration UnitChannelInfo UnitClass UnitClassBase UnitClassification UnitControllingVehicle UnitCreatureFamily UnitCreatureID UnitCreatureType UnitDamage
UnitDistanceSquared UnitExists UnitFullName UnitGUID UnitGetAvailableRoles UnitGetIncomingHeals UnitGetTotalAbsorbs UnitGetTotalHealAbsorbs UnitGroupRolesAssigned
UnitGroupRolesAssignedEnum UnitHasIncomingResurrection UnitHasVehicleUI UnitHealth UnitHealthMax UnitHealthMissing UnitHealthPercent UnitHonorLevel UnitInAnyGroup UnitInOtherParty
UnitInParty UnitInPartyIsAI UnitInRaid UnitInRange UnitInSubgroup UnitInVehicle UnitIsAFK UnitIsBossMob UnitIsCharmed UnitIsConnected UnitIsDND UnitIsDead UnitIsDeadOrGhost
UnitIsFeignDeath UnitIsGhost UnitIsGroupAssistant UnitIsGroupLeader UnitIsHumanPlayer UnitIsInteractable UnitIsMinion UnitIsPVP UnitIsPlayer UnitIsPossessed UnitIsQuestBoss
UnitIsTapDenied UnitIsTrivial UnitIsUnconscious UnitIsVisible UnitLeadsAnyGroup UnitName UnitNameUnmodified UnitOwnerGUID UnitPVPName UnitPhaseReason UnitPlayerControlled
UnitPlayerOrPetInParty UnitPosition UnitPower UnitPowerBarID UnitPowerMax UnitPowerMissing UnitPowerPercent UnitPowerType UnitRace UnitRealmRelationship UnitSelectionColor
UnitSelectionType UnitSex UnitSexBase UnitSpellHaste UnitSpellTargetClass UnitSpellTargetName UnitStagger UnitThreatSituation UnitUsingVehicle UnitXP]]

local function moreSecrets()
	-- The result or the error of one step, for questions with several.
	local function try(...) return (select(2, pcall(...))) end

	-- Alone: values.
	ask("caps.kept.format", function() local v = secretwrapwithcaps(126, 5); return hasanysecretcaps(string.format("%d", v), 126), hasanysecretcaps(tostring(v), 126) end)
	ask("op.equal-nil", function()
		return try(function() return secretwrap(5) == nil end), try(function() return secretwrap("a") == nil end), try(function() return secretwrap(true) == nil end)
	end)
	ask("op.call", function() return secretwrap(function() return 1 end)() end)
	ask("lib.string.format.misfit", function()
		return try(string.format, "%d", secretwrap(true)), try(string.format, "%d", secretwrap({})), try(string.format, "%y", secretwrap(5)), try(string.format, "%.2q", secretwrap("a"))
	end)
	ask("secret-table.access", function()
		local t = secretwrap({ a = 1 })
		return try(function() return t.a end), try(function() t.a = 2 end), try(function() return #t end), try(rawget, t, "a"), try(unpack, t)
	end)

	-- Alone: functions and widgets.
	ask("accessor.spell", function()
		local spell = secretwrap(6603)
		local icon, info = C_Spell.GetSpellTexture(spell), C_Spell.GetSpellInfo(spell)
		return C_Spell.GetSpellName(spell), icon, hasallsecretcaps(icon, 64), info.name, info.spellID, info.iconID, hasanysecretcaps(info.iconID, 126)
	end)
	ask("accessor.secret-in-structure", function() return texture():SetGradient("HORIZONTAL", CreateColor(secretwrap(1), 0, 0, 1), CreateColor(1, 1, 1, 1)) end)
	ask("accessor.duration", function()
		local d = C_Spell.GetSpellCooldownDuration(8690) -- Hearthstone; secret in a fight
		local left = d:GetRemainingDuration()
		return d:HasSecretValues(), left, hasallsecretcaps(left, 2), hasallsecretcaps(left, 8), d:IsActive(), d:IsZero(), d:GetModRate()
	end)
	ask("widget.SetToDefaults", function()
		local f = fontString(); f:SetText(secretwrap("abc")); f:SetToDefaults()
		local text = f:GetText()
		f:SetFontObject(GameFontNormal); f:SetText("abc")
		return text, f:GetText(), f:GetStringWidth()
	end)
	ask("widget.bar-fill", function()
		local b = bar(); b:SetSize(100, 10); b:SetPoint("CENTER", UIParent); b:SetStatusBarTexture("Interface\\Buttons\\WHITE8X8")
		local fill = b:GetStatusBarTexture()
		b:SetMinMaxValues(0, 10); b:SetValue(5)
		local public, edge = fill:GetWidth(), fill:GetRight() - b:GetLeft()
		b:SetValue(secretwrapwithcaps(2, 5))
		return public, edge, fill:GetWidth(), fill:GetRight(), (select(5, fill:GetTexCoord())), b:GetWidth()
	end)
	ask("widget.child-of-secret-alpha", function()
		local p = CreateFrame("Frame", nil, holder); local c = CreateFrame("Frame", nil, p)
		p:SetAlpha(secretwrapwithcaps(126, 0.5))
		return p:GetAlpha(), p:GetEffectiveAlpha(), c:GetAlpha(), c:GetEffectiveAlpha(), c:IsVisible()
	end)

	-- Alone: taint and forbidden frames.
	ask("taint.debuglocals", function() local hidden, shown = secretwrap(5), 6; local text = debuglocals(1); return text, shown, issecretvalue(hidden) end)
	ask("taint.index-chain", function() return (issecurevariable(setmetatable({}, { __index = _G }), "UIParent")), (issecurevariable(holder, "SetAlpha")), issecurevariable(GameTooltip, "SetOwner") end)
	ask("forbidden.methods", function()
		local answers, order, f = {}, {}, EnumerateFrames()
		while f do
			if f:IsForbidden() then
				for _, method in ipairs({ "GetObjectType", "IsShown", "GetWidth", "CanBeAccessedInContext" }) do
					local ok, result = pcall(function() return f[method](f) end)
					local key = method .. (ok and " answers" or ": " .. tostring(result))
					if not answers[key] then answers[key] = 0; order[#order + 1] = key end
					answers[key] = answers[key] + 1
				end
			end
			f = EnumerateFrames(f)
		end
		for i, key in ipairs(order) do order[i] = key .. " x" .. answers[key] end
		return table.concat(order, "; ")
	end)

	-- Alone and in a group. The first two values are the specialization and its role.
	ask("group.roles", function()
		local id, _, _, _, role = C_SpecializationInfo.GetSpecializationInfo(C_SpecializationInfo.GetSpecialization())
		local counts = GetGroupMemberCounts()
		return id, role, UnitGroupRolesAssigned("player"), UnitGroupRolesAssigned("party1"), UnitGroupRolesAssigned("party2"), UnitGroupRolesAssigned("party3"),
			UnitGroupRolesAssigned("party4"), counts.TANK, counts.HEALER, counts.DAMAGER, counts.NOROLE
	end)
	ask("group.roster-row", function()
		local _, rank, subgroup, _, _, _, _, online, dead, role, masterLooter, combatRole = GetRaidRosterInfo(1)
		return select("#", GetRaidRosterInfo(1)), rank, subgroup, online, dead, role, masterLooter, combatRole, (select("#", GetRaidRosterInfo(2)))
	end)
	ask("group.events", function() return table.concat(order, "; ") end)

	-- Group, best also in a fight. Per function one letter for each result: s secret, p public, n nil. Functions without a secret are left out.
	for _, unit in ipairs({ "player", "target", "targettarget", "party1", "party1target", "nameplate1", "boss1" }) do
		if UnitExists(unit) then
			ask("unit-secrets." .. unit, function()
				local out = {}
				local function note(name, ok, ...)
					local letters = ""
					for i = 1, select("#", ...) do local v = select(i, ...); letters = letters .. (issecretvalue(v) and "s" or v == nil and "n" or "p") end
					if not ok or letters:find("s") then out[#out + 1] = name .. (ok and "=" .. letters or "!") end
				end
				for name in UNIT_FUNCTIONS:gmatch("%S+") do if _G[name] then note(name, pcall(_G[name], unit)) end end
				return table.concat(out, " ")
			end)
		end
	end
	ask("unit.compound", function()
		return C_Secrets.CanCompareUnitTokens("party1target", "player"), UnitIsUnit("party1target", "player"), UnitIsUnit("party1", "player"), issecretvalue((UnitName("party1target")))
	end)
	ask("secrets.totem", function() return C_Secrets.ShouldTotemSlotBeSecret(1), GetTotemInfo(1) end)
	ask("secrets.threat-values", function() return C_Secrets.ShouldUnitThreatValuesBeSecret("player", "target"), UnitDetailedThreatSituation("player", "target") end)
	ask("timeline.info", function()
		local ids = C_EncounterTimeline.GetEventList()
		local info = ids[1] and C_EncounterTimeline.GetEventInfo(ids[1])
		if not info then return #ids end
		return #ids, info.source, info.spellName, info.spellID, info.iconFileID, info.duration, info.icons, info.severity, info.isApproximate
	end)

	-- Group: what an aura event carries. Asked at the first one after this, best in a fight.
	local resume, auras = probe.remember(), CreateFrame("Frame")
	auras:RegisterUnitEvent("UNIT_AURA", "player", "party1")
	auras:SetScript("OnEvent", function(self, _, unit, info)
		self:UnregisterAllEvents()
		resume()
		ask("event.unit-aura", function()
			if issecretvalue(info) then return unit, info end
			return unit, issecrettable(info), try(function() return info.isFullUpdate end), try(function() return info.addedAuras end), try(function() return info.updatedAuraInstanceIDs end),
				try(function() return info.updatedAuraInstanceIDs[1] end), try(function() return info.addedAuras[1].auraInstanceID end), try(function() return info.addedAuras[1].spellId end),
				try(function() return info.addedAuras[1].duration end)
		end)
	end)
end

-- Once, from the slash command: the spells whose secrecy does not depend on the situation (0 never, 1 always, 2 depends). It reads
-- a part of the ids in each frame, for about ten seconds, and keeps at most 3000 ids of a kind.
local function spellFlags()
	local done = probe.wait()
	local resume, id, found = probe.remember(), 0, { GetSpellAuraSecrecy = {}, GetSpellCooldownSecrecy = {}, GetSpellCastSecrecy = {} }
	local function scan()
		for _ = 1, 4000 do
			id = id + 1
			if C_Spell.DoesSpellExist(id) then
				for name, kinds in pairs(found) do
					local ok, kind = pcall(C_Secrets[name], id)
					kind = ok and kind or "error"
					local list = kinds[kind] or { count = 0 }
					kinds[kind], list.count = list, list.count + 1
					if #list < 3000 then list[#list + 1] = id end
				end
			end
		end
		if id < 1400000 then C_Timer.After(0, scan) return end
		resume()
		for name, kinds in pairs(found) do
			for kind, list in pairs(kinds) do ask(("spell-flags.%s.%s"):format(name, kind), function() return list.count, kind ~= 2 and table.concat(list, " ") or "" end) end
		end
		done()
	end
	-- After the ten seconds in which others measure times, because this makes frames slow.
	C_Timer.After(14, scan)
end

-- Also from the slash command: Blizzard's chat box calls the addon's function and then assigns this variable (ChatFrameEditBox.lua:271).
-- Is that assignment tainted? If yes, taint stays after an addon function has returned to secure code.
local function afterSlash()
	local resume = probe.remember()
	ask("taint.slash.before", issecurevariable, "ACTIVE_CHAT_EDIT_BOX")
	C_Timer.After(0, function() resume(); ask("taint.slash.after", issecurevariable, "ACTIVE_CHAT_EDIT_BOX") end)
end

probe.parts.moreSecrets = moreSecrets
probe.once.spellFlags, probe.afterSlash = spellFlags, afterSlash
