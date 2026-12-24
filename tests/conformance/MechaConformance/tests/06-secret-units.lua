local C = MechaConformance
local UNIT = "doc:UnitDocumentation.lua "
local PRED = "wiki:Secret Values#Secret predicates; doc:SecretPredicatesDocumentation.lua "
local RA = "doc:RestrictedActionsDocumentation.lua "
local SPELL = 19750 -- Flash of Light, any known spell will do
local AURA = 9300001
local function apply(name, opts) return Mecha.ApplyScenario(name, opts) end

local function addAura()
	C.secure("A_Admin.AddBuff(...)", AURA, "Mecha Conformance Buff", 135987, 60, 1)
end
local function withAura(fn)
	addAura()
	local ok, err = pcall(fn)
	C.secure("A_Admin.RemoveBuff(...)", AURA)
	if not ok then
		error(err, 0)
	end
end

C.documented("unit.health-always-secret", UNIT .. "UnitHealth SecretReturns", function()
	apply("solo-idle")
	assertSecret(UnitHealth("player"), "player, open world")
	apply("combat")
	assertSecret(UnitHealth("player"), "player, combat")
	assertSecret(UnitHealth("target"), "target, combat")
end)

-- A secret alone does not show its scale: the curve and the plain result must agree on 0 to 1.
C.documented("unit.percent-is-a-fraction", UNIT .. "UnitHealthPercent (the percentage is the input of the curve); lua:Blizzard_SharedXMLBase/CurveConstants.lua ScaleTo100 (0 to 1)", function()
	C.secure("A_Admin.SetPlayerHealth(25, 100)")
	C.secure("A_Admin.SetPlayerPower(75, 100, 0)")
	local curves = CurveConstants
	for _, row in ipairs({
		{ "health", UnitHealthPercent("player"), 0.25 },
		{ "health, scaled", UnitHealthPercent("player", true, curves.ScaleTo100), 25 },
		{ "health, reversed", UnitHealthPercent("player", true, curves.Reverse), 0.75 },
		{ "power", UnitPowerPercent("player", 0), 0.75 },
		{ "power, scaled", UnitPowerPercent("player", 0, false, curves.ScaleTo100), 75 },
	}) do
		C.eq(C.contains(row[2], row[3]), true, row[1])
	end
end)

C.documented("unit.healthmax", PRED .. "SecretWhenUnitHealthMaxRestricted", function()
	apply("combat")
	assertNotSecret(UnitHealthMax("player"), "player")
	assertSecret(UnitHealthMax("target"), "a unit that is not player-controlled")
end)

C.documented("unit.power", PRED .. "SecretWhenUnitPowerRestricted; doc:SecretPredicateAPIDocumentation.lua GetPowerTypeSecrecy", function()
	apply("solo-idle")
	local power = UnitPowerType("player")
	local secrecy = C_Secrets.GetPowerTypeSecrecy(power)
	C.eq(issecretvalue(UnitPower("player")), secrecy ~= Enum.SecrecyLevel.NeverSecret, "UnitPower is secret (power type " .. power .. ", secrecy " .. secrecy .. ")")
end)

C.inferred("unit.power-has-secret-types", PRED .. "SecretWhenUnitPowerRestricted; wiki:Patch 12.2.0/API changes (secret unit power values exist)", function()
	-- Keeps the two power cases honest: they accept whatever secrecy the engine reports.
	local secret = 0
	for _, power in pairs(Enum.PowerType) do
		if power >= 0 and C_Secrets.GetPowerTypeSecrecy(power) ~= Enum.SecrecyLevel.NeverSecret then
			secret = secret + 1
		end
	end
	C.eq(secret > 0, true, "some power type is not flagged NeverSecret")
end)

C.documented("unit.powermax-of-enemy", PRED .. "SecretWhenUnitPowerMaxRestricted", function()
	apply("combat")
	assertNotSecret(UnitPowerMax("player"), "player")
	if C_Secrets.GetPowerTypeSecrecy(Enum.PowerType.Mana) ~= Enum.SecrecyLevel.NeverSecret then
		assertSecret(UnitPowerMax("target", Enum.PowerType.Mana), "a unit that is not player-controlled")
	end
end)

