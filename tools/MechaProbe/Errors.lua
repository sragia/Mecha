-- Error texts, call stacks, locals, where things were created, and which point a window gets when it is dropped.
-- Asked once, by /mechaprobe; `stack` in every situation. Nothing is visible, and no error window opens: these errors go to a
-- handler of our own for a moment.
local _, probe = ...
local ask, holder = probe.ask, probe.holder
local missing = {} -- an upvalue that the wrong calls below look into

-- A list that keeps its holes: nil is an answer too.
local function list() return { n = 0, add = function(self, ...) for i = 1, select("#", ...) do self.n = self.n + 1; self[self.n] = (select(i, ...)) end end } end
local function all(l) return unpack(l, 1, l.n) end

-- What Lua and the client say about a wrong call.
local function texts()
	local frame, texture, text = CreateFrame("Frame", nil, holder), probe.texture(), probe.fontString()
	local bar, animations = probe.bar(), holder:CreateAnimationGroup()
	for area, calls in pairs({
		lua = {
			["call.global"] = function() NoSuchGlobal() end,
			["call.field"] = function() local t = {}; t.missing() end,
			["call.field.string-key"] = function() local t = {}; t["two words"]() end,
			["call.field.number-key"] = function() local t = {}; t[1]() end,
			["call.method"] = function() local t = {}; t:missing() end,
			["call.local"] = function() local x; x() end,
			["call.upvalue"] = function() missing() end,
			["call.upvalue-field"] = function() missing.gone() end,
			["call.nested"] = function() local t = { a = {} }; t.a.b() end,
			["call.result"] = function() type(5)() end,
			["call.number"] = function() local t = { five = 5 }; t.five() end,
			["call.tail"] = function() local t = {}; return t.missing() end,
			["index.global"] = function() return NoSuchGlobal.x end,
			["index.local"] = function() local x; return x.y end,
			["index.field"] = function() local t = {}; return t.a.b end,
			["index.upvalue-field"] = function() return missing.a.b end,
			["index.boolean"] = function() local x = true; return x.y end,
			["index.write"] = function() local x; x.y = 1 end,
			["index.nil-key"] = function() local t, k = {}; t[k] = 1 end,
			["index.nan-key"] = function() local t = {}; t[0 / 0] = 1 end,
			["arithmetic.local"] = function() local x; return x + 1 end,
			["arithmetic.field"] = function() local t = {}; return t.x + 1 end,
			["arithmetic.string"] = function() return "a" + 1 end,
			["arithmetic.negative"] = function() local t = {}; return -t.x end,
			["concat.local"] = function() local x; return "a" .. x end,
			["concat.field"] = function() local t = {}; return "a" .. t.x end,
			["concat.table"] = function() return "a" .. {} end,
			["compare.number-nil"] = function() local x; return 1 < x end,
			["compare.number-string"] = function() return 1 < "1" end,
			["compare.tables"] = function() return {} < {} end,
			["length.nil"] = function() local x; return #x end,
			["length.field"] = function() local t = {}; return #t.x end,
			["for.limit"] = function() local x; for _ = 1, x do end end,
			["for.iterator"] = function() for _ in {} do end end,
			["error.table"] = function() error({}) end,
			["error.nil"] = function() error() end,
			["error.level-2"] = function() local function check() error("text", 2) end; check() end,
			["error.level-0"] = function() error("text", 0) end,
			["error.number"] = function() error(5) end,
			["assert"] = function() assert(false) end,
			["assert.text"] = function() assert(nil, "text") end,
			["overflow"] = function() local function again() return 1 + again() end; return again() end,
		},
		library = {
			["rep"] = function() return ("x"):rep() end,
			["format.d.nil"] = function() return string.format("%d", nil) end,
			["format.d.none"] = function() return string.format("%d") end,
			["format.s.nil"] = function() return string.format("%s", nil) end,
			["format.s.none"] = function() return string.format("%s") end,
			["format.s.boolean"] = function() return string.format("%s", true) end,
			["format.f.nil"] = function() return string.format("%.1f", nil) end,
			["strsub"] = function() return strsub(nil, 1) end,
			["strlower"] = function() return strlower(nil) end,
			["strsplit"] = function() return strsplit(",", nil) end,
			["tonumber"] = function() return tonumber() end,
			["tinsert"] = function() return tinsert(nil, 1) end,
			["tinsert.position"] = function() return tinsert({}, "a", 1) end,
			["ipairs"] = function() return ipairs(nil) end,
			["pairs"] = function() return pairs(nil) end,
			["next"] = function() return next({}, "gone") end,
			["unpack"] = function() return unpack(nil) end,
			["select"] = function() return select(0, 1) end,
			["floor"] = function() return math.floor(nil) end,
			["max"] = function() return max(1, nil) end,
			["random"] = function() return random(5, 1) end,
			["setmetatable"] = function() return setmetatable(nil, {}) end,
			["table.concat"] = function() return table.concat({ 1, {}, 3 }) end,
			["sort"] = function() table.sort({ 3, "a", 1 }) end,
			["wipe"] = function() wipe(nil) end,
			["strjoin"] = function() return strjoin(nil, "a") end,
			["mixin"] = function() return Mixin(nil, {}) end,
			["loadstring"] = function() return select(2, loadstring("local = 5")) end,
			["loadstring.named"] = function() return select(2, loadstring("if x then", "=name")) end,
		},
		widget = {
			["SetText.table"] = function() text:SetText({}) end,
			["SetText.none"] = function() text:SetText() end,
			["SetSize.string"] = function() frame:SetSize("a", "b") end,
			["SetSize.none"] = function() frame:SetSize() end,
			["SetSize.no-self"] = function() frame.SetSize() end,
			["SetSize.table-self"] = function() frame.SetSize({}, 1, 1) end,
			["SetText.other-self"] = function() text.SetText(frame, "x") end,
			["SetWidth.nil"] = function() frame:SetWidth(nil) end,
			["SetPoint.none"] = function() frame:SetPoint() end,
			["SetPoint.table"] = function() frame:SetPoint({}) end,
			["SetPoint.unknown-point"] = function() frame:SetPoint("MIDDLE") end,
			["SetPoint.nil-relative"] = function() frame:SetPoint("CENTER", nil, "CENTER", 0, 0); return frame:GetPoint(1) end,
			["SetPoint.unknown-relative"] = function() frame:SetPoint("CENTER", "NoSuchFrame") end,
			["SetPoint.itself"] = function() frame:SetPoint("CENTER", frame) end,
			["SetAllPoints.unknown"] = function() frame:SetAllPoints("NoSuchFrame") end,
			["SetAlpha.string"] = function() frame:SetAlpha("x") end,
			["SetAlpha.none"] = function() frame:SetAlpha() end,
			["SetFrameLevel.negative"] = function() frame:SetFrameLevel(-5) end,
			["SetFrameStrata.unknown"] = function() frame:SetFrameStrata("NOPE") end,
			["SetParent.name"] = function() frame:SetParent("UIParent"); return frame:GetParent() == UIParent end,
			["SetParent.unknown"] = function() frame:SetParent("NoSuchFrame") end,
			["SetScript.unknown"] = function() frame:SetScript("OnNope", function() end) end,
			["SetScript.number"] = function() frame:SetScript("OnShow", 5) end,
			["HookScript.unknown"] = function() frame:HookScript("OnNope", function() end) end,
			["RegisterEvent.none"] = function() frame:RegisterEvent() end,
			["RegisterEvent.unknown"] = function() frame:RegisterEvent("NO_SUCH_EVENT") end,
			["StartMoving.not-movable"] = function() frame:StartMoving() end,
			["StartSizing.not-resizable"] = function() frame:StartSizing() end,
			["SetTexture.none"] = function() texture:SetTexture() end,
			["SetColorTexture.none"] = function() texture:SetColorTexture() end,
			["SetTexCoord.one"] = function() texture:SetTexCoord(1) end,
			["SetTexCoord.range"] = function() texture:SetTexCoord(0, 100000, 0, 1) end,
			["SetAtlas.unknown"] = function() return texture:SetAtlas("no-such-atlas") end,
			["SetAtlas.none"] = function() texture:SetAtlas() end,
			["SetFont.unknown"] = function() return text:SetFont("nope.ttf", 12, "") end,
			["SetFont.none"] = function() return text:SetFont() end,
			["SetFont.size-0"] = function() return text:SetFont("Fonts\\FRIZQT__.TTF", 0, "") end,
			["SetFont.flags"] = function() return text:SetFont("Fonts\\FRIZQT__.TTF", 12, "BOGUS") end,
			["SetText.no-font"] = function() holder:CreateFontString():SetText("x") end,
			["SetValue.nil"] = function() bar:SetValue(nil) end,
			["SetMinMaxValues.one"] = function() bar:SetMinMaxValues(1) end,
			["CreateAnimation.unknown"] = function() animations:CreateAnimation("Nope") end,
			["no-such-method"] = function() frame:NoSuchMethod() end,
		},
		api = {
			["CreateFrame.none"] = function() return CreateFrame() end,
			["CreateFrame.unknown"] = function() return CreateFrame("Nope") end,
			["CreateFrame.template"] = function() return CreateFrame("Frame", nil, holder, "NoSuchTemplate") end,
			["UnitName.none"] = function() return UnitName() end,
			["UnitHealth.none"] = function() return UnitHealth() end,
			["UnitHealth.unknown"] = function() return UnitHealth("nope") end,
			["GetItemInfo.none"] = function() return C_Item.GetItemInfo() end,
			["GetSpellInfo.none"] = function() return C_Spell.GetSpellInfo() end,
			["Timer.string"] = function() C_Timer.After("x") end,
			["Timer.none"] = function() C_Timer.After() end,
			["NewTicker.none"] = function() C_Timer.NewTicker(1) end,
			["CreateColor.none"] = function() return CreateColor() end,
			["hooksecurefunc.unknown"] = function() hooksecurefunc("NoSuchFunction", function() end) end,
			["hooksecurefunc.number"] = function() hooksecurefunc(5) end,
			["hooksecurefunc.no-hook"] = function() hooksecurefunc({ a = print }, "a") end,
			["GetCVar.unknown"] = function() return C_CVar.GetCVar("noSuchCVar") end,
			["SetCVar.unknown"] = function() return C_CVar.SetCVar("noSuchCVar", 1) end,
		},
	}) do
		for name, call in pairs(calls) do ask("error." .. area .. "." .. name, call) end
	end
