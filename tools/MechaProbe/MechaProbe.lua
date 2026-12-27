-- Runs small questions in the real client and stores the answers as text in MechaProbeDB.
-- It runs by itself, once in each new situation: every mix of instance type, difficulty, Mythic+, combat, encounter, PvP match and
-- target. /mechaprobe runs it again, together with the questions that do not depend on the situation (the other files).
local addonName, probe = ...
local results

local function describe(value)
	if issecretvalue(value) then return "<secret " .. type(value) .. ">" end
	local kind = type(value)
	if kind == "string" then return ("%q"):format(value) end
	if kind == "number" or kind == "boolean" or kind == "nil" then return tostring(value) end
	if kind == "table" and issecrettable and issecrettable(value) then return "<secret table>" end
	return "<" .. kind .. ">"
end

local function finish(ok, ...)
	local parts = {}
	for i = 1, select("#", ...) do parts[i] = describe((select(i, ...))) end
	return (ok and "ok: " or "ERROR: ") .. table.concat(parts, ", ")
end

-- Stores the results of fn, or its error.
local function ask(name, fn, ...) results[name] = finish(pcall(fn, ...)) end

-- For answers that come later: call this now, and what it returns before the later `ask`.
local function remember()
	local mine = results
	return function() results = mine end
end

local CAPS = { Scalar = 2, Index = 4, Format = 8, Toggle = 16, Color = 32, Asset = 64 }
local holder = CreateFrame("Frame")
holder:Hide()
local function texture() return holder:CreateTexture() end
local function fontString() return holder:CreateFontString(nil, "ARTWORK", "GameFontNormal") end
local function bar() return CreateFrame("StatusBar", nil, holder) end

-- The other files add their questions: `parts` for each situation, `once` for /mechaprobe.
probe.ask, probe.remember, probe.holder, probe.texture, probe.fontString, probe.bar = ask, remember, holder, texture, fontString, bar
probe.describe = describe
probe.parts, probe.once = {}, {}

