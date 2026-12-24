local C = MechaConformance
local ARGS = "wiki:Secret Values#Secret arguments; doc:"
-- These cases are about aspects. On an engine without capabilities they use plain secrets; the
-- capabilities themselves are checked in 07-secret-caps.lua.
local function S(value, caps)
	local ok, secret = pcall(Mecha.Secret, value, caps)
	if ok then
		return secret
	end
	return Mecha.Secret(value)
end
local Aspect = Enum.SecretAspect

local function texture() return CreateFrame("Frame", nil, UIParent):CreateTexture() end
local function fontString()
	local text = CreateFrame("Frame", nil, UIParent):CreateFontString(nil, "ARTWORK", "GameFontNormal")
	text:SetPoint("CENTER")
	return text
end
local function statusBar() return CreateFrame("StatusBar", nil, UIParent) end

C.documented("widget.fontstring-text-aspect", ARGS .. "SimpleFontStringAPIDocumentation.lua SetText, GetText", function()
	local text = fontString()
	text:SetText("public")
	C.eq(text:GetText(), "public", "text before")
	C.eq(text:HasSecretAspect(Aspect.Text), false, "aspect before")
	C.allowed(function() text:SetText(S("hidden")) end, "SetText with a secret")
	assertSecret(text:GetText(), "GetText")
	C.eq(text:HasSecretAspect(Aspect.Text), true, "aspect after")
	C.eq(text:HasAnySecretAspect(), true, "HasAnySecretAspect")
	C.eq(C.contains(C.secureCall(text, "GetText"), "hidden"), true, "stored text")
end)

C.documented("widget.setformattedtext", ARGS .. "SimpleFontStringAPIDocumentation.lua SetFormattedText", function()
	local text = fontString()
	C.allowed(function() text:SetFormattedText("%d%%", S(42)) end, "SetFormattedText with a secret")
	assertSecret(text:GetText(), "GetText")
	C.eq(C.contains(C.secureCall(text, "GetText"), "42%"), true, "stored text")
end)

-- The client answers "0" for string.format. SetFormattedText itself was not measured with an invalid value.
C.inferred("widget.setformattedtext-invalid", "client:12.2.0.71601-probe1.json lib.string.format.bad", function()
	local text = fontString()
	C.allowed(function() text:SetFormattedText("%d", S("x")) end, "an invalid argument next to a secret")
	C.eq(C.secureCall(text, "GetText"), "0", "text shown for the invalid argument")
end)

C.documented("widget.settodefaults-clears-aspects", "doc:SimpleFrameScriptObjectAPIDocumentation.lua SetToDefaults", function()
	local text = fontString()
	text:SetText(S("hidden"))
	text:SetToDefaults()
	C.eq(text:HasSecretAspect(Aspect.Text), false, "aspect after SetToDefaults")
	assertNotSecret(text:GetText(), "GetText after SetToDefaults")
end)

C.inferred("widget.aspect-persists", "wiki:Secret Values (aspects); doc:SimpleFrameScriptObjectAPIDocumentation.lua SetToDefaults is the documented way to clear", function()
	local text = fontString()
	text:SetText(S("hidden"))
	text:SetText("public")
	assertSecret(text:GetText(), "GetText after a public SetText")
end)

C.inferred("widget.text-size-is-secret", "doc:SimpleScriptRegionAPIDocumentation.lua GetWidth SecretWhenAnchoringSecret; doc:SimpleFontStringAPIDocumentation.lua GetStringWidth", function()
	local text = fontString()
	text:SetText(S("hidden"))
	local ok, width = pcall(text.GetStringWidth, text)
	if ok and width ~= nil then
		assertSecret(width, "GetStringWidth would leak the length of the text")
	end
end)

