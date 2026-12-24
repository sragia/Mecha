-- Functions, events, error texts and the order of things. Asked once, by /mechaprobe.
-- Nothing here is visible: the frames have no points or no size. No names, only types where a result could hold one.

local _, probe = ...
local ask, holder, texture, fontString, bar, describe = probe.ask, probe.holder, probe.texture, probe.fontString, probe.bar, probe.describe

-- The order of the events of a login, only their names. Runs while the addon loads.
local startup, startupFrame = {}, CreateFrame("Frame")
pcall(startupFrame.RegisterAllEvents, startupFrame) -- an error here must not stop the file
startupFrame:SetScript("OnEvent", function(_, event)
	if startup.done then return end
	local last = startup[#startup]
	if last and last.event == event then last.count = last.count + 1 else startup[#startup + 1] = { event = event, count = 1 } end
end)

local function engine()
	local resume = probe.remember()
	local function later(delay, name, fn) C_Timer.After(delay, function() resume(); ask(name, fn) end) end
	local function kinds(list) -- the types of what each function returns
		local out = {}
		for _, name in ipairs(list) do
			local fn = _G[name]
			local function add(ok, ...)
				local types = {}
				for i = 1, select("#", ...) do types[i] = type((select(i, ...))) end
				out[#out + 1] = name .. "=" .. (ok and table.concat(types, "/") or "error")
			end
			if fn then add(pcall(fn)) else out[#out + 1] = name .. "=absent" end
		end
		return table.concat(out, " ")
	end
	local function failures(...) -- what these wrong calls say
		local out = {}
		for i = 1, select("#", ...) do local ok, message = pcall((select(i, ...))); out[i] = ok and "no error" or tostring(message) end
		return unpack(out)
	end

	ask("order.login-events", function()
		startup.done = true
		local stopped = pcall(startupFrame.UnregisterAllEvents, startupFrame) -- RegisterAllEvents may have made this forbidden
		local out = {}
		for i, entry in ipairs(startup) do out[i] = entry.event .. (entry.count > 1 and "*" .. entry.count or "") end
		return stopped, table.concat(out, " ")
	end)

	-- Heal prediction with public values: every getter for every mode.
	local function prediction(values)
		local out = {}
		for _, mode in ipairs({ { "default" }, { "SetDamageAbsorbClampMode", 1 }, { "SetDamageAbsorbClampMode", 2 }, { "SetHealAbsorbClampMode", 1 }, { "SetHealAbsorbMode", 1 },
			{ "SetIncomingHealClampMode", 1 }, { "SetIncomingHealOverflowPercent", 1.2 }, { "SetMaximumHealthMode", 1 }, { "SetMaximumHealthMode", 2 } }) do
			local c, line = CreateUnitHealPredictionCalculator(), { mode[1] .. tostring(mode[2]) }
			c:SetPredictedValues(values)
			if mode[2] then c[mode[1]](c, mode[2]) end
			for _, getter in ipairs({ "GetIncomingHeals", "GetDamageAbsorbs", "GetHealAbsorbs", "GetMaximumIncomingHeals", "GetMaximumDamageAbsorbs", "GetMaximumHealAbsorbs",
				"GetMaximumHealth", "GetMissingHealth", "GetMissingHealthPercent", "GetEffectiveHealth", "GetEffectiveHealthPercent", "GetTotalModifiedMaxHealthPercent" }) do
				line[#line + 1] = strjoin(",", tostringall(c[getter](c)))
			end
			out[#out + 1] = table.concat(line, " ")
		end
		return unpack(out)
	end
	ask("heal-prediction.much-healing", prediction, { health = 60, healthMax = 100, totalIncomingHeals = 65, totalIncomingHealsFromHealer = 20, totalDamageAbsorbs = 70, totalHealAbsorbs = 10,
		totalModifiedMaxHealthPercent = 0.25 })
	ask("heal-prediction.much-absorbed", prediction, { health = 60, healthMax = 100, totalIncomingHeals = 30, totalIncomingHealsFromHealer = 20, totalDamageAbsorbs = 5, totalHealAbsorbs = 95,
		totalModifiedMaxHealthPercent = 0 })
	ask("heal-prediction.defaults", function()
		local c = CreateUnitHealPredictionCalculator()
		return c:GetDamageAbsorbClampMode(), c:GetHealAbsorbClampMode(), c:GetHealAbsorbMode(), c:GetIncomingHealClampMode(), c:GetIncomingHealOverflowPercent(), c:GetMaximumHealthMode(),
			c:GetCurrentHealthPercent(), c:GetMissingHealthPercent(), c:HasSecretValues()
	end)
	ask("heal-prediction.player", function()
		local c = CreateUnitHealPredictionCalculator()
		UnitGetDetailedHealPrediction("player", "player", c)
		return c:HasSecretValues(), c:GetCurrentHealth(), hasallsecretcaps(c:GetCurrentHealth(), 10), c:GetMaximumHealth(), c:GetMissingHealthPercent(), c:GetDamageAbsorbs()
	end)
	ask("heal-prediction.player-caps", function()
		local c = CreateUnitHealPredictionCalculator()
		UnitGetDetailedHealPrediction("player", nil, c)
		local amount, clamped, overflow = c:GetDamageAbsorbs()
		local values = c:GetPredictedValues()
		return hasallsecretcaps(amount, 10), hasallsecretcaps(clamped, 16), hasallsecretcaps(overflow, 10), issecrettable(values), values.health, values.healthMax
	end)

	-- Functions that exist and are not documented: is `IsThing` a boolean and `GetNumThings` a number?
	ask("undocumented.questions", kinds, { "IsBNLogin", "IsChatAFK", "IsChatDND", "IsInAuthenticatedRank", "IsInScenarioGroup", "IsMasterLooter", "IsMouselooking", "IsOutlineModeSupported",
		"IsPetActive", "IsPetAttackActive", "IsPlayerNeutral", "IsUsingVehicleControls", "IsVehicleAimAngleAdjustable", "IsWargame", "IsGamePadFreelookEnabled", "HasWandEquipped",
		"HasLoadedCUFProfiles", "CanCancelScene", "CanInitiateWarGame", "CanJoinBattlefieldAsGroup", "CanResetTutorials", "CanSwitchVehicleSeats" })
	ask("undocumented.numbers", kinds, { "GetNumBattlefieldVehicles", "GetNumFlyouts", "GetNumRaidProfiles", "GetNumModifiedClickActions", "GetNumQuestLogTasks", "GetNumScenarios",
		"GetNumUnspentTalents", "GetNumUnspentPvpTalents", "GetNumWarGameTypes", "GetNumFlexRaidDungeons", "GetNumTreasurePickerItems", "GetMaxNumCUFProfiles", "GetMaxTalentTier",
		"GetNumGuildTradeSkill", "GetPetTimeRemaining", "GetBattlefieldMapIconScale", "GetCurrentScaledResolution", "GetMonitorAspectRatio", "GetRunningMacro", "GetRunningMacroButton",
		"GetLootInfo", "GetHomePartyInfo", "GetVideoCaps", "GetDailyQuestsCompleted" })
	ask("undocumented.base-cooldown", function()
		local function get(spell) return strjoin("/", tostringall(GetSpellBaseCooldown(spell))) end
		return get(6552), get(642), get(585), get(1)
	end)
	ask("undocumented.removemulti", function()
		local t = { 1, 2, 3, 4, 5 }
		return strjoin("/", tostringall(table.removemulti(t, 2, 2))), table.concat(t, "/"), (select(2, pcall(table.removemulti, t, 3, 2)))
	end)

	ask("exists", function()
		local out = {}
		for _, name in ipairs({ "CreateForbiddenFrame", "CreateSecureDelegate", "loadstring_untainted", "pcallwithenv", "setsecurehookforbidden", "hassecrettag", "secretwrapwithtag",
			"ProcessExceptionClient", "GetGamePadButtonBindingNames", "IsCollisionEnabled", "C_StoreSecure", "C_TableUtil", "C_LiveEvent", "C_ProductChoice", "C_ConfigurationWarnings",
			"C_CombatLogInternal", "C_CinematicList", "C_BarberShopInternal", "C_WorldSafeLocsUIInternal" }) do out[#out + 1] = name .. "=" .. type(_G[name]) end
		out[#out + 1] = "GetArenaOpponentSpec=" .. type(C_PvP.GetArenaOpponentSpec)
		return table.concat(out, " ")
	end)
	ask("events.valid", function()
		local out = {}
		for _, event in ipairs({ "GLYPH_ADDED", "GLYPH_REMOVED", "SETTINGS_HEADER_TEXT_UPDATE", "COMBAT_LOG_EVENT_INTERNAL_UNFILTERED", "COMBAT_LOG_EVENT_UNFILTERED", "COMBAT_LOG_EVENT",
			"MINIMAP_PING", "TOOLTIP_SHOW_ITEM_COMPARISON", "COMBAT_LOG_REFILTER_ENTRIES", "LUA_WARNING", "PLAYER_LOGIN" }) do
			out[#out + 1] = event .. "=" .. tostring(C_EventUtils.IsEventValid(event)) .. "/" .. tostring(C_EventUtils.IsCallbackEvent(event))
		end
		return table.concat(out, " ")
	end)
	ask("cvars.defaults", function()
		local out = {}
		for _, name in ipairs({ "accountNeedsTurnStrafeDialog", "discordClientEnabled", "GamePadCameraPitchSpeed", "GamePadCameraYawSpeed", "hardcoreDeathAlertType", "hardcoreDeathChatType",
			"lockActionBars", "lowLatencyMinInterval", "movieSubtitleBackground", "nameplateCheckDistanceForTarget", "nameplateEnemyNpcAuraDisplay", "nameplateEnemyPlayerAuraDisplay",
			"nameplateNotSelectedAlpha", "nameplateShowAllPersonalAuras", "nameplateShowFriendlyRealmName", "raidFramesDispelIndicatorOverlayAnimation", "raidVolumeFog", "raidVolumeFogLevel",
			"scriptErrors", "showTutorials", "volumeFog", "volumeFogLevel", "worldMapShowCursorCoords", "worldMapShowPlayerCoords" }) do
			out[#out + 1] = name .. "=" .. tostring(C_CVar.GetCVarDefault(name))
		end
		return table.concat(out, " ")
	end)

	-- What wrong arguments say.
	ask("errors.functions", failures, function() C_Map.GetMapInfo() end, function() C_Map.GetMapInfo("x") end, function() C_Map.GetMapInfo({}) end, function() C_Map.GetMapInfo(1 / 0) end,
		function() C_Timer.After("x", print) end, function() C_Timer.After(1) end, function() UnitHealth() end, function() UnitHealth({}) end, function() UnitIsUnit("player") end,
		function() CreateFrame() end, function() CreateFrame("Nope") end, function() CreateFrame("Frame", nil, "x") end)
	ask("errors.widgets", function()
		local f, t, s, b = CreateFrame("Frame", nil, holder), texture(), fontString(), bar()
		return failures(function() f:SetPoint() end, function() f:SetPoint("NOPE") end, function() f:SetPoint("CENTER", "NoSuchFrame") end, function() f:SetPoint("CENTER", f) end,
			function() f:SetSize() end, function() f:SetSize("x", 1) end, function() f:SetAlpha() end, function() f:SetScale(0) end, function() f:SetFrameStrata("NOPE") end,
			function() f:SetScript("OnNope", print) end, function() f:SetScript("OnShow", 5) end, function() f:RegisterEvent("NOPE") end, function() f:SetParent(5) end,
			function() t:SetTexCoord(1) end, function() t:SetVertexColor() end, function() s:SetText({}) end, function() s:SetJustifyH("NOPE") end, function() s:SetFont("x") end,
			function() b:SetValue() end, function() b:SetMinMaxValues(1) end, function() f.SetPoint({}, "CENTER") end)
	end)
	ask("errors.forbidden-frame", function() return CreateFrameWithOptions({ frameType = "Frame", forbidden = true }) end)

	ask("enumerate-frames", function()
		local forbidden, other, f = 0, 0, EnumerateFrames()
		while f do
			if f:IsForbidden() then forbidden = forbidden + 1 elseif not f:IsObjectType("Frame") then other = other + 1 end
			f = EnumerateFrames(f)
		end
		return forbidden, other
	end)

	-- The order of things.
	ask("edit-box.focus", function()
		local e = CreateFrame("EditBox", nil, UIParent)
		local created = e:HasFocus()
		e:ClearFocus(); e:Hide(); e:Show()
		local shown = e:HasFocus()
		e:ClearFocus(); e:Hide()
		return e:IsAutoFocus(), created, shown
	end)
	local box = CreateFrame("EditBox", nil, UIParent)
	later(0, "edit-box.focus-next-frame", function() local focus = box:HasFocus(); box:ClearFocus(); box:Hide(); return focus end)

	local seen, field = {}, CreateFrame("EditBox", nil, UIParent)
	field:SetAutoFocus(false); field:ClearFocus(); field:SetFontObject("GameFontNormal")
	field:SetScript("OnTextChanged", function(self, byUser) seen[#seen + 1] = "changed:" .. self:GetText() .. ":" .. tostring(byUser) end)
	field:SetText("a"); seen[#seen + 1] = "set a"
	field:SetText("b"); field:SetText("b"); seen[#seen + 1] = "set b twice"
	later(0.3, "order.text-changed", function() field:Hide(); return table.concat(seen, " ") end)

	local sizes, sized = {}, CreateFrame("Frame", nil, UIParent)
	sized:SetPoint("CENTER")
	sized:SetScript("OnSizeChanged", function(_, width) sizes[#sizes + 1] = "changed:" .. math.floor(width + 0.5) end)
	sized:SetSize(10, 10); sizes[#sizes + 1] = "set 10"
	sized:GetWidth(); sizes[#sizes + 1] = "read"
	sized:SetSize(20, 20); sized:SetSize(30, 30); sizes[#sizes + 1] = "set 20 and 30"
	later(0.3, "order.size-changed", function() sized:Hide(); return table.concat(sizes, " ") end)

	local order, updated = {}, CreateFrame("Frame", nil, UIParent)
	updated:SetScript("OnUpdate", function(self) order[#order + 1] = "update"; if #order > 12 then self:Hide() end end)
	C_Timer.After(0, function() order[#order + 1] = "timer"; C_Timer.After(0, function() order[#order + 1] = "timer of a timer" end); RunNextFrame(function() order[#order + 1] = "next frame" end) end)
	later(1, "order.update-and-timers", function() updated:Hide(); return table.concat(order, ", ") end)

	-- A colour curve gives a table or four numbers: are they secret, and which capabilities do they have?
	ask("caps.colour-curve", function()
		local curve = C_CurveUtil.CreateColorCurve()
		curve:AddPoint(0, CreateColor(1, 0, 0, 1))
		curve:AddPoint(1, CreateColor(0, 1, 0, 1))
		local function caps(value)
			local has = {}
			for name, bit in pairs(Enum.SecretCapability) do if bit > 0 and hasanysecretcaps(value, bit) then has[#has + 1] = name end end
			table.sort(has)
			return (issecretvalue(value) and "secret " or "public ") .. table.concat(has, "+")
		end
		local percent, texture = UnitHealthPercent("player"), holder:CreateTexture()
		local direct, evaluated = UnitHealthPercent("player", true, curve), curve:Evaluate(percent)
		return issecretvalue(direct), issecrettable(direct), caps(percent), caps(direct.r), caps(evaluated.r), caps((curve:EvaluateUnpacked(percent))), caps(secretwrapwithcaps(126, 1)),
			pcall(texture.SetVertexColor, texture, direct:GetRGB())
	end)
	-- Which reset makes a calculator public again?
	ask("heal-prediction.reset", function()
		local out = {}
		for _, reset in ipairs({ "ResetPredictedValues", "Reset", "SetToDefaults" }) do
			local c = CreateUnitHealPredictionCalculator()
			UnitGetDetailedHealPrediction("player", nil, c)
			c[reset](c)
			out[#out + 1] = strjoin(" ", reset, tostringall(c:HasSecretValues(), issecretvalue(c:GetCurrentHealth())))
		end
		return unpack(out)
	end)
	-- What do the unit functions say about a unit that does not exist? Only values without a unit, so nothing personal.
	ask("unit.absent", function()
		local function answers(unit)
			local out = {}
			local function add(name, ...)
				local fn, values = _G[name], {}
				if not fn then return end
				local function keep(...) for i = 1, select("#", ...) do values[i] = describe((select(i, ...))) end end
				keep(pcall(fn, unit, ...))
				out[#out + 1] = name .. "=" .. table.concat(values, "/", 2):sub(1, 90) .. (values[1] == "true" and "" or " (error)")
			end
			for name in ([[GetUnitChargedPowerPoints GetUnitEmpowerHoldAtMaxTime GetUnitEmpowerMinHoldTime GetUnitHealthModifier GetUnitMaxHealthModifier GetUnitPowerBarInfo
			GetUnitPowerBarStrings GetUnitPowerModifier GetUnitSpeed GetUnitTotalModifiedMaxHealthPercent UnitAffectingCombat UnitAlliedRaceInfo UnitArmor
			UnitAttackPower UnitAttackSpeed UnitBattlePetLevel UnitBattlePetSpeciesID UnitBattlePetType UnitCastingDuration UnitCastingInfo UnitChannelDuration
			UnitChannelInfo UnitChromieTimeID UnitClass UnitClassBase UnitClassification UnitControllingVehicle UnitCreatureFamily UnitCreatureID UnitCreatureType
			UnitDamage UnitDefenseSkill UnitDistanceSquared UnitEmpoweredChannelDuration UnitEmpoweredStageDurations UnitEmpoweredStagePercentages UnitExists
			UnitFullName UnitGUID UnitGetAvailableRoles UnitGetIncomingHeals UnitGetTotalAbsorbs UnitGetTotalHealAbsorbs UnitGroupRolesAssigned
			UnitGroupRolesAssignedEnum UnitHPPerStamina UnitHasEffectivelyTankAura UnitHasIncomingResurrection UnitHasLootInteraction UnitHasMouseoverHighlight
			UnitHasRelicSlot UnitHasVehiclePlayerFrameUI UnitHasVehicleUI UnitHealth UnitHealthMax UnitHealthMissing UnitHealthPercent UnitHonor UnitHonorLevel
			UnitHonorMax UnitInAnyGroup UnitInBattleground UnitInOtherParty UnitInParty UnitInPartyIsAI UnitInPartyShard UnitInRaid UnitInRange UnitInSubgroup
			UnitInVehicle UnitInVehicleControlSeat UnitInVehicleHidesPetFrame UnitIsAFK UnitIsBattlePet UnitIsBattlePetCompanion UnitIsBossMob UnitIsCharmed
			UnitIsConnected UnitIsControlling UnitIsCorpse UnitIsDND UnitIsDead UnitIsDeadOrGhost UnitIsFeignDeath UnitIsGameObject UnitIsGhost
			UnitIsGroupAssistant UnitIsGroupLeader UnitIsHumanPlayer UnitIsInInteractRange UnitIsInteractable UnitIsLieutenant UnitIsMinion UnitIsNPCAsPlayer
			UnitIsOtherPlayersBattlePet UnitIsOtherPlayersPet UnitIsPVP UnitIsPVPFreeForAll UnitIsPVPSanctuary UnitIsPlayer UnitIsPlayerControlledOrGroupMember
			UnitIsPossessed UnitIsQuestBoss UnitIsRaidOfficer UnitIsTapDenied UnitIsTrivial UnitIsUnconscious UnitIsVisible UnitIsWildBattlePet UnitLeadsAnyGroup
			UnitName UnitNameUnmodified UnitNameplateShowsWidgetsOnly UnitNumPowerBarTimers UnitOnTaxi UnitOwnerGUID UnitPVPName UnitPartialPower UnitPhaseReason
			UnitPlayerControlled UnitPlayerOrPetInParty UnitPlayerOrPetInRaid UnitPosition UnitPower UnitPowerAfterPredictedCost UnitPowerBarID
			UnitPowerBarTimerInfo UnitPowerMax UnitPowerMissing UnitPowerPercent UnitPowerType UnitPredictedPowerCost UnitPvpClassification
			UnitQuestTrivialLevelRange UnitQuestTrivialLevelRangeScaling UnitRace UnitRangedAttackPower UnitRangedDamage UnitRealmRelationship UnitSelectionColor
			UnitSelectionType UnitSex UnitSexBase UnitShouldDisplayName UnitShouldDisplaySpellTargetName UnitSpellHaste UnitSpellTargetClass UnitSpellTargetName
			UnitStagger UnitTargetsVehicleInRaidUI UnitThreatSituation UnitTreatAsPlayerForDisplay UnitTrialBankedLevels UnitTrialXP UnitUsesAmmo UnitUsingVehicle
			UnitVehicleSeatCount UnitVehicleSkin UnitWeaponAttackPower UnitWidgetSet UnitXP UnitXPMax
			]]):gmatch("%S+") do add(name) end
			for name in ("UnitCanAssist UnitCanAttack UnitCanCooperate UnitCanPetBattle UnitDetailedThreatSituation UnitIsEnemy UnitIsFriend UnitIsOwnerOrControllerOfUnit UnitIsUnit UnitReaction UnitThreatLeadSituation UnitThreatPercentageOfLead"):gmatch("%S+") do add(name, "player") end
			return table.concat(out, " ")
		end
		local known, unknown = answers("boss5"), answers("nosuchunit")
		return UnitExists("boss5"), known, known == unknown and "the same" or unknown
	end)
end
probe.once.engine = engine
