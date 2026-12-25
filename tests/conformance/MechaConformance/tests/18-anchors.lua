local C = MechaConformance
local SET_POINT = "wiki:API_ScriptRegionResizing_SetPoint"

local function frame(name, parent)
	local new = CreateFrame("Frame", name, parent or UIParent)
	new:SetSize(100, 50)
	return new
end

-- A window that a player dragged: it hangs on the screen itself.
local function draggedWindow(name)
	local window = frame(name)
	window:SetPoint("CENTER", 30, 40)
	window:SetMovable(true)
	window:StartMoving()
	window:StopMovingOrSizing()
	return window
end

-- The error of a call without the file and the line at its start.
local function errorOf(fn)
	return (C.raises(fn):gsub("^[^\n:]+:%d+: ", ""))
end

local function connects(label, fn)
	C.eq(errorOf(fn), ("Action[SetPoint] failed because[SetPoint would result in anchor family connection]: attempted from: %s."):format(label), label)
end

-- ── Targets ────────────────────────────────────────────────────────────────

C.documented("anchors.nil-is-the-screen", SET_POINT .. " relativeTo; client:comment in Blizzard_CatalogShop.lua", function()
	local parent = frame("MechaConfParent")
	parent:SetPoint("CENTER")
	local child = frame(nil, parent)
	child:SetPoint("CENTER")
	C.eq(select(2, child:GetPoint()), parent, "left out: the parent")
	child:SetPoint("CENTER", 3, 4)
	C.eq(select(2, child:GetPoint()), parent, "only offsets: the parent")
	child:ClearAllPoints()
	child:SetPoint("CENTER", nil, "CENTER", 0, 20)
	C.eq(select(2, child:GetPoint()), nil, "an explicit nil: the screen")
	C.eq(select(5, child:GetPoint()), 20, "the offset")
	child:SetAllPoints()
	C.eq(select(2, child:GetPoint()), parent, "SetAllPoints()")
	child:SetAllPoints(nil)
	C.eq(select(2, child:GetPoint()), nil, "SetAllPoints(nil)")
end)

C.documented("anchors.both-offsets", SET_POINT .. " offsetX: requires offsetY to be specified", function()
	local region = frame()
	region:SetPoint("CENTER", UIParent, "TOP", 7, 8)
	C.eq(select(4, region:GetPoint()), 7, "both")
	region:SetPoint("CENTER", UIParent, "TOP", 7)
	C.eq(select(4, region:GetPoint()), 0, "only one")
end)

-- ── Families ───────────────────────────────────────────────────────────────

C.documented("anchors.one-family", SET_POINT .. "#Anchor families; client:about sixty error reports up to December 2026", function()
	local window = draggedWindow("MechaConfDragged")
	local inside = frame("MechaConfInside", window)
	inside:SetPoint("TOPLEFT", window)
	connects("MechaConfInside:SetPoint", function() inside:SetPoint("BOTTOMRIGHT", UIParent) end)
	C.eq(inside:GetNumPoints(), 1, "nothing was set")
	inside:SetAllPoints(UIParent)
	C.eq(select(2, inside:GetPoint(2)), UIParent, "SetAllPoints replaces the other points")

	local outside = frame()
	outside:SetPoint("LEFT", UIParent)
	connects("Frame:SetPoint", function() outside:SetPoint("RIGHT", window) end)
	outside:SetPoint("LEFT", window)
	C.eq(select(2, outside:GetPoint()), window, "the same point is replaced")
end)

C.documented("anchors.family-of-a-frame-without-points", SET_POINT .. "#Anchor families", function()
	local window = draggedWindow("MechaConfDragged2")
	local loose, holder = frame("MechaConfLoose"), frame()
	holder:SetPoint("TOP", loose)
	holder:SetPoint("BOTTOM", UIParent)
	connects("MechaConfLoose:SetPoint", function() loose:SetPoint("TOP", window) end)
	connects("MechaConfLoose:SetAllPoints", function() loose:SetAllPoints(window) end)
	connects("MechaConfLoose:SetPoint", function() loose:SetPoint("TOP", nil, "TOP") end)
	connects("MechaConfLoose:SetPoint", function() loose:SetPoint("TOP", WorldFrame) end)
	loose:SetPoint("TOP", UIParent)
	C.eq(loose:GetNumPoints(), 1, "the same family")
end)

