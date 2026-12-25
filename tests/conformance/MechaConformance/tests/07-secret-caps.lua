local C = MechaConformance
local FS = "doc:FrameScriptDocumentation.lua "
local ENUM = "doc:SecretTagConstantsDocumentation.lua SecretCapability"
local CAPS = { "Scalar", "Index", "Format", "Toggle", "Color", "Asset" }
local function S(value, caps) return Mecha.Secret(value, caps) end

C.documented("caps.enum", ENUM, function()
	for i, name in ipairs(CAPS) do
		C.eq(Enum.SecretCapability[name], 2 ^ i, name)
	end
end)

C.documented("caps.wrap-and-query", FS .. "secretwrapwithcaps, hasallsecretcaps, hasanysecretcaps", function()
	local cap = Enum.SecretCapability
	local value = secretwrapwithcaps(bit.bor(cap.Scalar, cap.Color), 5)
	assertSecret(value)
	C.eq(hasallsecretcaps(value, cap.Scalar), true, "all: Scalar")
	C.eq(hasallsecretcaps(value, bit.bor(cap.Scalar, cap.Color)), true, "all: Scalar and Color")
	C.eq(hasallsecretcaps(value, bit.bor(cap.Scalar, cap.Index)), false, "all: Scalar and Index")
	C.eq(hasanysecretcaps(value, bit.bor(cap.Scalar, cap.Index)), true, "any: Scalar or Index")
	C.eq(hasanysecretcaps(value, cap.Index), false, "any: Index")
end)

C.documented("caps.several-values", FS .. "secretwrapwithcaps StrideIndex", function()
	local a, b = secretwrapwithcaps(Enum.SecretCapability.Scalar, 1, 2)
	C.eq(hasallsecretcaps(a, Enum.SecretCapability.Scalar) and hasallsecretcaps(b, Enum.SecretCapability.Scalar), true, "both carry the capability")
end)

local TYPES = { Scalar = { number = true }, Index = { number = true }, Format = { number = true, string = true },
	Toggle = { boolean = true }, Color = { number = true }, Asset = { number = true, string = true } }
C.documented("caps.type-valid-subset", FS .. "secretwrapwithcaps (type-valid subset); " .. ENUM, function()
	for _, value in ipairs({ 5, "x", true }) do
		local wrapped = secretwrapwithcaps(126, value)
		for _, name in ipairs(CAPS) do
			C.eq(hasallsecretcaps(wrapped, Enum.SecretCapability[name]), TYPES[name][type(value)] or false, name .. " on a " .. type(value))
		end
	end
end)

C.documented("caps.already-secret-unchanged", FS .. "secretwrapwithcaps (already secret returned unchanged)", function()
	local value = secretwrapwithcaps(Enum.SecretCapability.Scalar, S(5, "Color"))
	C.eq(hasanysecretcaps(value, Enum.SecretCapability.Scalar), false, "Scalar was not added")
	C.eq(hasallsecretcaps(value, Enum.SecretCapability.Color), true, "Color was kept")
end)

C.documented("caps.public-value-has-none", FS .. "hasallsecretcaps, hasanysecretcaps (a secret value that carries ...)", function()
	C.eq(hasallsecretcaps(5, Enum.SecretCapability.Scalar), false, "hasallsecretcaps(5)")
	C.eq(hasanysecretcaps(5, Enum.SecretCapability.Scalar), false, "hasanysecretcaps(5)")
end)

C.inferred("caps.secretwrap-grants-none", FS .. "secretwrap (mentions no capabilities)", function()
	C.eq(hasanysecretcaps(secretwrap(5), 126), false, "capabilities of secretwrap(5)")
end)

C.inferred("caps.old-tag-names-are-gone", FS .. "no hassecrettag or secretwrapwithtag; wiki:Patch 12.2.0/API changes describes the earlier build", function()
	C.eq(hassecrettag, nil, "hassecrettag")
	C.eq(secretwrapwithtag, nil, "secretwrapwithtag")
	C.eq(Enum.SecretTag, nil, "Enum.SecretTag")
end)