local function secrets()
	ask("wrap.type", function() return secretwrap(5), type(secretwrap(5)), issecretvalue(secretwrap(5)) end)
	ask("wrap.nil", function() return secretwrap(nil) end)
	ask("caps.enum", function() return Enum.SecretCapability and Enum.SecretCapability.Scalar, Enum.SecretTag and "has SecretTag" end)
	ask("caps.query.addon", function() return hasallsecretcaps(secretwrapwithcaps(2, 5), 2), hasanysecretcaps(secretwrapwithcaps(2, 5), 8) end)
	ask("caps.query.public", function() return hasallsecretcaps(5, 2), hasanysecretcaps(5, 2) end)
	ask("caps.secretwrap.any", function() return hasanysecretcaps(secretwrap(5), 126), hasanysecretcaps(secretwrap("a"), 126), hasanysecretcaps(secretwrap(true), 126) end)
	for name, bit in pairs(CAPS) do
		ask("caps.valid." .. name, function()
			return hasallsecretcaps(secretwrapwithcaps(bit, 5), bit), hasallsecretcaps(secretwrapwithcaps(bit, "a"), bit),
				hasallsecretcaps(secretwrapwithcaps(bit, true), bit)
		end)
	end
	ask("caps.rewrap", function() return hasallsecretcaps(secretwrapwithcaps(8, secretwrapwithcaps(2, 5)), 8) end)
	ask("caps.kept.add", function() return hasallsecretcaps(secretwrapwithcaps(126, 5) .. "", 8) end)

	local five, text, yes = secretwrap(5), secretwrap("abc"), secretwrap(true)
	ask("op.concat", function() return "a" .. text end)
	ask("op.add", function() return five + 1 end)
	ask("op.equal", function() return five == 5 end)
	ask("op.less", function() return five < 6 end)
	ask("op.length", function() return #text end)
	ask("op.test.number", function() if five then return "true branch" end end)
	ask("op.test.boolean", function() if yes then return "true branch" end end)
	ask("op.not.number", function() return not five end)
	ask("op.key.read", function() return ({})[five] end)
	ask("op.key.write", function() local t = {}; t[five] = 1; return "written" end)
	ask("op.index", function() return text.len end)

	for name, call in pairs({
		tostring = function() return tostring(five) end, tonumber = function() return tonumber(text) end,
		["string.format"] = function() return string.format("%d", five) end,
		["string.format.bad"] = function() return string.format("%d", text) end,
		["string.format.public-bad"] = function() return string.format("%d", "x") end,
		["string.len"] = function() return string.len(text) end, ["string.sub"] = function() return string.sub(text, 1, 1) end,
		["string.join"] = function() return string.join(",", "a", text) end, strsplit = function() return strsplit("b", text) end,
		["table.concat"] = function() return table.concat({ "a", text }) end,
		["math.floor"] = function() return math.floor(secretwrap(1.5)) end, ["math.max"] = function() return math.max(five, 1) end,
		["bit.band"] = function() return bit.band(five, 1) end, rawequal = function() return rawequal(five, five) end,
		select = function() return select(five, 1, 2, 3, 4, 5) end, unpack = function() return unpack({ five, text }) end,
		["table.insert"] = function() local t = {}; table.insert(t, five); return t[1], #t end,
		["pairs.value"] = function() local out; for _, v in pairs({ a = five }) do out = v end; return out end,
		error = function() error(text) end, assert = function() return assert(yes) end,
		scrubsecretvalues = function() return scrubsecretvalues(five, 1) end, canaccessvalue = function() return canaccessvalue(five), canaccessvalue(1) end,
	}) do ask("lib." .. name, call) end
end

local function consumers()
	local function each(name, value, call)
		ask("use." .. name .. ".public", call, value)
		ask("use." .. name .. ".none", call, secretwrap(value))
		for cap, bit in pairs(CAPS) do ask("use." .. name .. "." .. cap, call, secretwrapwithcaps(bit, value)) end
	end
	each("StatusBar.SetValue", 3, function(v) local b = bar(); b:SetMinMaxValues(0, 10); b:SetValue(v); return b:GetValue() end)
	each("Texture.SetAlpha", 0.5, function(v) local t = texture(); t:SetAlpha(v); return t:GetAlpha() end)
	each("Texture.SetVertexColor", 0.5, function(v) local t = texture(); t:SetVertexColor(v, 0, 0); return t:GetVertexColor() end)
	each("Texture.SetTexture", 135987, function(v) local t = texture(); t:SetTexture(v); return t:GetTexture() end)
	each("Frame.SetAlphaFromBoolean", true, function(v) holder:SetAlphaFromBoolean(v, 1, 0); local a = holder:GetAlpha(); holder:SetToDefaults(); holder:Hide(); return a end)
	each("FontString.SetText", "abc", function(v) local f = fontString(); f:SetText(v); return f:GetText() end)
	each("FontString.SetFormattedText", 5, function(v) local f = fontString(); f:SetFormattedText("%d", v); return f:GetText() end)
	each("Frame.SetScale", 1, function(v) local f = CreateFrame("Frame", nil, holder); f:SetScale(v); return f:GetScale() end)
	each("Frame.SetWidth", 10, function(v) local f = CreateFrame("Frame", nil, holder); f:SetWidth(v); return f:GetWidth() end)
	each("AbbreviateNumbers", 12345, function(v) return AbbreviateNumbers(v) end)

	ask("widget.text-size", function() local f = fontString(); f:SetText(secretwrap("abc")); return f:GetStringWidth(), f:GetWidth(), f:GetHeight() end)
	ask("widget.anchored-to-secret", function()
		local f, other = fontString(), CreateFrame("Frame", nil, holder)
		f:SetPoint("LEFT", UIParent); f:SetText(secretwrap("abc"))
		other:SetSize(5, 5); other:SetPoint("LEFT", f, "RIGHT")
		return other:GetLeft(), other:GetWidth()
	end)
	ask("widget.after-public-text", function() local f = fontString(); f:SetText(secretwrap("abc")); f:SetText("abc"); return f:GetText(), f:GetStringWidth() end)
	ask("widget.after-ClearText", function() local f = fontString(); f:SetText(secretwrap("abc")); f:ClearText(); f:SetText("abc"); return f:GetText(), f:GetStringWidth() end)
	ask("widget.OnValueChanged", function()
		local b, got = bar()
		b:SetMinMaxValues(0, 10)
		b:SetScript("OnValueChanged", function(_, value) got = value end)
		b:SetValue(secretwrapwithcaps(2, 3))
		return got
	end)
end

local function taint()
	ask("taint.addon", function() return issecure(), issecurevariable(_G, addonName .. "Global") end)
	ask("taint.securecall", function() return securecall(issecure), securecallfunction(issecure) end)
	ask("taint.coroutine", function() return coroutine.wrap(function() return issecure() end)() end)
	ask("taint.loadstring", function() return loadstring("return issecure()")() end)
	-- Blizzard code that calls an addon and then sets a variable: is that variable tainted?
	ask("taint.after-callback", function()
		local target = {}
		local mixin = CreateFromMixins(CallbackRegistryMixin)
		mixin:OnLoad(); mixin:SetUndefinedEventsAllowed(true)
		mixin:RegisterCallback("Probe", function() end, target)
		mixin:TriggerEvent("Probe")
		return issecurevariable(mixin, "callbackTables")
	end)
end

local PAIRS = { UnitIsUnit = true, UnitCanAttack = true, UnitReaction = true, UnitThreatSituation = true }

local function units()
	for _, unit in ipairs({ "player", "target", "pet", "party1", "raid1", "boss1", "nameplate1", "arena1", "targettarget" }) do
		if UnitExists(unit) then
			for _, name in ipairs({ "UnitName", "UnitGUID", "UnitClass", "UnitLevel", "UnitHealth", "UnitHealthMax", "UnitHealthPercent", "UnitPower",
				"UnitPowerMax", "UnitPowerType", "UnitIsUnit", "UnitCanAttack", "UnitReaction", "UnitClassification", "UnitCastingInfo", "UnitChannelInfo",
				"UnitThreatSituation", "UnitGetTotalAbsorbs", "UnitAffectingCombat", "UnitIsDeadOrGhost", "UnitGroupRolesAssigned" }) do
				if _G[name] then ask("unit." .. unit .. "." .. name, _G[name], unit, PAIRS[name] and "player" or nil) end
			end
			for _, filter in ipairs({ "HELPFUL", "HARMFUL" }) do
				local ok, aura = pcall(C_UnitAuras.GetAuraDataByIndex, unit, 1, filter)
				if ok and type(aura) == "table" then
					for key, value in pairs(aura) do results["aura." .. unit .. "." .. filter .. "." .. key] = describe(value) end
				else
					results["aura." .. unit .. "." .. filter] = finish(ok, aura)
				end
			end
		end
	end
	ask("cooldown.gcd", function()
		local info = C_Spell.GetSpellCooldown(61304)
		return info.startTime, info.duration, info.isEnabled, info.modRate
	end)
	-- What the client itself says is secret now.
	for _, name in ipairs({ "HasSecretRestrictions", "ShouldAurasBeSecret", "ShouldCooldownsBeSecret", "ShouldUnitStatsBeSecret" }) do ask("secrets." .. name, C_Secrets[name]) end
	for _, unit in ipairs({ "player", "target", "party1", "boss1", "nameplate1" }) do
		if UnitExists(unit) then
			for _, name in ipairs({ "ShouldUnitHealthMaxBeSecret", "ShouldUnitIdentityBeSecret", "ShouldUnitPowerBeSecret", "ShouldUnitPowerMaxBeSecret",
				"ShouldUnitSpellCastingBeSecret", "ShouldUnitThreatStateBeSecret" }) do ask("secrets." .. unit .. "." .. name, C_Secrets[name], unit) end
			ask("secrets." .. unit .. ".ShouldUnitComparisonBeSecret", C_Secrets.ShouldUnitComparisonBeSecret, unit, "player")
			ask("secrets." .. unit .. ".CanCompareUnitTokens", C_Secrets.CanCompareUnitTokens, unit, "player")
		end
	end
	for name, power in pairs(Enum.PowerType) do
		ask("power." .. name, function() return C_Secrets.GetPowerTypeSecrecy(power), UnitPower("player", power), UnitPowerMax("player", power) end)
	end
	for name, restriction in pairs(Enum.AddOnRestrictionType) do
		ask("restriction." .. name, function()
			return C_RestrictedActions.IsAddOnRestrictionActive(restriction), C_RestrictedActions.GetAddOnRestrictionState(restriction)
		end)
	end
	ask("state", function() return InCombatLockdown(), IsInInstance() end)
end

local CVARS = { "uiScale", "useUiScale", "Sound_EnableAllSound", "Sound_EnableSFX", "Sound_EnableMusic", "Sound_EnableAmbience", "Sound_EnableDialog",
	"Sound_MasterVolume", "Sound_SFXVolume", "Sound_MusicVolume", "Sound_AmbienceVolume", "Sound_DialogVolume" }

local function display()
	ask("screen.physical", GetPhysicalScreenSize)
	ask("screen.size", function() return GetScreenWidth(), GetScreenHeight() end)
	ask("screen.uiparent", function() return UIParent:GetWidth(), UIParent:GetHeight(), UIParent:GetScale(), UIParent:GetEffectiveScale() end)
	for _, name in ipairs(CVARS) do ask("cvar." .. name, function() return C_CVar.GetCVar(name), C_CVar.GetCVarDefault(name) end) end
	-- Measured with a visible parent at scale 1, as text is sized in whole pixels.
	for _, font in ipairs({ "Fonts\\FRIZQT__.TTF", "Fonts\\ARIALN.TTF" }) do
		for _, size in ipairs({ 9, 10, 12, 14, 18, 24 }) do
			for _, flags in ipairs({ "", "OUTLINE" }) do
				ask(("font.%s.%d.%s"):format(font:match("([%w_]+)%.TTF"), size, flags), function()
					local f = UIParent:CreateFontString()
					f:SetFont(font, size, flags)
					f:SetText("The quick brown fox 0123456789")
					local width, height, line = f:GetStringWidth(), f:GetStringHeight(), f:GetLineHeight()
					f:Hide()
					return width, height, line
				end)
			end
		end
	end
end

-- Strata and levels: what is inherited, what is kept, and what "fixed" stops.
local function layers()
	local function frame(parent) return CreateFrame("Frame", nil, parent) end
	local function strata(f) return f:GetFrameStrata(), f:HasFixedFrameStrata() end
	local function level(f) return f:GetFrameLevel(), f:HasFixedFrameLevel() end
	local function parent() local f = frame(holder); f:SetFrameStrata("DIALOG"); f:SetFrameLevel(40); return f end

	ask("layers.set-strata-fixes", function() local f = frame(holder); f:SetFrameStrata("TOOLTIP"); return strata(f) end)
	ask("layers.strata-then-parent", function() local f = frame(holder); f:SetFrameStrata("TOOLTIP"); f:SetParent(parent()); return strata(f) end)
	ask("layers.fixed-strata-then-parent", function()
		local f = frame(holder); f:SetFrameStrata("TOOLTIP"); f:SetFixedFrameStrata(true); f:SetParent(parent()); return strata(f)
	end)
	ask("layers.parent-strata-later", function() local p = parent(); local f = frame(p); f:SetFrameStrata("TOOLTIP"); p:SetFrameStrata("LOW"); return strata(f) end)
	ask("layers.set-fixed-strata", function() local f = frame(holder); f:SetFixedFrameStrata(true); f:SetFrameStrata("TOOLTIP"); return strata(f) end)
	ask("layers.set-fixed-level", function() local f = frame(holder); f:SetFixedFrameLevel(true); f:SetFrameLevel(77); return level(f) end)
	ask("layers.level-then-parent", function() local f = frame(holder); f:SetFrameLevel(77); f:SetParent(parent()); return level(f) end)
	ask("layers.fixed-level-then-parent", function()
		local f = frame(holder); f:SetFrameLevel(77); f:SetFixedFrameLevel(true); f:SetParent(parent()); return level(f)
	end)
	ask("layers.parent-level-later", function() local p = parent(); local f = frame(p); f:SetFrameLevel(77); p:SetFrameLevel(50); return level(f) end)
	ask("layers.parent-level-later-fixed", function()
		local p = parent(); local f = frame(p); f:SetFrameLevel(77); f:SetFixedFrameLevel(true); p:SetFrameLevel(50); return level(f)
	end)
	ask("layers.minimap", function() return Minimap:GetFrameStrata(), level(Minimap) end)

	ask("portrait.texture", function() local t = texture(); SetPortraitTexture(t, "player"); return t:GetTexture(), t:GetTextureFileID(), t:GetAtlas() end)
	ask("portrait.coords", function()
		local t = texture(); t:SetTexCoord(0.1, 0.9, 0.1, 0.9); SetPortraitTexture(t, "player"); return t:GetTexCoord()
	end)
	local twelve = secretwrap("12")
	ask("numeric-string.tonumber", function() return tonumber(twelve) end)
	ask("numeric-string.add", function() return twelve + 1 end)
	ask("numeric-string.floor", function() return math.floor(twelve) end)
	ask("numeric-string.format", function() return string.format("%d", twelve) end)
	ask("format.widget-bad", function() local f = fontString(); f:SetFormattedText("%d", secretwrap("x")); return f:GetText() end)

	-- What a new parent does to the levels below the frame, and to frames that had none.
	ask("levels.child-of-reparented", function()
		local f = CreateFrame("Frame"); local child = frame(f); child:SetFrameLevel(0)
		local before, own = f:GetFrameLevel(), child:GetFrameLevel()
		f:SetParent(holder)
		return before, own, f:GetFrameLevel(), child:GetFrameLevel()
	end)
	ask("levels.high-child-of-reparented", function()
		local f = frame(holder); local child = frame(f); child:SetFrameLevel(30)
		local fixed = frame(f); fixed:SetFrameLevel(30); fixed:SetFixedFrameLevel(true); local below = frame(fixed)
		f:SetParent(parent())
		return f:GetFrameLevel(), child:GetFrameLevel(), fixed:GetFrameLevel(), below:GetFrameLevel()
	end)
	ask("levels.below-fixed", function()
		local p = parent(); local fixed = frame(p); fixed:SetFrameLevel(60); fixed:SetFixedFrameLevel(true); local below = frame(fixed)
		p:SetFrameLevel(50)
		return fixed:GetFrameLevel(), below:GetFrameLevel()
	end)
	ask("levels.lowered-below-zero", function()
		local p = parent(); local f = frame(p); f:SetFrameLevel(10); p:SetFrameLevel(5); local low = f:GetFrameLevel(); p:SetFrameLevel(40)
		return low, f:GetFrameLevel()
	end)

	-- The size of a texture that was given none, or only one side. The icon file is 64 x 64.
	-- Files load in the background, so each is asked again later. They are visible until then, but too faint to notice.
	local later, corner = {}, CreateFrame("Frame", nil, UIParent)
	corner:SetSize(1, 1); corner:SetPoint("BOTTOMLEFT"); corner:SetAlpha(0.01)
	local function sizeOf(t)
		local left, bottom, width, height = t:GetRect()
		return t:GetWidth(), t:GetHeight(), left and width, bottom and height
	end
	local function sized(name, setup, file)
		ask("natural." .. name, function()
			local box = frame(corner); box:SetSize(200, 30); box:SetPoint("CENTER", UIParent)
			local t = box:CreateTexture(); setup(t, box, file)
			later[name] = t
			return sizeOf(t)
		end)
	end
	local ICON = "Interface\\Icons\\INV_Misc_QuestionMark"
	sized("center", function(t, _, file) t:SetTexture(file); t:SetPoint("CENTER") end, ICON)
	sized("no-anchor", function(t, _, file) t:SetTexture(file) end, ICON)
	sized("left-right", function(t, _, file) t:SetTexture(file); t:SetPoint("LEFT"); t:SetPoint("RIGHT") end, ICON)
	sized("left-right-sliced", function(t, _, file)
		t:SetTexture(file); t:SetTextureSliceMargins(2, 10, 2, 10); t:SetPoint("LEFT"); t:SetPoint("RIGHT")
	end, ICON)
	sized("width-only", function(t, _, file) t:SetTexture(file); t:SetWidth(20); t:SetPoint("CENTER") end, ICON)
	sized("texcoord", function(t, _, file) t:SetTexture(file); t:SetTexCoord(0, 0.5, 0, 0.5); t:SetPoint("CENTER") end, ICON)
	sized("cleared", function(t, _, file) t:SetTexture(file); t:SetPoint("CENTER"); t:SetTexture(nil) end, ICON)
	sized("no-file", function(t) t:SetPoint("CENTER") end)
	sized("color", function(t) t:SetColorTexture(1, 1, 1); t:SetPoint("CENTER") end)
	sized("atlas", function(t) t:SetAtlas("common-icon-checkmark"); t:SetPoint("CENTER") end)
	sized("left-right-atlas", function(t) t:SetAtlas("common-icon-checkmark"); t:SetPoint("LEFT"); t:SetPoint("RIGHT") end)
	sized("four-anchors", function(t, _, file) t:SetTexture(file); t:SetAllPoints() end, ICON)
	sized("atlas-size", function(t) t:SetAtlas("common-icon-checkmark", true); t:SetPoint("CENTER") end)

	-- Font objects: what a font takes from the one it inherits, at once and later.
	local fontNumber = 0
	local function font(from) fontNumber = fontNumber + 1; local f = CreateFont("MechaProbeFont" .. fontNumber); if from then f:SetFontObject(from) end; return f end
	local FRIZ, ARIAL = "Fonts\\FRIZQT__.TTF", "Fonts\\ARIALN.TTF"
	local function path(f) local file, size, flags = f:GetFont(); return file and file:match("([%w_]+)%.[%w]+$"), size, flags end
	local function base() local f = font(); f:SetFont(FRIZ, 12, ""); f:SetTextColor(1, 0, 0); return f end
	ask("fonts.SetFont-returns", function() return font():SetFont(FRIZ, 12, "") end)
	ask("fonts.new", function() local f = font(); return path(f) end)
	ask("fonts.child", function() local b = base(); local c = font(b); return c:GetFontObject() == b, path(c) end)
	ask("fonts.parent-changed", function() local b = base(); local c = font(b); b:SetFont(ARIAL, 20, "OUTLINE"); return path(c) end)
	ask("fonts.parent-colour-changed", function() local b = base(); local c = font(b); b:SetTextColor(0, 1, 0); return c:GetTextColor() end)
	ask("fonts.own-font-then-parent", function() local b = base(); local c = font(b); c:SetFont(FRIZ, 9, ""); b:SetFont(ARIAL, 20, "OUTLINE"); return c:GetFontObject() == b, path(c) end)
	ask("fonts.own-colour-then-parent", function() local b = base(); local c = font(b); c:SetTextColor(0, 0, 1); b:SetTextColor(0, 1, 0); b:SetFont(ARIAL, 20, ""); return c:GetTextColor() end)
	ask("fonts.own-colour-keeps-font-link", function() local b = base(); local c = font(b); c:SetTextColor(0, 0, 1); b:SetFont(ARIAL, 20, ""); return path(c) end)
	ask("fonts.string-of-child", function() local b = base(); local s = holder:CreateFontString(nil, "ARTWORK", font(b):GetName()); b:SetFont(ARIAL, 20, "OUTLINE"); return path(s) end)
	ask("fonts.xml-parent", function()
		local parentFont = GameTooltipText:GetFontObject()
		return parentFont and parentFont:GetName(), GameFontNormalSmall:GetFontObject() and GameFontNormalSmall:GetFontObject():GetName()
	end)
	ask("fonts.edit-box", function()
		local b = base(); local e = CreateFrame("EditBox", nil, holder); e:SetAutoFocus(false); e:SetFontObject(b)
		b:SetFont(ARIAL, 20, "OUTLINE"); b:SetTextColor(0, 1, 0)
		local file, size, flags = path(e)
		return file, size, flags, e:GetTextColor()
	end)
	ask("fonts.CopyFontObject", function() local b = base(); local c = font(); c:CopyFontObject(b); b:SetFont(ARIAL, 20, ""); return c:GetFontObject() == nil, path(c) end)

	-- A child's own alpha while and after an animation changes its parent's. Shown, but too faint and small to notice.
	local mine = results
	local page = CreateFrame("Frame", nil, UIParent)
	page:SetSize(1, 1)
	page:SetPoint("BOTTOMLEFT")
	local child = frame(page)
	child:SetAlpha(0.4)
	local group = page:CreateAnimationGroup()
	local fade = group:CreateAnimation("Alpha")
	fade:SetFromAlpha(0); fade:SetToAlpha(1); fade:SetDuration(0.5)
	local function look(name)
		results = mine
		ask(name, function() return child:GetAlpha(), child:GetEffectiveAlpha(), page:GetAlpha(), page:GetEffectiveAlpha() end)
	end
	look("alpha.before")
	group:Play()
	C_Timer.After(0.25, function() look("alpha.during") end)
	C_Timer.After(1, function()
		look("alpha.after"); page:Hide()
		for name, t in pairs(later) do ask("natural-loaded." .. name, sizeOf, t) end
		corner:Hide()
	end)
end

-- Which points give a frame a place, what a point without a target refers to, and what ignoring the parent's alpha means.
local function places()
	local screen = UIParent
	local function frame(parent) return CreateFrame("Frame", nil, parent or screen) end
	local function sized(f, ...) f:SetSize(20, 10); f:SetPoint(...); return f end
	local function placed(f) return f:GetRect() ~= nil, f:IsRectValid() end
	-- Off the middle of the screen, so that a distance tells what a point refers to.
	local function moved() return sized(frame(), "CENTER", screen, "CENTER", 100, 50) end
	local function from(f, target) return Round(f:GetLeft() - target:GetLeft()), Round(f:GetBottom() - target:GetBottom()) end

	ask("points.nil-target", function() local p = moved(); local f = frame(p); f:SetSize(5, 5); f:SetPoint("BOTTOMLEFT", nil, "BOTTOMLEFT", 3, 2); return from(f, p) end)
	ask("points.nil-target.GetPoint", function() local p = moved(); local f = frame(p); f:SetPoint("LEFT", nil, "LEFT", 3, 2); local _, target = f:GetPoint(); return target == p, target end)
	ask("points.nil-target.no-parent", function() local f = CreateFrame("Frame"); f:SetSize(5, 5); f:SetPoint("BOTTOMLEFT", nil, "BOTTOMLEFT", 3, 2); return from(f, WorldFrame) end)
	ask("points.nil-all", function() local p = moved(); local f = frame(p); f:SetAllPoints(nil); return from(f, p) end)
	ask("points.parent-without-points", function() return placed(sized(frame(frame()), "CENTER", screen)) end)
	ask("points.on-frame-without-points", function() return placed(sized(frame(), "CENTER", frame())) end)
	ask("points.frame-without-size", function() local f = frame(); f:SetPoint("CENTER"); return placed(f) end)
	ask("points.on-frame-without-size", function() local f = frame(); f:SetPoint("CENTER"); return placed(sized(frame(), "CENTER", f)) end)
	ask("points.on-frame-with-one-side", function() local f = frame(); f:SetPoint("CENTER"); f:SetWidth(20); return placed(sized(frame(), "CENTER", f)) end)
	ask("points.one-usable", function() local f = sized(frame(), "LEFT", frame()); f:SetPoint("TOP", screen); return placed(f) end)

	ask("ignored-alpha.frame", function()
		local p = frame(); p:SetAlpha(0); local f = frame(p); f:SetIgnoreParentAlpha(true); f:SetAlpha(0.5); local below = frame(f)
		return f:IsVisible(), f:GetEffectiveAlpha(), below:GetEffectiveAlpha()
	end)
	ask("ignored-alpha.hidden-parent", function() local p = frame(); p:Hide(); local f = frame(p); f:SetIgnoreParentAlpha(true); return f:IsVisible(), f:GetEffectiveAlpha() end)
	ask("ignored-alpha.texture", function() local t = frame():CreateTexture(); t:SetIgnoreParentAlpha(true); return t:IsIgnoringParentAlpha() end)

end

-- Does the mouse find a frame whose parent has no place? It covers the screen for a moment, without a picture and without taking clicks.
function probe.once.mouse()
	if InCombatLockdown() then return end
	local resume, cover = remember(), CreateFrame("Frame", nil, CreateFrame("Frame", nil, UIParent))
	cover:SetFrameStrata("TOOLTIP"); cover:SetAllPoints(UIParent)
	cover:EnableMouse(false); cover:EnableMouseMotion(true); cover:SetPropagateMouseMotion(true)
	C_Timer.After(0.2, function()
		resume()
		ask("points.parent-without-points.mouse", function() return cover:IsMouseOver(), tContains(GetMouseFoci(), cover) end)
		cover:Hide()
	end)
end

-- What docs/SECRETS.md had left to check in the game.
local function open()
	ask("open.tonumber", function() return tonumber(secretwrap(5)) end)
	ask("open.extra-argument", function() return CreateFrame("Frame", nil, holder):SetScale(1, secretwrap(2)) end)
	ask("open.next", function() return next(secretwrap({})) end)
	ask("open.pairs", function() for key in pairs(secretwrap({ a = 1 })) do return key end end)
	ask("open.table-equals-itself", function() local t = secretwrap({}); return t == t end)
	ask("open.table-equals-nil", function() return secretwrap({}) == nil end)
	ask("open.charge-duration", function()
		local bank = Enum.SpellBookSpellBank.Player
		for line = 1, C_SpellBook.GetNumSpellBookSkillLines() do
			local info = C_SpellBook.GetSpellBookSkillLineInfo(line)
			for slot = info.itemIndexOffset + 1, info.itemIndexOffset + info.numSpellBookItems do
				local _, _, spell = C_SpellBook.GetSpellBookItemType(slot, bank)
				if spell and C_Spell.GetSpellCharges(spell) then return C_Spell.GetSpellChargeDuration(secretwrap(spell)):GetStartTime() end
			end
		end
		return "no spell with charges"
	end)
	ask("open.tooltip-line", function()
		local tooltip = CreateFrame("GameTooltip", "MechaProbeTooltip", holder, "GameTooltipTemplate")
		tooltip:SetOwner(UIParent, "ANCHOR_NONE")
		tooltip:AddLine(secretwrap("a"))
		return tooltip:NumLines(), tooltip:GetLeftLine(1):GetText()
	end)
	local ok, data = pcall(C_TooltipInfo.GetSpellByID, secretwrap(19750))
	if ok and type(data) == "table" and not (issecrettable and issecrettable(data)) then
		for key, value in pairs(data) do results["open.tooltip-info." .. tostring(key)] = describe(value) end
	else
		results["open.tooltip-info"] = finish(ok, data)
	end
end

local function active(name)
	local ok, value = pcall(C_RestrictedActions.IsAddOnRestrictionActive, Enum.AddOnRestrictionType[name])
	return ok and not issecretvalue(value) and value
end

local function situation()
	local _, kind, difficulty, difficultyName = GetInstanceInfo()
	local parts = { kind .. (difficulty ~= 0 and ("-%d-%s"):format(difficulty, difficultyName) or "") }
	for _, name in ipairs({ "Combat", "Encounter", "ChallengeMode", "PvPMatch", "Map", "Chat" }) do
		if active(name) then parts[#parts + 1] = name end
	end
	if UnitExists("target") then 
		local isPlayer = UnitIsPlayer("target")
		parts[#parts + 1] = issecretvalue(isPlayer) and "target" or isPlayer and "target player" or "target creature"
	end
	return table.concat(parts, "+")
end

local function database()
	local version, build, _, interface = GetBuildInfo()
	if not MechaProbeDB or MechaProbeDB.version ~= 4 then MechaProbeDB = { version = 4, runs = {}, moments = {} } end
	MechaProbeDB.client = ("%s.%s (%s)"):format(version, build, interface)
	return MechaProbeDB
end

for name, part in pairs({ secrets = secrets, consumers = consumers, taint = taint, units = units, display = display, layers = layers, places = places, open = open }) do probe.parts[name] = part end

local function attempt(name, part)
	local ok, message = pcall(part)
	if not ok then results["FAILED." .. name] = describe(message) end
end

-- Answers that come later hold back the last message: call the function that this returns when they are there.
local pending = 0
function probe.wait()
	pending = pending + 1
	return function()
		pending = pending - 1
		if pending == 0 then print("Mecha Probe: finished. /reload saves the answers.") end
	end
end

local function run(force)
	local runs, key = database().runs, situation()
	if runs[key] and not force then return end
	results = {}
	runs[key] = results
	for name, part in pairs(probe.parts) do attempt(name, part) end
	-- One after another, so that no frame takes long.
	local done = force and probe.wait()
	local resume, delay = remember(), 0
	for name, part in pairs(force and probe.once or {}) do
		delay = delay + 0.1
		C_Timer.After(delay, function() resume(); attempt(name, part) end)
	end
	if done then C_Timer.After(delay + 0.1, done) end
	local count = 0
	for _ in pairs(results) do count = count + 1 end
	print(("Mecha Probe: %d answers for \"%s\". %s"):format(count, key, force and "Please wait, more follow." or "Saved at the next /reload or logout."))
end

-- Checks the situation again shortly after a change; several changes at once cause one check.
local waiting
local function check(delay)
	if waiting then return end
	waiting = true
	C_Timer.After(delay, function() waiting = false; run(false) end)
end

-- What is true at the very moment of an event, and what its arguments are. The first of each kind per situation is kept.
local function moment(event, ...)
	local moments = database().moments
	local key = event .. " in " .. situation()
	if moments[key] then return end
	results = {}
	moments[key] = results
	ask("arguments", function(...) return ... end, ...)
	ask("lockdown", function() return InCombatLockdown(), UnitAffectingCombat("player") end)
	for name, restriction in pairs(Enum.AddOnRestrictionType) do ask("restriction." .. name, C_RestrictedActions.GetAddOnRestrictionState, restriction) end
	local unit = ...
	if type(unit) == "string" and not issecretvalue(unit) and event:find("^UNIT_SPELLCAST") then
		ask("cast", UnitCastingInfo, unit)
		ask("channel", UnitChannelInfo, unit)
	end
	if event == "UNIT_SPELLCAST_SUCCEEDED" and unit == "player" then
		local _, _, spell = ...
		if issecretvalue(spell) then return end
		C_Timer.After(0.3, function()
			results = moments[key]
			ask("cooldown", function() local c = C_Spell.GetSpellCooldown(spell); return c.startTime, c.duration, c.isEnabled, c.modRate, c.isOnGCD end)
			ask("charges", function() local c = C_Spell.GetSpellCharges(spell); if c then return c.currentCharges, c.maxCharges, c.cooldownStartTime end end)
			ask("secrecy", function() return C_Secrets.GetSpellCooldownSecrecy(spell), C_Secrets.ShouldSpellCooldownBeSecret(spell) end)
		end)
	end
end

local MOMENTS = { "PLAYER_REGEN_DISABLED", "PLAYER_REGEN_ENABLED", "ENCOUNTER_START", "ENCOUNTER_END", "CHALLENGE_MODE_START", "CHALLENGE_MODE_COMPLETED",
	"ADDON_RESTRICTION_STATE_CHANGED", "UNIT_SPELLCAST_START", "UNIT_SPELLCAST_CHANNEL_START", "UNIT_SPELLCAST_SUCCEEDED" }
local events = CreateFrame("Frame")
for _, event in ipairs(MOMENTS) do events:RegisterEvent(event) end
events:RegisterEvent("PLAYER_ENTERING_WORLD")
events:RegisterEvent("PLAYER_TARGET_CHANGED")
events:SetScript("OnEvent", function(_, event, ...)
	if event == "PLAYER_ENTERING_WORLD" then check(5) return end
	if event == "PLAYER_LOGOUT" then return end
	if event ~= "PLAYER_TARGET_CHANGED" then moment(event, ...) end
	if not event:find("^UNIT_") then check(2) end
end)

SLASH_MECHAPROBE1 = "/mechaprobe"
SlashCmdList.MECHAPROBE = function(words)
	-- "short" leaves out the look at every spell of the game, which takes ten seconds.
	local all = probe.once.spellFlags
	if words == "short" then probe.once.spellFlags = nil end
	run(true)
	probe.once.spellFlags = all
	probe.afterSlash()
	-- Does a variable become secure again when Blizzard's code assigns it after an addon did? Opening the chat to type /reload
	-- assigns this one. The value stays the same, and the reload ends the taint.
	local mine = results
	ask("slot.before", issecurevariable, "LAST_ACTIVE_CHAT_EDIT_BOX")
	_G.LAST_ACTIVE_CHAT_EDIT_BOX = _G.LAST_ACTIVE_CHAT_EDIT_BOX
	ask("slot.after-addon", issecurevariable, "LAST_ACTIVE_CHAT_EDIT_BOX")
	events:RegisterEvent("PLAYER_LOGOUT")
	events:HookScript("OnEvent", function(_, event)
		if event ~= "PLAYER_LOGOUT" then return end
		results = mine
		ask("slot.after-chat", issecurevariable, "LAST_ACTIVE_CHAT_EDIT_BOX")
	end)
end