-- Each row: id, doc file, object, setter call, getter call, aspect
for _, row in ipairs({
	{ "statusbar.SetValue", "SimpleStatusBarAPI", statusBar, function(b) b:SetValue(S(3, "Scalar")) end, function(b) return b:GetValue() end, "BarValue" },
	{ "statusbar.SetMinMaxValues", "SimpleStatusBarAPI", statusBar, function(b) b:SetMinMaxValues(0, S(9, "Scalar")) end, function(b) return (select(2, b:GetMinMaxValues())) end, "BarValue" },
	{ "statusbar.SetStatusBarColor", "SimpleStatusBarAPI", statusBar, function(b)
		b:SetStatusBarTexture("Interface\\Buttons\\WHITE8X8")
		b:SetStatusBarColor(S(0.5, "Color"), 0, 0)
	end, function(b) return (b:GetStatusBarColor()) end, "VertexColor" },
	{ "texture.SetVertexColor", "SimpleRegionAPI", texture, function(t) t:SetVertexColor(S(0.5, "Color"), 0, 0) end, function(t) return (t:GetVertexColor()) end, "VertexColor" },
	{ "texture.SetAlpha", "SimpleRegionAPI", texture, function(t) t:SetAlpha(S(0.5, "Color")) end, function(t) return t:GetAlpha() end, "Alpha" },
	{ "texture.SetAlphaFromBoolean", "SimpleRegionAPI", texture, function(t) t:SetAlphaFromBoolean(S(true, "Toggle"), 1, 0) end, function(t) return t:GetAlpha() end, "Alpha" },
	{ "texture.SetRotation", "SimpleTextureBaseAPI", texture, function(t) t:SetRotation(S(1, "Scalar")) end, function(t) return (t:GetRotation()) end, "Rotation" },
	{ "texture.SetTexCoord", "SimpleTextureBaseAPI", texture, function(t) t:SetTexCoord(0, S(0.5, "Scalar"), 0, 1) end, function(t) return (select(5, t:GetTexCoord())) end, "TexCoords" },
	{ "texture.SetDesaturation", "SimpleTextureBaseAPI", texture, function(t) t:SetDesaturation(S(1, "Scalar")) end, function(t) return t:GetDesaturation() end, "Desaturation" },
	{ "frame.SetAlpha", "SimpleFrameAPI", function() return CreateFrame("Frame", nil, UIParent) end, function(f) f:SetAlpha(S(0.5, "Color")) end, function(f) return f:GetAlpha() end, "Alpha" },
}) do
	local id, file, create, set, get, aspect = unpack(row)
	C.documented("widget." .. id, ARGS .. file .. "Documentation.lua SecretArgumentsAddAspect " .. aspect, function()
		local object = create()
		C.allowed(function() set(object) end, id)
		C.eq(object:HasSecretAspect(Aspect[aspect]), true, aspect .. " aspect")
		assertSecret(get(object), "value read back")
	end)
end

C.documented("widget.secret-value-is-applied", "wiki:Secret Values#Secret values (StatusBar:SetValue accepts secrets)", function()
	local b = statusBar()
	b:SetMinMaxValues(0, 10)
	b:SetValue(S(7, "Scalar"))
	C.eq(C.contains(C.secureCall(b, "GetValue"), 7), true, "the bar holds the secret value")
end)

-- Setters documented AllowedWhenUntainted: tainted secrets are refused and the object is unchanged.
for _, row in ipairs({
	{ "Button:SetText", "SimpleButtonAPI", function() return CreateFrame("Button", nil, UIParent, "UIPanelButtonTemplate") end, "SetText", "hidden" },
	{ "EditBox:SetText", "SimpleEditBoxAPI", function() return CreateFrame("EditBox", nil, UIParent, "InputBoxTemplate") end, "SetText", "hidden" },
	{ "Frame:SetShown", "SimpleFrameAPI", function() return CreateFrame("Frame", nil, UIParent) end, "SetShown", false },
	{ "Frame:SetWidth", "SimpleScriptRegionResizingAPI", function() return CreateFrame("Frame", nil, UIParent) end, "SetWidth", 50 },
	{ "Frame:SetPoint", "SimpleScriptRegionResizingAPI", function() return CreateFrame("Frame", nil, UIParent) end, "SetPoint", "CENTER" },
	{ "Frame:SetFrameLevel", "SimpleFrameAPI", function() return CreateFrame("Frame", nil, UIParent) end, "SetFrameLevel", 5 },
	{ "Frame:SetScale", "SimpleFrameAPI", function() return CreateFrame("Frame", nil, UIParent) end, "SetScale", 2 },
	{ "Slider:SetValue", "SimpleSliderAPI", function() return CreateFrame("Slider", nil, UIParent) end, "SetValue", 5 },
	{ "Texture:SetDesaturated", "SimpleTextureBaseAPI", texture, "SetDesaturated", true },
}) do
	local id, file, create, method, value = unpack(row, 1, 5)
	C.documented("widget.rejects." .. id, ARGS .. file .. "Documentation.lua SecretArguments AllowedWhenUntainted", function()
		local object = create()
		C.raises(function() object[method](object, S(value)) end, id .. " with a secret from tainted code")
		C.eq(object:HasAnySecretAspect(), false, "secret aspects after the refused call")
	end)
