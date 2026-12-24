local C = MechaConformance
local LOCK = "wiki:API InCombatLockdown#Restrictions"
local SECURE = "wiki:Secure Execution and Tainting#Protected frames and secure templates"

local function protectedButton(parent)
	local button = CreateFrame("Button", nil, parent or UIParent, "SecureActionButtonTemplate")
	button:SetSize(40, 40)
	button:SetPoint("CENTER")
	return button
end

C.documented("lockdown.starts-after-regen-disabled", "wiki:API InCombatLockdown#Details", function()
	local frame, during = CreateFrame("Frame"), nil
	frame:RegisterEvent("PLAYER_REGEN_DISABLED")
	frame:SetScript("OnEvent", function() during = InCombatLockdown() end)
	Mecha.EnterCombat()
	frame:UnregisterAllEvents()
	C.eq(during, false, "InCombatLockdown() during PLAYER_REGEN_DISABLED")
	C.eq(InCombatLockdown(), true, "InCombatLockdown() afterwards")
end)

C.documented("lockdown.last-chance-in-regen-disabled", "wiki:API InCombatLockdown#Details", function()
	local button = protectedButton()
	local frame = CreateFrame("Frame")
	frame:RegisterEvent("PLAYER_REGEN_DISABLED")
	frame:SetScript("OnEvent", function() button:Hide() end)
	Mecha.EnterCombat()
	frame:UnregisterAllEvents()
	C.eq(button:IsShown(), false, "button hidden from the event handler; shown")
end)

C.documented("lockdown.ends-before-regen-enabled", "wiki:API InCombatLockdown#Details", function()
	Mecha.EnterCombat()
	local frame, during = CreateFrame("Frame"), nil
	frame:RegisterEvent("PLAYER_REGEN_ENABLED")
	frame:SetScript("OnEvent", function() during = InCombatLockdown() end)
	Mecha.LeaveCombat()
	frame:UnregisterAllEvents()
	C.eq(during, false, "InCombatLockdown() during PLAYER_REGEN_ENABLED")
end)

C.documented("protected.isprotected", "doc:SimpleScriptRegionAPIDocumentation.lua IsProtected; " .. SECURE, function()
	local parent = CreateFrame("Frame", nil, UIParent)
	local p, explicit = parent:IsProtected()
	C.eq(p, false, "plain frame")
	local button = protectedButton(parent)
	p, explicit = button:IsProtected()
	C.eq(p, true, "secure button")
	C.eq(explicit, true, "secure button, explicitly")
	p, explicit = parent:IsProtected()
	C.eq(p, true, "parent of a secure button")
	C.eq(explicit, false, "parent of a secure button, explicitly")
end)