for _, row in ipairs({ { "UnitName", "SecretWhenUnitNameIdentityRestricted" }, { "UnitFullName", "SecretWhenUnitNameIdentityRestricted" },
	{ "UnitNameUnmodified", "SecretWhenUnitNameIdentityRestricted" }, { "UnitGUID", "SecretWhenUnitIdentityRestricted" },
	{ "UnitClass", "SecretWhenUnitIdentityRestricted" } }) do
	C.documented("identity." .. row[1], PRED .. row[2], function()
		apply("raid-boss")
		assertSecret((_G[row[1]]("target")), "boss")
		assertNotSecret((_G[row[1]]("party1")), "group member")
		assertNotSecret((_G[row[1]]("player")), "player")
	end)
end

-- The documentation marks only some of the results as secret; the client makes all three secret.
C.documented("identity.unitclass-is-all-secret", "client:12.2.0.71601-probe3.json unit.target.UnitClass and unit.boss1.UnitClass in a dungeon", function()
	apply("party-dungeon", { combat = true })
	C.eq(UnitExists("target"), true, "the scenario has a target")
	local name, token, id = UnitClass("target")
	assertSecret(name, "class name")
	assertSecret(token, "class token")
	assertSecret(id, "class id")
end)

C.inferred("identity.open-world-is-public", PRED .. "SecretWhenUnitComparisonRestricted (restricted maps); wiki:Secret Values", function()
	apply("solo-idle")
	C.secure("A_Admin.SetTarget('Mecha Dummy', 90, 1, true)")
	assertNotSecret((UnitName("target")), "UnitName")
	assertNotSecret(UnitGUID("target"), "UnitGUID")
end)

-- Functions that say beforehand what the getters do.
C.documented("csecrets.consistent-with-getters", "doc:SecretPredicateAPIDocumentation.lua Should*", function()
	for _, scenario in ipairs({ "solo-idle", "combat", "raid-boss" }) do
		apply(scenario)
		for _, unit in ipairs({ "player", "target" }) do
			if UnitExists(unit) then
				local where = (" of %s in %s"):format(unit, scenario)
				C.eq(issecretvalue(UnitHealthMax(unit)), C_Secrets.ShouldUnitHealthMaxBeSecret(unit), "UnitHealthMax is secret" .. where)
				C.eq(issecretvalue(UnitGUID(unit)), C_Secrets.ShouldUnitIdentityBeSecret(unit), "UnitGUID is secret" .. where)
				C.eq(issecretvalue(UnitPower(unit)), C_Secrets.ShouldUnitPowerBeSecret(unit), "UnitPower is secret" .. where)
			end
		end
	end
end)

C.documented("csecrets.healthmax-predicate", PRED .. "SecretWhenUnitHealthMaxRestricted", function()
	apply("combat")
	C.eq(C_Secrets.ShouldUnitHealthMaxBeSecret("player"), false, "player")
	C.eq(C_Secrets.ShouldUnitHealthMaxBeSecret("target"), true, "enemy")
end)

C.documented("csecrets.identity-predicate", PRED .. "SecretWhenUnitIdentityRestricted", function()
	apply("raid-boss")
	C.eq(C_Secrets.ShouldUnitIdentityBeSecret("player"), false, "player")
	C.eq(C_Secrets.ShouldUnitIdentityBeSecret("party1"), false, "group member")
	C.eq(C_Secrets.ShouldUnitIdentityBeSecret("target"), true, "boss")
end)

-- Auras and cooldowns per restriction type -------------------------------------------------------

for _, kind in ipairs({ "Combat", "Encounter", "ChallengeMode", "PvPMatch" }) do
	C.documented("auras.secret-in." .. kind, PRED .. "SecretWhenAurasRestricted", function()
		C.withRestriction(kind, function()
			C.eq(C_Secrets.ShouldAurasBeSecret(), true, "ShouldAurasBeSecret")
		end)
	end)
	C.documented("cooldowns.secret-in." .. kind, PRED .. "SecretWhenCooldownsRestricted", function()
		C.withRestriction(kind, function()
			C.eq(C_Secrets.ShouldCooldownsBeSecret(), true, "ShouldCooldownsBeSecret")
		end)
	end)
end

C.documented("auras-and-cooldowns.public-on-map-only", PRED .. "SecretWhenAurasRestricted, SecretWhenCooldownsRestricted (Map is not listed)", function()
	C.withRestriction("Map", function()
		C.eq(C_Secrets.ShouldAurasBeSecret(), false, "ShouldAurasBeSecret")
		C.eq(C_Secrets.ShouldCooldownsBeSecret(), false, "ShouldCooldownsBeSecret")
	end)
end)

