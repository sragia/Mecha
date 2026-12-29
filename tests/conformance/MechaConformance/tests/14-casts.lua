local C = MechaConformance
local EVENTS = "doc:UnitDocumentation.lua "
local BUTTON = "lua:Blizzard_ActionBar/Shared/ActionButton.lua "

-- The first spell on the main action bar that fits: { id, slot, name }.
local function spellOnBar(what, fits)
	for slot = 1, 12 do
		local kind, id = GetActionInfo(slot)
		if kind == "spell" and fits(id) then
			return { id = id, slot = slot }
		end
	end
	error("precondition: no spell with " .. what .. " on the action bar", 0)
end

local function charges(id)
	local info = C_Spell.GetSpellCharges(id)
	return info and info.maxCharges or 1
end

local function isInstant(id)
	return C_Spell.GetSpellInfo(id).castTime == 0
end

local function withCooldown()
	return spellOnBar("a long cooldown", function(id)
		return isInstant(id) and charges(id) == 1 and (GetSpellBaseCooldown(id) or 0) > 5000
	end)
end

local function withCharges()
	return spellOnBar("two charges", function(id)
		return isInstant(id) and charges(id) == 2
	end)
end

-- An enemy as the target, but nobody in combat with the player: so nothing is secret.
local function target()
	local unit = Mecha.AddUnit({ name = "Cast Target" })
	C.secure("A_Admin.TargetWorldUnit(...)", unit)
end

local cast = Mecha.Cast