-- Every consumer that documents a required capability. args receives a function that yields the
-- secret with the capability under test; everything else is public.
local function region() return CreateFrame("Frame", nil, UIParent):CreateTexture() end
local function frame() return CreateFrame("Frame", nil, UIParent) end
local function bar()
	local b = CreateFrame("StatusBar", nil, UIParent)
	b:SetStatusBarTexture("Interface\\Buttons\\WHITE8X8")
	return b
end
local function cooldown() return CreateFrame("Cooldown", nil, UIParent, "CooldownFrameTemplate") end
local function animation() return region():CreateAnimationGroup():CreateAnimation("VertexColor") end
local function curve()
	local c = C_CurveUtil.CreateCurve()
	c:AddPoint(0, 0)
	c:AddPoint(1, 10)
	return c
end
local function colorCurve()
	local c = C_CurveUtil.CreateColorCurve()
	c:AddPoint(0, CreateColor(0, 0, 0, 1))
	c:AddPoint(1, CreateColor(1, 1, 1, 1))
	return c
end
local function method(create, name, ...)
	local rest = { n = select("#", ...), ... }
	return function(value)
		local object = create()
		return object[name](object, value, unpack(rest, 1, rest.n))
	end
end
-- For arguments after the first: "?" marks where the secret goes.
local function methodAt(create, name, ...)
	local args = { ... }
	return function(value)
		local object, list = create(), {}
		for i, arg in ipairs(args) do
			list[i] = arg == "?" and { value } or { arg }
		end
		return object[name](object, unpack((function()
			local out = {}
			for i, box in ipairs(list) do out[i] = box[1] end
			return out
		end)(), 1, #args))
	end
end

local CONSUMERS = {
	{ "FrameAPICooldown:SetDrawBling", "Toggle", true, method(cooldown, "SetDrawBling") },
	{ "FrameAPICooldown:SetDrawEdge", "Toggle", true, method(cooldown, "SetDrawEdge") },
	{ "FrameAPICooldown:SetDrawSwipe", "Toggle", true, method(cooldown, "SetDrawSwipe") },
	{ "FrameAPICooldown:SetEdgeColor", "Color", 0.5, method(cooldown, "SetEdgeColor", 0, 0, 1) },
	{ "FrameAPICooldown:SetSwipeColor", "Color", 0.5, method(cooldown, "SetSwipeColor", 0, 0, 1) },
	{ "LuaCurveObjectAPI:Evaluate", "Scalar", 0.5, method(curve, "Evaluate") },
	{ "LuaColorCurveObjectAPI:Evaluate", "Scalar", 0.5, method(colorCurve, "Evaluate") },
	{ "LuaColorCurveObjectAPI:EvaluateUnpacked", "Scalar", 0.5, method(colorCurve, "EvaluateUnpacked") },
	{ "SimpleAnimVertexColorAPI:SetStartColor", "Color", 0.5, function(v) animation():SetStartColor(CreateColor(v, 0, 0, 1)) end },
	{ "SimpleAnimVertexColorAPI:SetEndColor", "Color", 0.5, function(v) animation():SetEndColor(CreateColor(v, 0, 0, 1)) end },
	{ "SimpleFontStringAPI:SetTextColor", "Color", 0.5, method(function() return frame():CreateFontString(nil, "ARTWORK", "GameFontNormal") end, "SetTextColor", 0, 0) },
	{ "SimpleFrameAPI:SetAlpha", "Color", 0.5, method(frame, "SetAlpha") },
	{ "SimpleFrameAPI:SetAlphaFromBoolean", "Toggle", true, method(frame, "SetAlphaFromBoolean", 1, 0) },
	{ "SimpleFrameAPI:SetAlphaFromBoolean alphaIfTrue", "Color", 0.5, methodAt(frame, "SetAlphaFromBoolean", true, "?", 0) },
	{ "SimpleRegionAPI:SetAlpha", "Color", 0.5, method(region, "SetAlpha") },
	{ "SimpleRegionAPI:SetAlphaFromBoolean", "Toggle", true, method(region, "SetAlphaFromBoolean", 1, 0) },
	{ "SimpleRegionAPI:SetVertexColor", "Color", 0.5, method(region, "SetVertexColor", 0, 0) },
	{ "SimpleRegionAPI:SetVertexColorFromBoolean", "Toggle", true, function(v)
		region():SetVertexColorFromBoolean(v, CreateColor(1, 1, 1, 1), CreateColor(0, 0, 0, 1))
	end },
	{ "SimpleStatusBarAPI:SetMinMaxValues", "Scalar", 9, methodAt(bar, "SetMinMaxValues", 0, "?") },
	{ "SimpleStatusBarAPI:SetStatusBarColor", "Color", 0.5, method(bar, "SetStatusBarColor", 0, 0) },
	{ "SimpleStatusBarAPI:SetStatusBarDesaturation", "Scalar", 0.5, method(bar, "SetStatusBarDesaturation") },
	{ "SimpleStatusBarAPI:SetValue", "Scalar", 3, method(bar, "SetValue") },
	{ "SimpleTextureBaseAPI:SetAtlas", "Asset", "groupfinder-icon-role-large-tank", method(region, "SetAtlas") },
	{ "SimpleTextureBaseAPI:SetColorTexture", "Color", 0.5, method(region, "SetColorTexture", 0, 0, 1) },
	{ "SimpleTextureBaseAPI:SetDesaturation", "Scalar", 0.5, method(region, "SetDesaturation") },
	{ "SimpleTextureBaseAPI:SetRadialProgressBarPercent", "Scalar", 0.5, method(region, "SetRadialProgressBarPercent") },
	{ "SimpleTextureBaseAPI:SetRotation", "Scalar", 1, method(region, "SetRotation") },
	{ "SimpleTextureBaseAPI:SetSpriteSheetCell", "Index", 2, method(region, "SetSpriteSheetCell", 2, 2) },
	{ "SimpleTextureBaseAPI:SetTexCoord", "Scalar", 0.5, methodAt(region, "SetTexCoord", 0, "?", 0, 1) },
	{ "SimpleTextureBaseAPI:SetTexture", "Asset", 135987, method(region, "SetTexture") },
	{ "AbbreviateLargeNumbers", "Format", 12345, function(v) return AbbreviateLargeNumbers(v) end },
	{ "AbbreviateNumbers", "Format", 12345, function(v) return AbbreviateNumbers(v) end },
	{ "BreakUpLargeNumbers", "Format", 12345, function(v) return BreakUpLargeNumbers(v) end },
	{ "C_StringUtil.FloorToNearestString", "Format", 1.5, function(v) return C_StringUtil.FloorToNearestString(v) end },
	{ "C_StringUtil.RoundToNearestString", "Format", 1.5, function(v) return C_StringUtil.RoundToNearestString(v) end },
	{ "C_StringUtil.TruncateWhenZero", "Format", 1, function(v) return C_StringUtil.TruncateWhenZero(v) end },
	{ "C_ClassColor.GetClassColor", "Color", 0.5, function(v) return C_ClassColor.GetClassColor("MAGE", CreateColor(v, 0, 0, 1)) end },
	{ "C_ColorUtil.WrapTextInColor", "Color", 0.5, function(v) return C_ColorUtil.WrapTextInColor("x", CreateColor(v, 0, 0, 1)) end },
	{ "C_ColorUtil.GenerateTextColorCode", "Color", 0.5, function(v) return C_ColorUtil.GenerateTextColorCode(CreateColor(v, 0, 0, 1)) end },
	{ "C_CurveUtil.EvaluateColorValueFromBoolean", "Toggle", true, function(v) return C_CurveUtil.EvaluateColorValueFromBoolean(v, 1, 0) end },
	{ "C_CurveUtil.EvaluateColorFromBoolean", "Toggle", true, function(v)
		return C_CurveUtil.EvaluateColorFromBoolean(v, CreateColor(1, 1, 1, 1), CreateColor(0, 0, 0, 1))
	end },
}

for _, row in ipairs(CONSUMERS) do
	local name, cap, value, call = unpack(row, 1, 4)
	local evidence = ("doc:%s requires %s (SecretArgumentsRequiredCaps or SecretRequiredCaps)"):format(name, cap)
	if not row.untypable then
		C.documented("caps.accepts." .. name, evidence, function()
			C.allowed(function() call(value) end, "a public value")
			C.allowed(function() call(S(value, cap)) end, "a secret with " .. cap)
		end)
	end
	C.documented("caps.rejects." .. name, evidence, function()
		C.allowed(function() call(value) end, "a public value")
		local plain = S(value)
		C.raises(function() call(plain) end, "a secret without capabilities")
		for _, other in ipairs(CAPS) do
			if other ~= cap then
				local secret = S(value, other)
				C.raises(function() call(secret) end, "a secret with only " .. other)
			end
		end
	end)
end

C.inferred("caps.secure-callers-are-exempt", "wiki:Secret Values#Secret values (no restrictions when execution is not tainted)", function()
	C.secure("CreateFrame('StatusBar'):SetValue(secretwrap(3))")
end)

C.documented("caps.format-results-are-secret", "doc:AbbreviateNumbers and C_StringUtil SecretArguments AllowedWhenTainted; wiki:Secret Values", function()
	assertSecret(AbbreviateNumbers(S(12345, "Format")), "AbbreviateNumbers")
	assertSecret(C_StringUtil.TruncateWhenZero(S(5, "Format")), "TruncateWhenZero")
	assertSecret((curve():Evaluate(S(0.5, "Scalar"))), "Curve:Evaluate")
end)

C.documented("caps.unit-health", "doc:UnitDocumentation.lua UnitHealth SecretCaps Scalar, Format", function()
	local health = UnitHealth("player")
	assertSecret(health, "UnitHealth")
	C.eq(hasallsecretcaps(health, bit.bor(Enum.SecretCapability.Scalar, Enum.SecretCapability.Format)), true, "Scalar and Format")
	C.eq(hasanysecretcaps(health, bit.bor(Enum.SecretCapability.Color, Enum.SecretCapability.Index)), false, "Color or Index")
	C.allowed(function() bar():SetValue(health) end, "StatusBar:SetValue(UnitHealth())")
	C.raises(function() region():SetAlpha(health) end, "Texture:SetAlpha(UnitHealth())")
end)

C.inferred("caps.colour-from-health", "wiki:API UnitHealthPercent, the example that colours a bar; addon:ElvUI", function()
	local colour = UnitHealthPercent("player", true, colorCurve())
	local r, g, b = colour:GetRGB()
	assertSecret(r, "a channel")
	C.eq(hasallsecretcaps(r, Enum.SecretCapability.Color), true, "Color")
	C.allowed(function() bar():SetStatusBarColor(r, g, b) end, "StatusBar:SetStatusBarColor")
	C.allowed(function() region():SetVertexColor(r, g, b) end, "Texture:SetVertexColor")
end)

-- oUF adds the points of a table in the order of pairs().
C.inferred("caps.curve-points-in-any-order", "addon:oUF colors.lua SetCurve", function()
	local function red(at, ...)
		local c = C_CurveUtil.CreateColorCurve()
		for i = 1, select("#", ...) do
			local x = select(i, ...)
			c:AddPoint(x, CreateColor(x, 0, 0, 1))
		end
		return ("%.2f"):format((c:Evaluate(at):GetRGB()))
	end
	C.eq(red(0.75, 0, 0.5, 1), "0.75", "in order")
	C.eq(red(0.75, 0.5, 1, 0), "0.75", "mixed")
	C.eq(red(0.25, 1, 0.5, 0), "0.25", "backwards")
	C.eq(red(2, 1, 0), "1.00", "after the last point")
end)

C.done()
