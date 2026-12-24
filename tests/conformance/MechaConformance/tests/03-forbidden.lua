local C = MechaConformance
local OBJECT = "doc:SimpleFrameScriptObjectAPIDocumentation.lua "
local ASPECT = "doc:ForbiddenAspectConstantsDocumentation.lua "

local function forbiddenFrame()
	return C.secure([[
		local f = CreateFrame("Frame", nil, UIParent)
		f:SetSize(10, 10); f:SetPoint("CENTER"); f:SetForbidden()
		return f
	]])
end

C.documented("forbidden.isforbidden", OBJECT .. "IsForbidden", function()
	C.eq(forbiddenFrame():IsForbidden(), true, "forbidden frame, asked by an addon")
	C.eq(CreateFrame("Frame"):IsForbidden(), false, "ordinary frame")
end)

C.documented("forbidden.canbeaccessedincontext", OBJECT .. "CanBeAccessedInContext", function()
	local frame = forbiddenFrame()
	C.eq(frame:CanBeAccessedInContext(), false, "tainted caller")
	C.eq(C.secureCall(frame, "CanBeAccessedInContext"), true, "secure caller")
end)

C.documented("forbidden.hasaccessconstraints", OBJECT .. "HasAccessConstraints", function()
	C.eq(forbiddenFrame():HasAccessConstraints(), true, "forbidden frame")
	C.eq(CreateFrame("Frame"):HasAccessConstraints(), false, "ordinary frame")
end)

C.documented("forbidden.setforbidden-refused", OBJECT .. "SetForbidden HasRestrictions", function()
	local frame = CreateFrame("Frame")
	assertForbidden(function() frame:SetForbidden() end)
	C.eq(frame:IsForbidden(), false, "IsForbidden")
end)

for _, row in ipairs({ { "Hide" }, { "GetWidth" }, { "GetChildren" }, { "SetScript", "OnShow", function() end },
	{ "GetName" }, { "SetAlpha", 0 }, { "RegisterEvent", "PLAYER_LOGIN" }, { "CreateTexture" } }) do
	C.inferred("forbidden.method." .. row[1], OBJECT .. "CanBeAccessedInContext (access is denied to tainted execution)", function()
		local frame = forbiddenFrame()
		local err = C.raises(function() frame[row[1]](frame, unpack(row, 2, 4)) end, row[1])
		C.eq(err:lower():find("forbidden") ~= nil, true, "error text names the forbidden object: " .. err)
	end)
end

C.inferred("forbidden.as-argument", OBJECT .. "CanBeAccessedInContext", function()
	local frame = forbiddenFrame()
	C.raises(function() CreateFrame("Frame", nil, frame) end, "using a forbidden parent")
	C.raises(function() CreateFrame("Frame"):SetPoint("LEFT", frame, "RIGHT") end, "anchoring to a forbidden frame")
end)

C.documented("forbidden.secure-access-works", OBJECT .. "CanBeAccessedInContext", function()
	local frame = forbiddenFrame()
	C.secureCall(frame, "Hide")
	C.eq(C.secureCall(frame, "IsShown"), false, "shown after a secure Hide")
end)

C.documented("forbidden.createframewithoptions", "doc:FrameScriptDocumentation.lua CreateFrameWithOptions CreateFrameOptions.forbidden", function()
	local frame = C.secure("return CreateFrameWithOptions({ frameType = 'Frame', forbidden = true })")
	C.eq(frame:IsForbidden(), true, "IsForbidden")
	local plain = CreateFrameWithOptions({ frameType = "Button", hidden = true, id = 7 })
	C.eq(plain:GetObjectType(), "Button", "object type")
	C.eq(plain:IsShown(), false, "shown")
	C.eq(plain:GetID(), 7, "id")
	C.eq(plain:IsForbidden(), false, "forbidden by default")
end)

-- Forbidden aspects ------------------------------------------------------------------------------

local function withAspect(name)
	return C.secure([[
		local f = CreateFrame("Button", nil, UIParent)
		f:SetSize(10, 10); f:SetPoint("CENTER")
		f:AddForbiddenAspects(Enum.ForbiddenAspect[...])
		return f
	]], name)
end

C.documented("aspect.add-and-query", OBJECT .. "AddForbiddenAspects, HasAnyForbiddenAspects, GetForbiddenAspects", function()
	local frame = withAspect("EventRegistrations")
	C.eq(frame:HasAnyForbiddenAspects(Enum.ForbiddenAspect.EventRegistrations), true, "aspect that was added")
	C.eq(frame:HasAnyForbiddenAspects(Enum.ForbiddenAspect.ScriptBindings), false, "aspect that was not added")
	C.eq(frame:HasAnyForbiddenAspects(), true, "any aspect")
	C.eq(CreateFrame("Frame"):HasAnyForbiddenAspects(), false, "any aspect on a plain frame")
	C.eq(bit.band(frame:GetForbiddenAspects(), Enum.ForbiddenAspect.EventRegistrations), Enum.ForbiddenAspect.EventRegistrations, "mask")
end)