end

C.documented("widget.secure-code-may-pass-secrets", ARGS .. "SimpleFrameAPIDocumentation.lua SetShown", function()
	local frame = CreateFrame("Frame", nil, UIParent)
	C.secure("(...):SetShown(secretwrap(false))", frame)
	C.eq(frame:HasSecretAspect(Aspect.Shown), true, "Shown aspect")
	assertSecret(frame:IsShown(), "IsShown read by an addon")
end)

C.documented("widget.notallowed-rejects-secure-code", ARGS .. "SimpleFrameAPIDocumentation.lua CreateTexture SecretArguments NotAllowed", function()
	local ok = C.secure("local f = CreateFrame('Frame'); return (pcall(f.CreateTexture, f, secretwrap('MechaConfSecretName')))")
	C.eq(ok, false, "CreateTexture with a secret name from secure code succeeded")
	C.raises(function() CreateFrame("Frame"):CreateTexture(S("MechaConfSecretName")) end, "tainted caller")
end)

C.documented("widget.neversecret-argument", ARGS .. "SimpleStatusBarAPIDocumentation.lua SetValue interpolation NeverSecret", function()
	C.raises(function() statusBar():SetValue(1, S(0)) end, "a secret interpolation")
end)

C.documented("widget.anchoring-secret", "doc:SimpleScriptRegionAPIDocumentation.lua IsAnchoringSecret, GetWidth and GetLeft SecretWhenAnchoringSecret", function()
	local frame = CreateFrame("Frame", nil, UIParent)
	frame:SetSize(10, 10)
	frame:SetPoint("CENTER")
	C.eq(frame:IsAnchoringSecret(), false, "before")
	C.secure("(...):SetWidth(secretwrap(50))", frame)
	C.eq(frame:IsAnchoringSecret(), true, "after a secret width")
	assertSecret(frame:GetWidth(), "GetWidth")
	assertSecret(frame:GetLeft(), "GetLeft")
end)

C.inferred("widget.anchoring-secret-spreads", "doc:SimpleScriptRegionAPIDocumentation.lua GetLeft SecretWhenAnchoringSecret (its position would reveal the width)", function()
	local frame = CreateFrame("Frame", nil, UIParent)
	frame:SetSize(10, 10)
	frame:SetPoint("CENTER")
	local follower = CreateFrame("Frame", nil, UIParent)
	follower:SetSize(10, 10)
	follower:SetPoint("LEFT", frame, "RIGHT")
	C.secure("(...):SetWidth(secretwrap(50))", frame)
	assertSecret(follower:GetLeft(), "GetLeft of a frame anchored to it")
end)

C.inferred("widget.setscript-receives-secret", "wiki:Secret Values#Restrictions (passing to Lua functions is allowed)", function()
	local bar, seen = statusBar(), nil
	bar:SetMinMaxValues(0, 10)
	bar:SetScript("OnValueChanged", function(_, value) seen = issecretvalue(value) end)
	bar:SetValue(S(3, "Scalar"))
	C.eq(seen, true, "OnValueChanged value is secret")
end)

C.done()