C.documented("auras.public-out-of-restrictions", PRED .. "SecretWhenUnitAuraRestricted", function()
	apply("solo-idle")
	withAura(function()
		local aura = C.allowed(function() return C_UnitAuras.GetAuraDataByIndex("player", 1, "HELPFUL") end, "aura access")
		assertNotSecret(aura.spellId, "spellId")
		assertNotSecret(aura.name, "name")
	end)
end)

for _, row in ipairs({ { "GetAuraDataByIndex", "player", 1, "HELPFUL" }, { "GetUnitAuras", "player", "HELPFUL" }, { "GetBuffDataByIndex", "player", 1 },
	{ "GetUnitAuraInstanceIDs", "player", "HELPFUL" } }) do
	C.documented("auras.access-refused." .. row[1], "doc:UnitAuraDocumentation.lua RequiresUnitAuraAccess; wiki:Secret Values#Preconditions (Error)", function()
		apply("combat")
		withAura(function()
			C.raises(function() C_UnitAuras[row[1]](unpack(row, 2, 4)) end, row[1])
			C.secure("local n, a, b, c = ...; assert(C_UnitAuras[n](a, b, c))", unpack(row, 1, 4))
		end)
	end)
end

C.documented("auras.byspellid-returns-nothing", "doc:UnitAuraDocumentation.lua GetPlayerAuraBySpellID RequiresNonSecretAura; wiki:Secret Values#Preconditions", function()
	withAura(function()
		C.eq(C_UnitAuras.GetPlayerAuraBySpellID(AURA) ~= nil, true, "found out of combat")
		Mecha.EnterCombat()
		C.eq(C.allowed(function() return C_UnitAuras.GetPlayerAuraBySpellID(AURA) end, "GetPlayerAuraBySpellID"), nil, "result in combat")
	end)
end)

C.documented("auras.unit-aura-payload", "doc:UnitAuraDocumentation.lua UNIT_AURA SecretWhenAurasRestricted", function()
	local frame, unit, info = CreateFrame("Frame"), nil, nil
	frame:RegisterEvent("UNIT_AURA")
	frame:SetScript("OnEvent", function(_, _, u, i) unit, info = u, i end)
	Mecha.EnterCombat()
	withAura(function() end)
	frame:UnregisterAllEvents()
	C.eq(info ~= nil, true, "UNIT_AURA was received")
	C.eq(issecretvalue(info) or issecrettable(info) or issecretvalue(info.isFullUpdate), true, "updateInfo is secret")
end)

C.documented("cooldowns.fields", "doc:SpellSharedDocumentation.lua SpellCooldownInfo NeverSecret; doc:SpellDocumentation.lua GetSpellCooldown", function()
	apply("solo-idle")
	assertNotSecret(C_Spell.GetSpellCooldown(SPELL).startTime, "startTime out of combat")
	apply("combat")
	local info = C_Spell.GetSpellCooldown(SPELL)
	assertNotSecret(info.isEnabled, "isEnabled")
	assertNotSecret(info.isActive, "isActive")
	assertNotSecret(info.isOnGCD, "isOnGCD")
	if C_Secrets.GetSpellCooldownSecrecy(SPELL) ~= Enum.SecrecyLevel.NeverSecret then
		assertSecret(info.startTime, "startTime in combat")
		assertSecret(info.duration, "duration in combat")
	end
end)

C.documented("cooldowns.secrecy-per-spell", "doc:SecretPredicateAPIDocumentation.lua ShouldSpellCooldownBeSecret, GetSpellCooldownSecrecy", function()
	apply("combat")
	C.eq(C_Secrets.ShouldSpellCooldownBeSecret(SPELL), C_Secrets.GetSpellCooldownSecrecy(SPELL) ~= Enum.SecrecyLevel.NeverSecret, "ShouldSpellCooldownBeSecret")
end)

