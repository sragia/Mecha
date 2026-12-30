-- What an addon reads from a nameplate.
local C = MechaConformance
local PROBE = "client:12.2.0.71601-probe9.json "

-- Plates for this many enemies, also out of combat.
local function plates(count)
	SetCVar("nameplateShowAll", 1)
	Mecha.SetEnemies(count)
	Mecha.AdvanceTime(0.1)
	return C_NamePlate.GetNamePlates()
end

C.documented("nameplate.shown-when-created", PROBE .. "nameplate.events", function()
	local seen
	local watcher = CreateFrame("Frame")
	watcher:RegisterEvent("NAME_PLATE_CREATED")
	watcher:SetScript("OnEvent", function(_, _, plate)
		seen = seen or { plate:IsShown(), plate:GetNumPoints(), plate:GetWidth(), plate:GetParent() == WorldFrame }
	end)
	plates(1)
	watcher:UnregisterAllEvents()
	C.eq(seen[1], true, "IsShown")
	C.eq(seen[2], 0, "GetNumPoints")
	C.eq(seen[3], 0, "GetWidth")
	C.eq(seen[4], true, "parent is WorldFrame")
end)

C.documented("nameplate.type-and-protection", PROBE .. "nameplate.1.frame, nameplate.1.UnitFrame.frame", function()
	local plate = plates(1)[1]
	C.eq(plate:GetObjectType(), "NamePlate", "GetObjectType")
	local protected, explicit = plate:IsProtected()
	C.eq(protected, true, "IsProtected")
	C.eq(explicit, true, "explicitly")
	C.eq(plate.UnitFrame:IsProtected(), false, "UnitFrame")
end)

C.documented("nameplate.levels", PROBE .. "nameplate.tokens, nameplate.1.layer, nameplate.1.child, nameplate.1.UnitFrame.frame", function()
	local list = plates(3)
	local levels, child = {}, nil
	for i, plate in ipairs(list) do
		levels[i] = plate:GetFrameLevel()
		C.eq(plate:GetFrameStrata(), "WORLD", "strata of a plate")
		C.eq(plate.UnitFrame:GetFrameStrata(), "MEDIUM", "strata of UnitFrame")
		C.eq(plate.UnitFrame:GetFrameLevel(), 2, "level of UnitFrame")
		child = CreateFrame("Frame", nil, plate)
		C.eq(child:GetFrameStrata(), "MEDIUM", "strata of an addon's child")
		C.eq(child:GetFrameLevel(), levels[i] + 1, "level of an addon's child")
	end
	table.sort(levels)
	C.eq(table.concat(levels, " "), "100 101 102", "levels of the plates")
end)

C.documented("nameplate.secret-health", PROBE .. "nameplate.1.health.value, nameplate.1.health.fill", function()
	local bar = plates(1)[1].UnitFrame.HealthBarsContainer.healthBar
	local least, most = bar:GetMinMaxValues()
	local width, height = bar:GetStatusBarTexture():GetSize()
	for name, value in pairs({ value = bar:GetValue(), least = least, most = most, width = width, height = height }) do
		C.eq(issecretvalue(value), true, name)
	end
	C.eq(issecretvalue(bar:GetWidth()), false, "the bar itself")
end)

C.documented("nameplate.hit-test-refused", PROBE .. "nameplate.1.hit-test", function()
	local plate = plates(1)[1]
	local ok, message = pcall(plate.GetHitTestPoints, plate)
	C.eq(ok, false, "GetHitTestPoints")
	C.eq(message, plate:GetName() .. ":GetHitTestPoints(): Action[FrameMeasurement] failed because[Can't measure restricted regions]:"
		.. " attempted from: Frame:GetHitTestPoints().\nLua Taint: MechaConformance", "the error")
end)

C.documented("nameplate.frame-freed-last-is-used-first", PROBE .. "nameplate.events", function()
	local last
	local watcher = CreateFrame("Frame")
	watcher:RegisterEvent("NAME_PLATE_UNIT_REMOVED")
	watcher:SetScript("OnEvent", function(_, _, unit) last = C_NamePlate.GetNamePlateForUnit(unit) end)
	plates(3)
	plates(0)
	watcher:UnregisterAllEvents()
	C.eq(plates(1)[1], last, "the frame that left last")
end)

C.documented("nameplate.cvars", PROBE .. "nameplate.cvar.*", function()
	C.eq(GetCVarDefault("nameplateEnemyNpcAuraDisplay"), "\002G", "nameplateEnemyNpcAuraDisplay")
	C.eq(GetCVarDefault("nameplateEnemyPlayerAuraDisplay"), "\002G", "nameplateEnemyPlayerAuraDisplay")
	C.eq(GetCVar("nameplateMotionSpeed"), "0.025000", "nameplateMotionSpeed")
	C.eq(GetCVar("nameplateTopInset"), "0.080000", "nameplateTopInset")
	C.eq(GetCVar("SoftTargetReticleColor"), "ffffffff", "SoftTargetReticleColor")
end)

C.done()
