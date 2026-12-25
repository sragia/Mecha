-- Nameplates: the frames that the client makes, what an addon may read and anchor, and the order of events.
-- Useful where a few enemies have nameplates; turning away from them and back adds to the order of events.
-- Read-only, nothing visible, no names of units.
local _, probe = ...
local ask, describe = probe.ask, probe.describe

local function nameOf(frame)
	if frame == nil then return "nil" end
	if issecretvalue(frame) then return "<secret>" end
	if frame == WorldFrame then return "WorldFrame" end
	if frame == UIParent then return "UIParent" end
	-- A forbidden frame already refuses to be asked for its methods.
	local ok, name = pcall(function() return frame:GetDebugName() end)
	return ok and describe(name) or "forbidden"
end

-- All results of a call, in brackets, or its error.
local function listed(ok, ...)
	local parts = {}
	for i = 1, select("#", ...) do parts[i] = describe((select(i, ...))) end
	return (ok and "(" or "ERROR (") .. table.concat(parts, " ") .. ")"
end
local function got(call, ...) return listed(pcall(call, ...)) end

-- From loading on: the events, and what is already true when an addon gets them.
local log, watcher = {}, CreateFrame("Frame")
local function note(text) if #log < 60 then log[#log + 1] = ("%.3f %s"):format(GetTime() % 1000, text) end end
local EVENTS = { "PLAYER_ENTERING_WORLD", "NAME_PLATE_CREATED", "NAME_PLATE_UNIT_ADDED", "NAME_PLATE_UNIT_REMOVED", "NAME_PLATE_UNIT_BEHIND_CAMERA_CHANGED",
	"FORBIDDEN_NAME_PLATE_CREATED", "FORBIDDEN_NAME_PLATE_UNIT_ADDED", "FORBIDDEN_NAME_PLATE_UNIT_REMOVED" }