C.documented("aspect.does-not-make-the-object-forbidden", OBJECT .. "IsForbidden (explicitly marked)", function()
	C.eq(withAspect("EventRegistrations"):IsForbidden(), false, "IsForbidden")
end)

C.documented("aspect.settodefaults-is-implied", ASPECT .. "SetToDefaults", function()
	C.eq(withAspect("ScriptBindings"):HasAnyForbiddenAspects(Enum.ForbiddenAspect.SetToDefaults), true, "SetToDefaults aspect")
end)

C.documented("aspect.adding-is-restricted", OBJECT .. "AddForbiddenAspects HasRestrictions", function()
	local frame = CreateFrame("Frame")
	pcall(frame.AddForbiddenAspects, frame, Enum.ForbiddenAspect.EventRegistrations)
	C.eq(frame:HasAnyForbiddenAspects(), false, "aspect added by an addon")
end)

C.documented("aspect.SetToDefaults", OBJECT .. "SetToDefaults ChecksForbiddenAspects", function()
	local frame = withAspect("SetToDefaults")
	pcall(frame.SetToDefaults, frame)
	C.eq(frame:GetWidth(), 10, "width after SetToDefaults")
end)

C.documented("aspect.ScriptBindings", ASPECT .. "ScriptBindings", function()
	local frame = withAspect("ScriptBindings")
	local ran = 0
	pcall(frame.SetScript, frame, "OnHide", function() ran = ran + 1 end)
	pcall(frame.HookScript, frame, "OnHide", function() ran = ran + 1 end)
	C.secureCall(frame, "Hide")
	C.eq(ran, 0, "addon scripts that ran")
end)

C.documented("aspect.EventRegistrations", ASPECT .. "EventRegistrations", function()
	local frame = withAspect("EventRegistrations")
	pcall(frame.RegisterEvent, frame, "PLAYER_FLAGS_CHANGED")
	C.eq(C.secureCall(frame, "IsEventRegistered", "PLAYER_FLAGS_CHANGED"), false, "event registered by an addon")
end)

C.documented("aspect.UntrustedScriptExecution", ASPECT .. "UntrustedScriptExecution", function()
	local frame = CreateFrame("Frame", nil, UIParent)
	local child = CreateFrame("Frame", nil, frame)
	local ran = {}
	frame:SetScript("OnHide", function() ran[#ran + 1] = "frame" end)
	child:SetScript("OnHide", function() ran[#ran + 1] = "child" end)
	C.secure("local f = ...; f:AddForbiddenAspects(Enum.ForbiddenAspect.UntrustedScriptExecution); f:Hide()", frame)
	C.eq(table.concat(ran, ","), "", "addon scripts that ran")
end)

C.documented("aspect.propagates-to-children", ASPECT .. "UntrustedScriptExecution, AlwaysPropagateInput", function()
	for _, name in ipairs({ "UntrustedScriptExecution", "AlwaysPropagateInput" }) do
		local child = CreateFrame("Frame", nil, withAspect(name))
		C.eq(child:HasAnyForbiddenAspects(Enum.ForbiddenAspect[name]), true, name .. " on the child")
	end
end)

C.documented("aspect.others-do-not-propagate", ASPECT .. "EventRegistrations (no propagation stated)", function()
	local child = CreateFrame("Frame", nil, withAspect("EventRegistrations"))
	C.eq(child:HasAnyForbiddenAspects(Enum.ForbiddenAspect.EventRegistrations), false, "aspect on the child")
end)

C.documented("aspect.layout-propagates-to-anchored", ASPECT .. "UntrustedLayoutScriptExecution", function()
	local anchor = CreateFrame("Frame", nil, UIParent)
	local frame = CreateFrame("Frame", nil, UIParent)
	frame:SetPoint("LEFT", anchor, "RIGHT")
	C.secure("(...):AddForbiddenAspects(Enum.ForbiddenAspect.UntrustedLayoutScriptExecution)", anchor)
	C.eq(frame:HasAnyForbiddenAspects(Enum.ForbiddenAspect.UntrustedLayoutScriptExecution), true, "aspect on the anchored frame")
end)

C.inferred("aspect.layout-refuses-new-anchors", "doc:SimpleScriptRegionResizingAPIDocumentation.lua SetPoint CheckAllowInheritForbiddenLayoutAspects", function()
	local frame = CreateFrame("Frame", nil, UIParent)
	C.raises(function() frame:SetPoint("LEFT", withAspect("UntrustedLayoutScriptExecution"), "RIGHT") end, "anchoring an addon frame to it")
end)

C.documented("aspect.ScriptedInput", ASPECT .. "ScriptedInput", function()
	local frame = withAspect("ScriptedInput")
	local clicks = 0
	frame:SetScript("OnClick", function() clicks = clicks + 1 end)
	pcall(frame.Click, frame)
	C.eq(clicks, 0, "synthetic clicks delivered")
end)

C.done()