-- The events of the player's casts while fn runs, as "EVENT" in order, and the payload by event.
local function casting(fn)
	local order, payload, frame = {}, {}, CreateFrame("Frame")
	for _, event in ipairs({ "SENT", "START", "STOP", "SUCCEEDED", "FAILED", "CHANNEL_START", "CHANNEL_STOP" }) do
		frame:RegisterUnitEvent("UNIT_SPELLCAST_" .. event, "player")
	end
	for _, event in ipairs({ "SPELL_UPDATE_COOLDOWN", "ACTIONBAR_UPDATE_COOLDOWN", "SPELL_UPDATE_CHARGES", "UI_ERROR_MESSAGE" }) do
		frame:RegisterEvent(event)
	end
	frame:SetScript("OnEvent", function(_, event, ...)
		order[#order + 1] = event:gsub("UNIT_SPELLCAST_", "")
		payload[event] = { ... }
	end)
	fn()
	frame:UnregisterAllEvents()
	return table.concat(order, " "), payload
end

C.inferred("casts.instant", "wiki:UNIT_SPELLCAST_SUCCEEDED", function()
	target()
	local spell = withCooldown()
	local order, payload = casting(function()
		cast(spell.id)
	end)
	C.eq(order, "SENT SUCCEEDED ACTIONBAR_UPDATE_COOLDOWN SPELL_UPDATE_COOLDOWN", "events")
	local unit, name, guid, id = unpack(payload.UNIT_SPELLCAST_SENT)
	C.eq(unit, "player", "unit")
	C.eq(type(name), "string", "type of the target")
	C.eq(id, spell.id, "spell")
	C.eq(payload.UNIT_SPELLCAST_SUCCEEDED[2], guid, "both events name the same cast")
	C.eq(payload.UNIT_SPELLCAST_SUCCEEDED[3], spell.id, "spell")
end)

C.documented("casts.cooldown", "doc:SpellDocumentation.lua GetSpellCooldown", function()
	target()
	local spell = withCooldown()
	cast(spell.id)
	local info = C_Spell.GetSpellCooldown(spell.id)
	C.eq(info.startTime, GetTime(), "start")
	C.eq(info.duration > 1.5, true, "longer than the global cooldown")
	Mecha.AdvanceTime(info.duration + 0.1)
	C.eq(C_Spell.GetSpellCooldown(spell.id).duration, 0, "duration after the cooldown")
end)

C.inferred("casts.not-ready", EVENTS .. "UNIT_SPELLCAST_FAILED", function()
	target()
	local spell = withCooldown()
	cast(spell.id)
	Mecha.AdvanceTime(2)
	local before = C_Spell.GetSpellCooldown(spell.id).startTime
	local order, payload = casting(function()
		cast(spell.id)
	end)
	C.eq(order, "FAILED UI_ERROR_MESSAGE", "events")
	C.eq(payload.UI_ERROR_MESSAGE[2], ERR_SPELL_COOLDOWN, "red text")
	C.eq(C_Spell.GetSpellCooldown(spell.id).startTime, before, "the cooldown goes on")
end)

C.inferred("casts.global-cooldown", "wiki:API_C_Spell.GetSpellCooldown", function()
	target()
	local first, second = withCooldown(), withCharges()
	cast(first.id)
	local info = C_Spell.GetSpellCooldown(second.id)
	C.eq(info.duration > 0 and info.duration <= 1.5, true, "the other spell waits for the global cooldown")
	C.eq(info.isOnGCD, true, "isOnGCD")
	C.eq(casting(function()
		cast(second.id)
	end), "FAILED UI_ERROR_MESSAGE", "a cast during the global cooldown")
	Mecha.AdvanceTime(1.6)
	C.eq(casting(function()
		cast(second.id)
	end):find("SUCCEEDED") ~= nil, true, "a cast after it")
end)

C.documented("casts.charges", "doc:SpellDocumentation.lua GetSpellCharges", function()
	target()
	local spell = withCharges()
	local order = casting(function()
		cast(spell.id)
	end)
	C.eq(order, "SENT SUCCEEDED ACTIONBAR_UPDATE_COOLDOWN SPELL_UPDATE_CHARGES SPELL_UPDATE_COOLDOWN", "events")
	local info = C_Spell.GetSpellCharges(spell.id)
	C.eq(info.currentCharges, 1, "charges after a cast")
	C.eq(info.cooldownStartTime, GetTime(), "start of the recharge")
	Mecha.AdvanceTime(1.6)
	C.eq(C_Spell.GetSpellCooldown(spell.id).duration, 0, "no cooldown while a charge is left")
	cast(spell.id)
	info = C_Spell.GetSpellCharges(spell.id)
	C.eq(info.currentCharges, 0, "charges after two casts")
	local cooldown = C_Spell.GetSpellCooldown(spell.id)
	C.eq(cooldown.startTime, info.cooldownStartTime, "without a charge the recharge is the cooldown")
	order = casting(function()
		Mecha.AdvanceTime(info.cooldownStartTime + info.cooldownDuration - GetTime() + 0.1)
	end)
	C.eq(order, "ACTIONBAR_UPDATE_COOLDOWN SPELL_UPDATE_CHARGES SPELL_UPDATE_COOLDOWN", "events of the recharge")
	C.eq(C_Spell.GetSpellCharges(spell.id).currentCharges, 1, "charges after the recharge")
end)

C.inferred("casts.action-button", BUTTON .. "ActionButton_UpdateCooldown", function()
	target()
	local spell = withCooldown()
	local button = _G["ActionButton" .. spell.slot]
	C.eq(button.cooldown:IsShown(), false, "cooldown before the cast")
	cast(spell.id)
	Mecha.AdvanceTime(0.1)
	C.eq(button.cooldown:IsShown(), true, "cooldown after the cast")
	C.secure("A_Admin.ClearSpellCooldowns()")
	Mecha.AdvanceTime(0.1)
	C.eq(button.cooldown:IsShown(), false, "cooldown when all are cleared")
end)

C.documented("casts.by-key", BUTTON .. "ActionButtonDown", function()
	target()
	local spell = withCooldown()
	local order = casting(function()
		Mecha.PressKey(GetBindingKey("ACTIONBUTTON" .. spell.slot))
	end)
	C.eq(order, "SENT SUCCEEDED ACTIONBAR_UPDATE_COOLDOWN SPELL_UPDATE_COOLDOWN", "events")
	C.eq(C_Spell.GetSpellCooldown(spell.id).duration > 1.5, true, "cooldown")
end)

C.documented("casts.set-cooldown", "doc:SpellDocumentation.lua GetSpellCooldown", function()
	local spell = withCooldown()
	C.eq(casting(function()
		Mecha.SetCooldown(spell.id, 20)
	end), "ACTIONBAR_UPDATE_COOLDOWN SPELL_UPDATE_COOLDOWN", "events")
	C.eq(C_Spell.GetSpellCooldown(spell.id).duration, 20, "duration")
	Mecha.SetCooldown(spell.id, 0)
	C.eq(C_Spell.GetSpellCooldown(spell.id).duration, 0, "duration after the end")
end)

C.inferred("casts.with-a-cast-bar", EVENTS .. "UNIT_SPELLCAST_START", function()
	local id
	for index = 1, 200 do
		local info = C_SpellBook.GetSpellBookItemInfo(index, Enum.SpellBookSpellBank.Player)
		local spell = info and info.spellID and not info.isPassive and C_Spell.GetSpellInfo(info.spellID)
		if spell and spell.castTime > 0 and C_Spell.IsSpellHelpful(info.spellID) then
			id = info.spellID
			break
		end
	end
	C.eq(id ~= nil, true, "precondition: a helpful spell with a cast time")
	local order = casting(function()
		cast(id)
	end)
	C.eq(order, "SENT START ACTIONBAR_UPDATE_COOLDOWN SPELL_UPDATE_COOLDOWN", "events of the start")
	C.eq(select(9, UnitCastingInfo("player")), id, "UnitCastingInfo")
	order = casting(function()
		Mecha.AdvanceTime(C_Spell.GetSpellInfo(id).castTime / 1000 + 0.1)
	end)
	C.eq(order:find("^STOP SUCCEEDED") ~= nil, true, "events of the end: " .. order)
	C.eq(UnitCastingInfo("player"), nil, "UnitCastingInfo after the cast")
end)

C.inferred("casts.channel", EVENTS .. "UNIT_SPELLCAST_CHANNEL_START", function()
	local mindFlay = 15407
	-- A paladin has no Mind Flay, and CastSpellByID casts only a spell of the book (clean room answers 287, 300, 303).
	C.secure("A_Admin.LearnSpell(...)", mindFlay)
	target()
	local order = casting(function()
		cast(mindFlay)
	end)
	C.eq(order:find("^SENT CHANNEL_START SUCCEEDED") ~= nil, true, "events of the start: " .. order)
	local name, _, _, startTime, endTime, _, _, id = UnitChannelInfo("player")
	C.eq(name, "Mind Flay", "UnitChannelInfo")
	C.eq(id, mindFlay, "spell")
	C.eq(endTime - startTime, 4500, "length")
	C.eq(casting(function()
		Mecha.AdvanceTime(4.6)
	end), "CHANNEL_STOP", "events of the end")
	C.eq(UnitChannelInfo("player"), nil, "UnitChannelInfo after the channel")
end)

-- The example paladin: Judgment generates Holy Power, Shield of the Righteous costs three.
local JUDGMENT, SHIELD = 275779, 53600
local HOLY_POWER = Enum.PowerType.HolyPower

C.inferred("casts.power", "doc:UnitDocumentation.lua UNIT_POWER_UPDATE", function()
	target()
	C.secure("A_Admin.SetPlayerPower(0, 5, 9)")
	Mecha.AdvanceTime(0.1)
	local heard, frame = {}, CreateFrame("Frame")
	frame:RegisterUnitEvent("UNIT_POWER_UPDATE", "player")
	frame:RegisterUnitEvent("UNIT_POWER_FREQUENT", "player")
	frame:SetScript("OnEvent", function(_, event, _, power)
		-- Judgment costs mana, which comes back by itself.
		if power == "HOLY_POWER" then
			heard[#heard + 1] = event
		end
	end)
	cast(JUDGMENT)
	C.eq(UnitPower("player", HOLY_POWER), 1, "Holy Power after Judgment")
	C.eq(table.concat(heard, ", "), "UNIT_POWER_FREQUENT, UNIT_POWER_UPDATE", "events of Holy Power")
	Mecha.AdvanceTime(1.6)
	cast(SHIELD)
	C.eq(UnitPower("player", HOLY_POWER), 0, "Mecha.Cast gives the missing power, and the cast takes it")
	frame:UnregisterAllEvents()
end)

C.inferred("casts.without-the-power", BUTTON .. "ACTION_USABLE_CHANGED", function()
	target()
	C.secure("A_Admin.SetPlayerPower(0, 5, 9)")
	Mecha.AdvanceTime(0.1)
	local shield = spellOnBar("a cost in Holy Power", function(id)
		return id == SHIELD
	end)
	local usable, noPower = C_ActionBar.IsUsableAction(shield.slot)
	C.eq(usable, false, "usable without power")
	C.eq(noPower, true, "the power is what is missing")
	local order, payload = casting(function()
		Mecha.PressKey(GetBindingKey("ACTIONBUTTON" .. shield.slot))
	end)
	C.eq(order, "FAILED UI_ERROR_MESSAGE", "events")
	C.eq(payload.UI_ERROR_MESSAGE[2], ERR_OUT_OF_HOLY_POWER, "red text")

	local changes
	local frame = CreateFrame("Frame")
	frame:RegisterEvent("ACTION_USABLE_CHANGED")
	frame:SetScript("OnEvent", function(_, _, list)
		changes = list
	end)
	C.secure("A_Admin.SetPlayerPower(3, 5, 9)")
	Mecha.AdvanceTime(0.1)
	frame:UnregisterAllEvents()
	local told
	for _, change in ipairs(changes or {}) do
		told = change.slot == shield.slot and change or told
	end
	C.eq(told and told.usable, true, "the button is told that the spell is usable")
	C.eq((C_ActionBar.IsUsableAction(shield.slot)), true, "usable with power")
end)

C.done()