end

-- Runs fn while errors go to a handler of our own, which writes down what it sees. Returns the list.
local function caught(fn, ...)
	local seen, old = {}, geterrorhandler()
	seterrorhandler(function(...)
		if #seen > 8 then return end
		local one = { arguments = select("#", ...), text = (...), heights = strjoin("/", tostringall(GetCallstackHeight(), GetErrorCallstackHeight and GetErrorCallstackHeight())) }
		seen[#seen + 1] = one
		for level = 1, 4 do one["stack-" .. level] = debugstack(level, 12, 12) end
		for level = 1, 6 do one["locals-" .. level] = debuglocals(level) end
	end)
	seen.ok = pcall(fn, ...)
	seterrorhandler(old)
	return seen
end

local function deliveries()
	local frame, resume = CreateFrame("Frame", nil, holder), probe.remember()
	local function inner(amount, owner)
		local fraction, gone, word, yes, half = 0.123456789, nil, "a \"word\"\nand a line", true, amount / 2
		local filled, empty, own, call = { 1, two = "2", deep = { 3 }, frame = owner }, {}, owner:CreateTexture(), print
		if fraction and word and yes and half and filled and empty and own and call then return gone.field end
	end
	local function outer(self, ...) local before = "outer"; local result = inner(9, self); return result, before, ... end
	local function report(name, seen)
		ask("delivered." .. name, function() return #seen, seen.ok, seen[1] and seen[1].arguments, seen[1] and seen[1].heights end)
		for i, one in ipairs(seen) do
			ask(("delivered.%s.%d.text"):format(name, i), function() return one.text end)
			if i == 1 then
				for level = 1, 4 do ask(("delivered.%s.stack-%d"):format(name, level), function() return one["stack-" .. level] end) end
				for level = 1, 6 do ask(("delivered.%s.locals-%d"):format(name, level), function() return one["locals-" .. level] end) end
			end
		end
	end
	local function script(handler) -- an error in a script that runs at once
		return function()
			local f = CreateFrame("Frame", nil, UIParent)
			f:Hide(); f:SetScript("OnShow", handler); f:Show(); f:Hide()
		end
	end
	report("script", caught(script(outer)))
	report("script-error-table", caught(script(function() error({}) end)))
	report("script-error-nil", caught(script(function() error() end)))
	report("script-error-secret", caught(script(function() error(secretwrap("abc")) end)))
	report("script-hooked", caught(function()
		local f = CreateFrame("Frame", nil, UIParent)
		f:Hide(); f:SetScript("OnShow", function() error("first") end); f:HookScript("OnShow", function() error("second") end); f:Show(); f:Hide()
	end))
	report("script-overflow", caught(script(function() local function again() return 1 + again() end; return again() end)))
	report("securecallfunction", caught(function() securecallfunction(outer, frame) end))
	report("securecall", caught(function() securecall(outer, frame) end))
	report("secureexecuterange", caught(function() secureexecuterange({ 1, 2, 3 }, function(_, value) if value < 3 then error("value " .. value) end end) end))
	report("callback-registry", caught(function()
		local registry = CreateFromMixins(CallbackRegistryMixin)
		registry:OnLoad(); registry:SetUndefinedEventsAllowed(true)
		registry:RegisterCallback("Probe", function() error("one") end, {}); registry:RegisterCallback("Probe", function() error("two") end, {})
		registry:TriggerEvent("Probe")
	end))
	-- A hook that fails: does the caller notice, does the next hook run, and what does the original return?
	local order = list()
	report("hook", caught(function()
		local object = { Do = function(value) order:add("original", value); return value + 1, "second result" end }
		hooksecurefunc(object, "Do", function(value, ...) order:add("hook 1", value, select("#", ...)); error("hook 1 fails") end)
		hooksecurefunc(object, "Do", function(value) order:add("hook 2", value); return "ignored" end)
		order:add(object.Do(5))
	end))
	ask("hook.order", function() return all(order) end)
	ask("hook.original-fails", function()
		local ran, object = 0, { Do = function() error("original fails") end }
		hooksecurefunc(object, "Do", function() ran = ran + 1 end)
		local ok, message = pcall(object.Do)
		return ok, message, ran
	end)

	-- Errors that come later, in a timer and in an event.
	local later = {}
	local old = geterrorhandler()
	C_Timer.After(0, function()
		seterrorhandler(function(message)
			later[#later + 1] = { arguments = 1, text = message, heights = tostring(GetCallstackHeight()), ["stack-1"] = debugstack(1, 12, 12), ["locals-4"] = debuglocals(4) }
			seterrorhandler(old)
			resume()
			report("timer", later)
		end)
		local value = "timer"
		error("in a " .. value)
	end)

	ask("xpcall.arguments", function() return xpcall(function(...) return select("#", ...), ... end, function() end, 1, nil, 3) end)
	ask("xpcall.stack", function() return xpcall(function() local deep = 1; error("boom" .. deep) end, function(message) return message .. "\n" .. debugstack(1, 8, 4) end) end)
	ask("xpcall.handler-fails", function() return xpcall(function() error("one") end, function() error("two") end) end)
	ask("xpcall.table", function() return xpcall(function() error({}) end, function(message) return type(message) end) end)
	ask("debugstack.plain", function() return debugstack(1) end)
	ask("debugstack.none", function() return debugstack() end)
	ask("debugstack.0", function() return debugstack(0) end)
	ask("debugstack.counts", function() return debugstack(1, 1, 1), debugstack(1, 0, 0), debugstack(1, 0, 2) end)
	ask("debugstack.text", function() return debugstack("before", 1, 2, 2) end)
	ask("debugstack.far", function() return debugstack(50), debuglocals(50) end)
	ask("debugstack.tail", function() local function f() return debugstack(1) end; local function g() return f() end; local r = g(); return r end)
	ask("debugstack.method", function() local t = {}; function t:Look() return debugstack(1) end; local r = t:Look(); return r end)
	ask("debugstack.chunks", function() return loadstring("return debugstack(1, 2, 0)", "=name")(), loadstring("return debugstack(1, 2, 0)", "@Interface/AddOns/Nope/x.lua")(), loadstring("return debugstack(1, 2, 0)")() end)
	ask("debugstack.coroutine", function()
		local co = coroutine.create(function() local inside = 1; coroutine.yield(inside) end)
		coroutine.resume(co)
		return debugstack(co), debuglocals(co, 1)
	end)
	ask("debuglocals.kinds", function(...)
		local fraction, whole, large, word, yes, nothing = 1.23456789, 5, 1e15, "a \"word\"\nand a line", true, nil
		local empty, filled, call, builtin = {}, { 1, two = "2", deep = { 3, { 4 } } }, function() end, print
		local own, region, thread, secret = frame, frame:CreateTexture(), coroutine.create(function() end), secretwrap(5)
		local all, short = debuglocals(1), debuglocals(1, true)
		if fraction and whole and large and word and yes and not nothing and empty and filled and call and builtin and own and region and thread and secret then return all, short end
	end, "argument", nil, 3)
	ask("debuglocals.long", function() local long = ("abc "):rep(2000); local text = debuglocals(1); return long and #text, text:sub(1, 60), text:sub(-60) end)
	ask("heights", function() local function deeper() local h = GetCallstackHeight(); return h end; return GetCallstackHeight(), (deeper()) end)
end

-- Where an object says that it was created.
local function origins()
	ask("origin.setting", function() return C_CVar.GetCVar("enableSourceLocationLookup"), C_CVar.GetCVarDefault("enableSourceLocationLookup") end)
	ask("origin.own", function()
		local f, group = CreateFrame("Frame", nil, holder), holder:CreateAnimationGroup()
		local button = CreateFrame("Button", nil, holder, "UIPanelButtonTemplate")
		return f:GetSourceLocation(), f:CreateTexture():GetSourceLocation(), f:CreateFontString():GetSourceLocation(), f:CreateMaskTexture():GetSourceLocation(), f:CreateLine():GetSourceLocation(),
			group:GetSourceLocation(), group:CreateAnimation("Alpha"):GetSourceLocation(), button:GetSourceLocation(), button.Left and button.Left:GetSourceLocation(), button.Text and button.Text:GetSourceLocation()
	end)
	ask("origin.chunk", function() return loadstring("return CreateFrame('Frame'):GetSourceLocation()")() end)
	ask("origin.blizzard", function()
		local out = list()
		for _, name in ipairs({ "UIParent", "WorldFrame", "PlayerFrame", "TargetFrame", "GameTooltip", "Minimap", "MainMenuBar", "MainActionBar", "CompactPartyFrame", "ChatFrame1", "GameMenuFrame" }) do
			local object = _G[name]
			out:add(name .. "=" .. (object and object.GetSourceLocation and tostring(object:GetSourceLocation()) or "none"))
		end
		return all(out)
	end)
	ask("origin.debug-name", function()
		local f = CreateFrame("Frame", nil, UIParent); f.Child = CreateFrame("Frame", nil, f); f.Child.Icon = f.Child:CreateTexture()
		return f:GetDebugName():gsub("%x%x%x%x+", "HEX"), f.Child:GetDebugName():gsub("%x%x%x%x+", "HEX"), f.Child.Icon:GetDebugName():gsub("%x%x%x%x+", "HEX")
	end)
end

-- Which point a window has after it was moved, for places all over the screen: "x y point relative-point offset offset".
-- x and y are the place of its middle as a part of the screen. No mouse is needed: it is dropped where it is taken.
local function moves()
	local width, height = UIParent:GetSize()
	ask("moved.screen", function() return width, height, UIParent:GetEffectiveScale(), UIParent:GetLeft(), UIParent:GetBottom(), GetScreenWidth(), GetScreenHeight() end)
	local function window(w, h, scale)
		local f = CreateFrame("Frame", nil, UIParent)
		f:SetAlpha(0); f:EnableMouse(false); f:SetScale(scale or 1); f:SetSize(w, h); f:SetMovable(true); f:SetResizable(true)
		return f
	end
	local function name(relative, f) return relative == nil and "nil" or relative == UIParent and "UIParent" or relative == f:GetParent() and "parent" or "other" end
	for case, size in pairs({ small = { 20, 20 }, wide = { 500, 60 }, large = { 700, 500 }, scaled = { 100, 100, 0.5 } }) do
		ask("moved.places." .. case, function()
			local f, out, scale = window(unpack(size)), {}, size[3] or 1
			for _, x in ipairs({ 0.05, 0.22, 0.28, 0.31, 0.36, 0.5, 0.64, 0.69, 0.72, 0.78, 0.95 }) do
				for _, y in ipairs({ 0.05, 0.22, 0.28, 0.31, 0.36, 0.5, 0.64, 0.69, 0.72, 0.78, 0.95 }) do
					f:ClearAllPoints(); f:SetPoint("CENTER", UIParent, "BOTTOMLEFT", width * x / scale, height * y / scale)
					f:StartMoving(); f:StopMovingOrSizing()
					local point, relative, relativePoint, offsetX, offsetY = f:GetPoint(1)
					out[#out + 1] = ("%.2f %.2f %s %s %.1f %.1f"):format(x, y, point, relativePoint, offsetX, offsetY)
					if #out == 1 then out[1] = out[1] .. " to " .. name(relative, f) .. " points " .. f:GetNumPoints() end
				end
			end
			f:Hide()
			return table.concat(out, "; ")
		end)
	end
	-- One window through the whole way: taken, dropped, and what a part of it that has no size of its own says.
	for case, start in pairs({
		centre = function(f) f:SetPoint("CENTER") end,
		["two-points"] = function(f) f:SetPoint("TOPLEFT", 100, -100); f:SetPoint("BOTTOMRIGHT", UIParent, "TOPLEFT", 300, -300) end,
		["other-frame"] = function(f) f:SetPoint("LEFT", PlayerFrame, "RIGHT", 10, 0) end,
		clamped = function(f) f:SetClampedToScreen(true); f:SetPoint("CENTER", UIParent, "TOPLEFT") end,
	}) do
		ask("moved.steps." .. case, function()
			local f, part, out = window(200, 100), nil, list()
			part = CreateFrame("Frame", nil, f); part:SetPoint("TOPLEFT", 5, -5); part:SetPoint("BOTTOMRIGHT", -5, 5)
			local function look(what)
				local point, relative, relativePoint, x, y = f:GetPoint(1)
				out:add(what, f:GetNumPoints(), point, name(relative, f), relativePoint, x and ("%.1f"):format(x), y and ("%.1f"):format(y), f:GetLeft() and ("%.1f"):format(f:GetLeft()), f:GetWidth(), f:GetHeight(), part:GetWidth(), f:IsUserPlaced(), f:IsDragging())
			end
			start(f); look("before"); f:StartMoving(); look("taken"); f:StopMovingOrSizing(); look("dropped")
			f:Hide()
			return all(out)
		end)
	end
	ask("moved.sized", function()
		local f, out = window(200, 100), list()
		f:SetPoint("CENTER"); f:StartSizing("BOTTOMRIGHT")
		out:add(f:GetNumPoints(), f:GetPoint(1)); f:StopMovingOrSizing(); out:add("dropped", f:GetNumPoints(), f:GetPoint(1)); out:add(f:GetSize())
		f:Hide()
		return all(out)
	end)
end

-- In every situation: is a stack or the list of locals secret, when a secret is in it and when none is?
probe.parts.stack = function()
	ask("stack.public", function() local five = 5; return five and issecretvalue(debugstack(1)), issecretvalue(debuglocals(1)) end)
	ask("stack.secret-local", function()
		local hidden = secretwrap(5)
		local stack, locals = debugstack(1, 1, 0), debuglocals(1)
		return type(hidden), issecretvalue(stack), issecretvalue(locals), locals
	end)
	ask("stack.secret-error", function() local hidden = secretwrap(5); return hidden + 1 end)
	ask("stack.secret-delivered", function()
		local seen = caught(function()
			local f = CreateFrame("Frame", nil, UIParent)
			f:Hide(); f:SetScript("OnShow", function() local hidden = secretwrap(5); return hidden + 1 end); f:Show(); f:Hide()
		end)
		local one = seen[1] or {}
		return #seen, issecretvalue(one.text), one.text, issecretvalue(one["stack-1"]), issecretvalue(one["locals-4"]), one["locals-4"]
	end)
end

probe.once.errorTexts = texts
probe.once.errorDeliveries = deliveries
probe.once.origins = origins
probe.once.moves = moves