-- method, arguments, state read back
local METHODS = {
	{ "Hide", {}, function(f) return f:IsShown() end },
	{ "SetShown", { false }, function(f) return f:IsShown() end },
	{ "SetSize", { 10, 10 }, function(f) return f:GetWidth() end },
	{ "SetWidth", { 10 }, function(f) return f:GetWidth() end },
	{ "SetHeight", { 10 }, function(f) return f:GetHeight() end },
	{ "SetPoint", { "TOPLEFT", 5, 5 }, function(f) return f:GetNumPoints() end },
	{ "ClearAllPoints", {}, function(f) return f:GetNumPoints() end },
	{ "SetAllPoints", { UIParent }, function(f) return (f:GetPoint(1)) end },
	{ "AdjustPointsOffset", { 5, 5 }, function(f) return (select(4, f:GetPoint(1))) end },
	{ "ClearPoint", { "CENTER" }, function(f) return f:GetNumPoints() end },
	{ "SetPointsOffset", { 5, 5 }, function(f) return (select(4, f:GetPoint(1))) end },
	{ "ClearPointsOffset", {}, nil },
	{ "SetParent", { WorldFrame }, function(f) return f:GetParent():GetName() end },
	{ "SetScale", { 2 }, function(f) return f:GetScale() end },
	{ "SetFrameStrata", { "TOOLTIP" }, function(f) return f:GetFrameStrata() end },
	{ "SetFrameLevel", { 77 }, function(f) return f:GetFrameLevel() end },
	{ "SetFixedFrameLevel", { true }, function(f) return f:HasFixedFrameLevel() end },
	{ "SetFixedFrameStrata", { true }, function(f) return f:HasFixedFrameStrata() end },
	{ "SetToplevel", { true }, function(f) return f:IsToplevel() end },
	{ "SetID", { 77 }, function(f) return f:GetID() end },
	{ "Raise", {}, nil },
	{ "Lower", {}, nil },
	{ "EnableMouse", { false }, function(f) return f:IsMouseEnabled() end },
	{ "EnableMouseWheel", { true }, function(f) return f:IsMouseWheelEnabled() end },
	{ "SetMouseClickEnabled", { false }, function(f) return f:IsMouseClickEnabled() end },
	{ "SetMouseMotionEnabled", { false }, function(f) return f:IsMouseMotionEnabled() end },
	{ "EnableKeyboard", { true }, function(f) return f:IsKeyboardEnabled() end },
	{ "SetClampedToScreen", { true }, function(f) return f:IsClampedToScreen() end },
	{ "SetClampRectInsets", { 1, 1, 1, 1 }, function(f) return (f:GetClampRectInsets()) end },
	{ "SetHitRectInsets", { 1, 1, 1, 1 }, function(f) return (f:GetHitRectInsets()) end },
	{ "SetHyperlinksEnabled", { true }, function(f) return f:GetHyperlinksEnabled() end },
	{ "SetIgnoreParentScale", { true }, function(f) return f:IsIgnoringParentScale() end },
	{ "StartMoving", {}, nil },
	{ "StopMovingOrSizing", {}, nil },
	{ "SetToDefaults", {}, function(f) return f:GetWidth() end },
	{ "Disable", {}, function(f) return f:IsEnabled() end },
	{ "SetEnabled", { false }, function(f) return f:IsEnabled() end },
	{ "RegisterForClicks", { "AnyUp" }, nil },
	{ "RegisterForMouse", { "AnyUp" }, nil },
}
local FILES = { Disable = "SimpleButton", SetEnabled = "SimpleButton", RegisterForClicks = "SimpleButton",
	RegisterForMouse = "SimpleButton", SetToDefaults = "SimpleFrameScriptObject" }

for _, row in ipairs(METHODS) do
	local method, args, read = unpack(row, 1, 3)
	C.documented("protected.combat." .. method, ("doc:%sAPIDocumentation.lua %s IsProtectedFunction; %s"):format(
		FILES[method] or "SimpleFrame/SimpleScriptRegion", method, LOCK), function()
		local button = protectedButton()
		Mecha.EnterCombat()
		local before = read and read(button)
		assertBlocked(function() button[method](button, unpack(args)) end, method)
		if read then
			C.eq(read(button), before, "state after the blocked call")
		end
	end)
end

C.documented("protected.combat.Show", "doc:SimpleFrameAPIDocumentation.lua Show IsProtectedFunction; " .. LOCK, function()
	local button = protectedButton()
	button:Hide()
	Mecha.EnterCombat()
	assertBlocked(function() button:Show() end, "Show")
	C.eq(button:IsShown(), false, "shown")
end)

C.documented("protected.combat.SetAttribute", LOCK, function()
	local button = protectedButton()
	button:SetAttribute("type", "macro")
	Mecha.EnterCombat()
	assertBlocked(function() button:SetAttribute("type", "spell") end, "SetAttribute")
	C.eq(button:GetAttribute("type"), "macro", "attribute")
end)

C.documented("protected.combat.reports-addon-and-function", "doc:RestrictedActionsDocumentation.lua ADDON_ACTION_BLOCKED", function()
	local button = protectedButton()
	Mecha.EnterCombat()
	local action = assertBlocked(function() button:Hide() end)
	C.eq(action.event, "ADDON_ACTION_BLOCKED", "event")
	C.eq(action.addon, "MechaConformance", "addon")
end)