C.documented("losscontrol.always-secret", PRED .. "SecretWhenLossOfControlRestricted", function()
	apply("solo-idle")
	C.secure([[A_Admin.AddLossOfControl("player", { locType = "STUN", spellID = 853, displayText = "Stunned", iconTexture = 135963,
		startTime = GetTime(), timeRemaining = 6, duration = 6, lockoutSchool = 0, priority = 5, displayType = 2, auraInstanceID = 1 })]])
	local ok, err = pcall(function()
		local data = C_LossOfControl.GetActiveLossOfControlData(1)
		C.eq(data ~= nil, true, "an active effect")
		C.eq(issecretvalue(data) or issecretvalue(data.locType), true, "locType is secret out of combat")
	end)
	C.secure("A_Admin.ClearLossOfControl('player')")
	if not ok then
		error(err, 0)
	end
end)

C.documented("compare.nameplate-vs-boss", "wiki:Secret Values#Preconditions RequiresComparableUnitTokens (names nameplate3 and boss1); doc:SecretPredicateAPIDocumentation.lua CanCompareUnitTokens", function()
	apply("raid-boss")
	C.eq(C_Secrets.CanCompareUnitTokens("nameplate3", "boss1"), false, "CanCompareUnitTokens(nameplate3, boss1)")
	C.eq(C_Secrets.CanCompareUnitTokens("player", "boss1"), true, "CanCompareUnitTokens(player, boss1)")
	C.eq(C_Secrets.CanCompareUnitTokens("target", "nameplate3"), true, "CanCompareUnitTokens(target, nameplate3)")
	C.eq(select("#", UnitIsUnit("nameplate3", "boss1")), 0, "number of returns of UnitIsUnit(nameplate3, boss1)")
end)

C.documented("compare.compound-token-is-secret", PRED .. "SecretWhenUnitComparisonRestricted (compound tokens, restricted maps)", function()
	apply("raid-boss")
	C.eq(C_Secrets.ShouldUnitComparisonBeSecret("player", "targettarget"), true, "on a restricted map")
	apply("solo-idle")
	C.eq(C_Secrets.ShouldUnitComparisonBeSecret("player", "targettarget"), false, "in the open world")
end)

C.documented("chat.lockdown", PRED .. "SecretInChatMessagingLockdown; doc:ChatInfoDocumentation.lua InChatMessagingLockdown", function()
	apply("solo-idle")
	C.eq(C_ChatInfo.InChatMessagingLockdown(), false, "open world")
	apply("raid-boss")
	C.eq((C_ChatInfo.InChatMessagingLockdown()), true, "raid encounter")
end)

-- Restriction state --------------------------------------------------------------------------------

C.documented("restriction.event-order", RA .. "ADDON_RESTRICTION_STATE_CHANGED; doc:RestrictedActionsConstantsDocumentation.lua Activating", function()
	local seen = {}
	local frame = CreateFrame("Frame")
	frame:RegisterEvent("ADDON_RESTRICTION_STATE_CHANGED")
	frame:SetScript("OnEvent", function(_, _, kind, state)
		if kind == Enum.AddOnRestrictionType.Combat then
			seen[#seen + 1] = state .. (C_RestrictedActions.IsAddOnRestrictionActive(kind) and "!" or "")
		end
	end)
	Mecha.EnterCombat()
	C.eq(seen[1], tostring(Enum.AddOnRestrictionState.Activating), "state sent before combat restrictions apply")
	C.eq(C_RestrictedActions.GetAddOnRestrictionState(Enum.AddOnRestrictionType.Combat), Enum.AddOnRestrictionState.Active, "state afterwards")
	seen = {}
	Mecha.LeaveCombat()
	frame:UnregisterAllEvents()
	C.eq(seen[#seen], tostring(Enum.AddOnRestrictionState.Inactive), "state sent after combat")
end)

C.documented("restriction.auras-usable-while-activating", "doc:RestrictedActionsConstantsDocumentation.lua Activating (not enforced until dispatch completes)", function()
	local frame, during = CreateFrame("Frame"), nil
	frame:RegisterEvent("ADDON_RESTRICTION_STATE_CHANGED")
	frame:SetScript("OnEvent", function(_, _, _, state)
		if state == Enum.AddOnRestrictionState.Activating then
			during = C_Secrets.ShouldAurasBeSecret()
		end
	end)
	Mecha.EnterCombat()
	frame:UnregisterAllEvents()
	C.eq(during, false, "ShouldAurasBeSecret while activating")
end)

C.documented("restriction.client-has-secrets", "doc:SecretPredicateAPIDocumentation.lua HasSecretRestrictions", function()
	C.eq(C_Secrets.HasSecretRestrictions(), true, "HasSecretRestrictions")
end)

C.done()