-- ── Windows that move ──────────────────────────────────────────────────────

C.documented("anchors.after-a-drag", "wiki:API_Frame_StopMovingOrSizing", function()
	local window = frame()
	window:SetPoint("BOTTOMRIGHT", UIParent, "BOTTOMRIGHT", -20, 30)
	window:SetMovable(true)
	local left, bottom = window:GetLeft(), window:GetBottom()
	window:StartMoving()
	window:StopMovingOrSizing()
	local point, target, relativePoint, x, y = window:GetPoint()
	C.eq(window:GetNumPoints(), 1, "one point")
	C.eq(point .. " " .. relativePoint, "BOTTOMRIGHT BOTTOMRIGHT", "the nearest one")
	C.eq(target, nil, "at the screen")
	C.eq(("%.2f %.2f"):format(x, y), "-20.00 30.00", "its offsets")
	C.eq(("%.2f %.2f"):format(window:GetLeft() - left, window:GetBottom() - bottom), "0.00 0.00", "it stays where it is")
end)

-- ── Nameplates ─────────────────────────────────────────────────────────────

local function nameplate()
	Mecha.SetEnemies(1)
	SetCVar("nameplateShowAll", 1)
	Mecha.AdvanceTime(1)
	return C_NamePlate.GetNamePlateForUnit("nameplate1")
end

C.documented("nameplates.nobody-measures-what-hangs-on-them", "wiki:API_ScriptRegion_IsAnchoringRestricted; client:error reports of 2026", function()
	local plate = nameplate()
	local bar = CreateFrame("StatusBar", nil, plate)
	bar:SetSize(80, 10)
	bar:SetPoint("TOP", plate, "BOTTOM")
	local free = frame("MechaConfAtBar")
	C.eq(free:IsAnchoringRestricted(), false, "a frame without points")
	free:SetPoint("TOP", bar, "BOTTOM")
	C.eq(plate:IsAnchoringRestricted(), true, "the nameplate")
	C.eq(bar:IsAnchoringRestricted(), true, "a bar on it")
	C.eq(free:IsAnchoringRestricted(), true, "a frame at the bar")
	local text = "%s(): Action[FrameMeasurement] failed because[Can't measure restricted regions]: attempted from: %s().\nLua Taint: MechaConformance"
	for _, method in ipairs({ "GetPoint", "GetRect", "GetScaledRect", "GetLeft", "GetTop", "GetCenter", "IsMouseOver" }) do
		local label = "StatusBar:" .. method
		C.eq(errorOf(function() return bar[method](bar) end), text:format(label, label), label)
		label = "MechaConfAtBar:" .. method
		C.eq(errorOf(function() return free[method](free) end), text:format(label, label), label)
	end
	C.eq(bar:GetWidth() + bar:GetHeight(), 90, "the size is free")
	C.eq(bar:GetNumPoints(), 1, "and the number of points")
	free:ClearAllPoints()
	free:SetPoint("CENTER")
	C.eq(free:IsAnchoringRestricted(), false, "away from the nameplate")
	C.eq(free:GetLeft() ~= nil, true, "and measured")
end)

C.documented("nameplates.are-a-family", SET_POINT .. "#Anchor families", function()
	local plate = nameplate()
	local icon = frame("MechaConfIcon", plate)
	icon:SetPoint("LEFT", plate)
	connects("MechaConfIcon:SetPoint", function() icon:SetPoint("RIGHT", UIParent) end)
	icon:SetPoint("RIGHT", plate)
	C.eq(icon:GetNumPoints(), 2, "both at the nameplate")
	-- The client moves the plate itself.
	SetCVar("nameplateMinScale", 0.5)
	SetCVar("nameplateMaxScale", 0.5)
	Mecha.AdvanceTime(1)
	C.eq(plate:IsShown(), true, "a changed setting of the nameplates")
end)

C.done()