C.documented("protected.combat.no-lua-error", "doc:RestrictedActionsDocumentation.lua ADDON_ACTION_BLOCKED (reported by event)", function()
	local button = protectedButton()
	Mecha.EnterCombat()
	C.allowed(function() button:Hide() end, "a blocked call")
end)

C.documented("protected.combat.SetAlpha-allowed", "doc:SimpleFrameAPIDocumentation.lua SetAlpha has no IsProtectedFunction", function()
	local button = protectedButton()
	Mecha.EnterCombat()
	assertNotBlocked(function() button:SetAlpha(0.25) end)
	C.eq(math.abs(button:GetAlpha() - 0.25) < 0.01, true, "alpha applied")
end)

C.documented("protected.out-of-combat-allowed", SECURE, function()
	local button = protectedButton()
	assertNotBlocked(function()
		button:SetAttribute("type", "spell")
		button:SetSize(10, 10)
		button:Hide()
	end)
	C.eq(button:IsShown(), false, "shown")
end)

C.documented("protected.usable-again-after-combat", LOCK, function()
	local button = protectedButton()
	Mecha.EnterCombat()
	assertBlocked(function() button:Hide() end)
	Mecha.LeaveCombat()
	assertNotBlocked(function() button:Hide() end)
	C.eq(button:IsShown(), false, "shown")
end)

C.documented("unprotected.combat-allowed", LOCK, function()
	local frame = CreateFrame("Frame", nil, UIParent)
	Mecha.EnterCombat()
	assertNotBlocked(function()
		frame:SetSize(5, 5)
		frame:SetPoint("CENTER")
		frame:Hide()
		frame:SetAttribute("x", 1)
	end)
end)

C.documented("protected.parent-is-locked", SECURE, function()
	local parent = CreateFrame("Frame", nil, UIParent)
	protectedButton(parent)
	Mecha.EnterCombat()
	assertBlocked(function() parent:Hide() end, "Hide")
	C.eq(parent:IsShown(), true, "shown")
end)

C.inferred("protected.grandparent-is-locked", SECURE .. " (propagation)", function()
	local top = CreateFrame("Frame", nil, UIParent)
	protectedButton(CreateFrame("Frame", nil, top))
	Mecha.EnterCombat()
	assertBlocked(function() top:Hide() end, "Hide")
end)

C.documented("protected.anchor-target-is-locked", SECURE, function()
	local anchor = CreateFrame("Frame", nil, UIParent)
	anchor:SetSize(10, 10)
	anchor:SetPoint("CENTER")
	local button = protectedButton()
	button:ClearAllPoints()
	button:SetPoint("LEFT", anchor, "RIGHT")
	Mecha.EnterCombat()
	assertBlocked(function() anchor:SetPoint("CENTER", 50, 0) end, "SetPoint")
	assertBlocked(function() anchor:Hide() end, "Hide")
end)

C.inferred("protected.anchor-chain-is-locked", SECURE .. " (propagation)", function()
	local first = CreateFrame("Frame", nil, UIParent)
	first:SetSize(10, 10)
	first:SetPoint("CENTER")
	local second = CreateFrame("Frame", nil, UIParent)
	second:SetSize(10, 10)
	second:SetPoint("LEFT", first, "RIGHT")
	local button = protectedButton()
	button:ClearAllPoints()
	button:SetPoint("LEFT", second, "RIGHT")
	Mecha.EnterCombat()
	assertBlocked(function() first:SetPoint("CENTER", 50, 0) end, "SetPoint")
end)

C.documented("protected.reparenting-releases-parent", SECURE .. " (propagation is temporary)", function()
	local parent = CreateFrame("Frame", nil, UIParent)
	local button = protectedButton(parent)
	button:SetParent(UIParent)
	button:ClearAllPoints()
	button:SetPoint("CENTER", UIParent)
	Mecha.EnterCombat()
	assertNotBlocked(function() parent:Hide() end)
	C.eq(parent:IsShown(), false, "shown")
end)