local registered = {}
for _, event in ipairs(EVENTS) do registered[#registered + 1] = event .. got(watcher.RegisterEvent, watcher, event) end
watcher:SetScript("OnEvent", function(_, event, value, ...)
	local short = event:gsub("NAME_PLATE_", "")
	if event == "NAME_PLATE_CREATED" then
		note(("%s %s shown%s size%s parent %s points%s driver %s"):format(short, nameOf(value), got(value.IsShown, value), got(value.GetSize, value),
			nameOf(value:GetParent()), got(value.GetNumPoints, value), tostring(value.driverFrame ~= nil)))
	elseif event == "NAME_PLATE_UNIT_ADDED" or event == "NAME_PLATE_UNIT_REMOVED" then
		local plate = C_NamePlate.GetNamePlateForUnit(value)
		note(("%s %s exists%s %s"):format(short, describe(value), got(UnitExists, value), plate and ("%s shown%s size%s UnitFrame %s unit %s"):format(
			nameOf(plate), got(plate.IsShown, plate), got(plate.GetSize, plate), tostring(plate.UnitFrame ~= nil), describe(plate.unitToken)) or "no frame"))
	else
		note(("%s %s%s"):format(short, type(value) == "table" and nameOf(value) or describe(value), got(function(...) return ... end, ...)))
	end
end)

-- Which tokens of a unit get its events, in which order a cast ends, and whether the mouse also reports that it left a unit.
local heard, count, listener = {}, {}, CreateFrame("Frame")
for _, event in ipairs({ "UPDATE_MOUSEOVER_UNIT", "UNIT_HEALTH", "UNIT_TARGET", "UNIT_SPELLCAST_START", "UNIT_SPELLCAST_STOP", "UNIT_SPELLCAST_SUCCEEDED",
	"UNIT_SPELLCAST_INTERRUPTED", "UNIT_SPELLCAST_CHANNEL_START", "UNIT_SPELLCAST_CHANNEL_STOP" }) do
	listener:RegisterEvent(event)
end
listener:SetScript("OnEvent", function(_, event, unit)
	local mouse = event == "UPDATE_MOUSEOVER_UNIT"
	if not mouse and (issecretvalue(unit) or unit ~= "target" and unit ~= "focus" and not unit:find("^nameplate") and not unit:find("^boss")) then return end
	count[event] = (count[event] or 0) + 1
	if count[event] > 12 then return end
	heard[#heard + 1] = ("%.3f %s %s"):format(GetTime() % 1000, event, mouse and "exists" .. got(UnitExists, "mouseover") or unit)
end)

local function points(region)
	local out = {}
	for i = 1, region:GetNumPoints() do
		local point, target, relative, x, y = region:GetPoint(i)
		out[#out + 1] = ("%s %s %s %s %s"):format(describe(point), nameOf(target), describe(relative), describe(x), describe(y))
	end
	return region:GetNumPoints(), table.concat(out, "; ")
end

local function keys(frame)
	local out = {}
	for key, value in pairs(frame) do if type(key) == "string" then out[#out + 1] = key .. "=" .. type(value) end end
	table.sort(out)
	return table.concat(out, " ")
end

local function look(prefix, plate, unit)
	ask(prefix .. "frame", function() return plate:GetName(), plate:GetObjectType(), nameOf(plate:GetParent()), plate:IsForbidden(), plate:IsProtected() end)
	ask(prefix .. "state", function() return plate:IsShown(), plate:IsVisible(), plate:GetAlpha(), plate:GetScale(), plate:GetEffectiveScale(), plate:IsIgnoringParentScale() end)
	ask(prefix .. "layer", function() return plate:GetFrameStrata(), plate:GetFrameLevel(), plate:HasFixedFrameStrata(), plate:HasFixedFrameLevel(), plate:IsToplevel() end)
	ask(prefix .. "mouse", function() return plate:IsMouseEnabled(), plate:IsMouseClickEnabled(), plate:IsMouseMotionEnabled(), plate:IsClampedToScreen() end)
	ask(prefix .. "size", function() return plate:GetSize() end)
	ask(prefix .. "rect", function() return plate:GetRect() end)
	ask(prefix .. "points", points, plate)
	ask(prefix .. "keys", keys, plate)
	ask(prefix .. "unit", function() return unit, plate.unitToken, plate.namePlateUnitToken end)
	ask(prefix .. "hit-test", function() return plate:CanChangeHitTestPoints(), #plate:GetHitTestPoints() end)
	-- An addon's own frame on it and in it. Both stay without a picture.
	ask(prefix .. "anchored", function()
		local f = CreateFrame("Frame", nil, UIParent); f:SetSize(5, 5); f:SetPoint("CENTER", plate)
		local placed, x = f:IsRectValid(), f:GetCenter()
		f:Hide()
		return placed, x
	end)
	ask(prefix .. "child", function()
		local f = CreateFrame("Frame", nil, plate); f:SetSize(5, 5); f:SetPoint("CENTER")
		local layer, level, scale, visible = f:GetFrameStrata(), f:GetFrameLevel(), f:GetEffectiveScale(), f:IsVisible()
		f:Hide(); f:SetParent(probe.holder)
		return layer, level, scale, visible
	end)
	local frame = plate.UnitFrame
	if not frame then return end
	ask(prefix .. "UnitFrame.frame", function() return frame:GetName(), frame:GetObjectType(), frame:IsForbidden(), frame:IsProtected(), frame:GetFrameStrata(), frame:GetFrameLevel() end)
	ask(prefix .. "UnitFrame.size", function() return frame:GetSize() end)
	ask(prefix .. "UnitFrame.state", function() return frame:GetAlpha(), frame:GetScale(), frame:GetEffectiveScale(), frame:IsMouseEnabled() end)
	ask(prefix .. "UnitFrame.points", points, frame)
	ask(prefix .. "UnitFrame.keys", keys, frame)
	local bar = frame.healthBar or frame.HealthBarsContainer and frame.HealthBarsContainer.healthBar
	if bar then
		ask(prefix .. "health.size", function() return bar:GetSize() end)
		ask(prefix .. "health.points", points, bar)
		ask(prefix .. "health.value", function() return bar:GetValue(), bar:GetMinMaxValues() end)
		ask(prefix .. "health.fill", function() return bar:GetStatusBarTexture():GetSize() end)
		ask(prefix .. "health.color", function() return bar:GetStatusBarColor() end)
	end
	-- Only whether the name can be read, not the name.
	if frame.name then ask(prefix .. "name", function() local text = frame.name:GetText(); return issecretvalue(text), type(text), frame.name:IsShown(), frame.name:GetWidth() end) end
end

function probe.parts.nameplates()
	ask("nameplate.events", function() return table.concat(log, "; ") end)
	ask("nameplate.registered", function() return table.concat(registered, "; ") end)
	ask("nameplate.unit-events", function() return table.concat(heard, "; ") end)
	ask("nameplate.boss-tokens", function()
		local out = {}
		for name, value in pairs(Enum.UnitTokenType or {}) do if name:find("^Boss") then out[#out + 1] = name .. "=" .. tostring(value) end end
		table.sort(out)
		local legacy, default = C_CVar.GetCVarInfo("useLegacyBossFrames")
		return GetNumBossTokens(), type(Enum.UnitTokenType), table.concat(out, " "), legacy, default
	end)
	ask("nameplate.size", C_NamePlate.GetNamePlateSize)
	ask("nameplate.methods", function()
		local plate = C_NamePlate.GetNamePlates()[1]
		if not plate then return "no nameplate" end
		local plain, out = getmetatable(probe.holder).__index, {}
		for name in pairs(getmetatable(plate).__index) do if plain[name] == nil then out[#out + 1] = name end end
		table.sort(out)
		return table.concat(out, " ")
	end)
	-- Which token has which frame, and what the client changes on the one that is the target.
	ask("nameplate.tokens", function()
		local out = {}
		for i = 1, 40 do
			local unit = "nameplate" .. i
			local plate = C_NamePlate.GetNamePlateForUnit(unit)
			if plate then
				out[#out + 1] = ("%d %s target%s attack%s alpha%s scale%s level%s"):format(i, nameOf(plate), got(UnitIsUnit, unit, "target"), got(UnitCanAttack, "player", unit),
					got(plate.GetAlpha, plate), got(plate.GetScale, plate), got(plate.GetFrameLevel, plate))
			end
		end
		return #C_NamePlate.GetNamePlates(), #out, table.concat(out, "; ")
	end)
	local shown = 0
	for i = 1, 40 do
		local unit = "nameplate" .. i
		local plate = shown < 2 and C_NamePlate.GetNamePlateForUnit(unit)
		if plate then
			shown = shown + 1
			look(("nameplate.%d."):format(shown), plate, unit)
		end
	end
	ask("nameplate.target.frame", function() local plate = C_NamePlate.GetNamePlateForUnit("target"); return plate ~= nil, nameOf(plate) end)
	ask("nameplate.player.frame", function() return C_NamePlate.GetNamePlateForUnit("player") ~= nil end)
end

-- The settings of nameplates and their defaults.
function probe.once.nameplates()
	for _, command in ipairs(ConsoleGetAllCommands()) do
		local name = command.command
		if name:lower():find("^nameplate") or name:find("^SoftTarget") then ask("nameplate.cvar." .. name, function() return C_CVar.GetCVar(name), C_CVar.GetCVarDefault(name) end) end
	end
	-- Where it is in ten frames: whole pixels or not? Move the camera a little meanwhile.
	local plate = C_NamePlate.GetNamePlates()[1]
	if not plate then return end
	local resume, list, updater = probe.remember(), {}, CreateFrame("Frame")
	updater:SetScript("OnUpdate", function(self)
		list[#list + 1] = got(plate.GetCenter, plate)
		if #list < 10 then return end
		self:SetScript("OnUpdate", nil)
		resume()
		ask("nameplate.moves", function() return plate:GetEffectiveScale(), table.concat(list, "; ") end)
	end)
end