C.documented("protected.follower-is-not-locked", SECURE .. " (only parents and anchors are affected)", function()
	local follower = CreateFrame("Frame", nil, UIParent)
	follower:SetSize(10, 10)
	follower:SetPoint("LEFT", protectedButton(), "RIGHT")
	Mecha.EnterCombat()
	assertNotBlocked(function() follower:Hide() end)
	C.eq(follower:IsShown(), false, "shown")
end)

C.documented("protected.child-is-not-locked", SECURE .. " (only parents and anchors are affected)", function()
	local child = CreateFrame("Frame", nil, protectedButton())
	Mecha.EnterCombat()
	assertNotBlocked(function() child:Hide() end)
	C.eq(child:IsShown(), false, "shown")
end)

C.inferred("protected.securecall-is-no-bypass", "elune:liblua/lauxlib.c luaL_securecall; " .. SECURE, function()
	local button = protectedButton()
	Mecha.EnterCombat()
	assertBlocked(function() securecallfunction(button.Hide, button) end)
	C.eq(button:IsShown(), true, "shown")
end)

C.documented("protected.secure-code-is-not-locked", SECURE, function()
	local button = protectedButton()
	Mecha.EnterCombat()
	C.secureCall(button, "Hide")
	C.eq(button:IsShown(), false, "shown")
end)

C.inferred("protected.blizzard-unit-frame", "lua:Blizzard_UnitFrame/Mainline/PlayerFrame.xml (SecureUnitButtonTemplate)", function()
	Mecha.EnterCombat()
	assertBlocked(function() PlayerFrame:Hide() end, "Hide")
	C.eq(PlayerFrame:IsShown(), true, "shown")
end)

C.documented("checkallowprotected.combat", "doc:RestrictedActionsDocumentation.lua CheckAllowProtectedFunctions", function()
	local button = protectedButton()
	C.eq(C_RestrictedActions.CheckAllowProtectedFunctions(button, true), true, "out of combat")
	Mecha.EnterCombat()
	assertNotBlocked(function()
		C.eq(C_RestrictedActions.CheckAllowProtectedFunctions(button, true), false, "in combat")
	end)
	assertBlocked(function() C_RestrictedActions.CheckAllowProtectedFunctions(button) end)
	C.eq(C.secure("return C_RestrictedActions.CheckAllowProtectedFunctions(..., true)", button), true, "secure caller")
end)

-- State drivers and secure templates -------------------------------------------------------------

local DRIVER = "lua:Blizzard_RestrictedAddOnEnvironment/SecureStateDriver.lua"

C.documented("statedriver.visibility-in-combat", DRIVER .. " resolveDriver", function()
	local button = protectedButton()
	RegisterStateDriver(button, "visibility", "[combat] show; hide")
	C.eq(button:IsShown(), false, "shown out of combat")
	Mecha.EnterCombat()
	Mecha.AdvanceTime(0.3)
	C.eq(button:IsShown(), true, "shown in combat")
	Mecha.LeaveCombat()
	Mecha.AdvanceTime(0.3)
	C.eq(button:IsShown(), false, "shown after combat")
	UnregisterStateDriver(button, "visibility")
end)

C.documented("statedriver.attribute-in-combat", DRIVER .. " resolveDriver", function()
	local button = protectedButton()
	RegisterStateDriver(button, "phase", "[combat] 1; 0")
	C.eq(button:GetAttribute("state-phase"), 0, "out of combat")
	Mecha.EnterCombat()
	Mecha.AdvanceTime(0.3)
	C.eq(button:GetAttribute("state-phase"), 1, "in combat")
	Mecha.LeaveCombat()
	UnregisterStateDriver(button, "phase")
end)

C.documented("statedriver.register-in-combat-blocked", DRIVER .. " (manager uses SecureFrameTemplate); " .. LOCK, function()
	local button = protectedButton()
	Mecha.EnterCombat()
	assertBlocked(function() RegisterStateDriver(button, "visibility", "hide") end, "SetAttribute")
	C.eq(button:IsShown(), true, "shown")
end)

C.documented("unitwatch.follows-unit-in-combat", DRIVER .. " SecureStateDriverManager_UpdateUnitWatch", function()
	local button = protectedButton()
	button:SetAttribute("unit", "target")
	RegisterUnitWatch(button)
	C.eq(button:IsShown(), false, "shown without target")
	Mecha.EnterCombat()
	C.secure("A_Admin.SetTarget('Mecha Watch', 90, 1, true)")
	Mecha.AdvanceTime(0.3)
	C.eq(button:IsShown(), true, "shown with target")
	C.secure("A_Admin.ClearTarget()")
	Mecha.AdvanceTime(0.3)
	C.eq(button:IsShown(), false, "shown after clearing the target")
	Mecha.LeaveCombat()
	UnregisterUnitWatch(button)
end)

C.documented("securehandler.snippet-in-combat", "wiki:Secure Execution and Tainting (SecureHandlers); lua:Blizzard_RestrictedAddOnEnvironment/SecureHandlerTemplates.xml", function()
	local handler = CreateFrame("Frame", nil, UIParent, "SecureHandlerStateTemplate")
	handler:SetSize(10, 10)
	handler:SetPoint("CENTER")
	handler:SetAttribute("_onstate-fight", [[ if newstate == 1 then self:Hide() else self:Show() end ]])
	RegisterStateDriver(handler, "fight", "[combat] 1; 0")
	Mecha.EnterCombat()
	Mecha.AdvanceTime(0.3)
	C.eq(handler:IsShown(), false, "shown in combat")
	Mecha.LeaveCombat()
	Mecha.AdvanceTime(0.3)
	C.eq(handler:IsShown(), true, "shown after combat")
	UnregisterStateDriver(handler, "fight")
end)

C.documented("secureactionbutton.target-by-click-in-combat", "lua:Blizzard_FrameXML/SecureTemplates.lua SECURE_ACTIONS.target", function()
	local button = protectedButton()
	button:SetAttribute("type", "target")
	button:SetAttribute("unit", "player")
	button:RegisterForClicks("AnyUp", "AnyDown")
	Mecha.EnterCombat()
	Mecha.Click(button)
	C.eq(UnitExists("target"), true, "target exists")
	C.eq(UnitIsUnit("target", "player"), true, "target is the player")
end)

C.inferred("secureactionbutton.tainted-attribute-still-works", SECURE .. " (attributes are the supported channel)", function()
	local button = protectedButton()
	button:SetAttribute("type1", "target")
	button:SetAttribute("unit", "player")
	button:RegisterForClicks("AnyUp", "AnyDown")
	assertNotBlocked(function() Mecha.Click(button) end)
	C.eq(UnitIsUnit("target", "player"), true, "target is the player")
end)

-- Protected global functions ----------------------------------------------------------------------

for _, row in ipairs({ { "TargetUnit", "player" }, { "AssistUnit", "player" }, { "SetRaidTarget", "player", 1 } }) do
	C.inferred("protected-function." .. row[1], ("doc:%s HasRestrictions; wiki:Secure Execution and Tainting"):format(row[1]), function()
		assertForbidden(function() pcall(_G[row[1]], unpack(row, 2)) end, row[1])
	end)
end

C.inferred("protected-function.CastSpellByName", "wiki:Secure Execution and Tainting (official statements)", function()
	assertForbidden(function() pcall(CastSpellByName, "Flash of Light") end, "CastSpellByName")
end)

C.inferred("protected-function.no-securecall-bypass", "elune:liblua/lauxlib.c luaL_securecall", function()
	assertForbidden(function() pcall(securecallfunction, TargetUnit, "player") end, "TargetUnit")
	C.eq(UnitExists("target"), false, "target exists")
end)

C.done()
