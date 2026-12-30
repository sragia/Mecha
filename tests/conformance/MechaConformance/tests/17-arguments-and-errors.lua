local C = MechaConformance
local MANUAL = "lua:Lua 5.1.5, lauxlib.c and "
local WIDGETS = "doc:SimpleFrameAPIDocumentation.lua "

-- The error of a call, with "@" for the file and line at its start.
local function errorOf(fn)
	return (C.raises(fn):gsub("^[^\n:]+:%d+: ", "@ "))
end

local function errors(cases)
	for _, case in ipairs(cases) do
		C.eq(errorOf(case[2]), case[1], "error")
	end
end

-- ── Lua's own library ──────────────────────────────────────────────────────

C.documented("library.errors-name-the-line", MANUAL .. "lbaselib.c, lstrlib.c, ltablib.c, lmathlib.c", function()
	local text = "abc"
	errors({
		{ "@ bad argument #1 to 'floor' (number expected, got nil)", function() local n = math.floor(nil) end },
		{ "@ bad argument #1 to 'rep' (number expected, got no value)", function() local s = text:rep() end },
		{ "@ bad argument #2 to 'rep' (number expected, got no value)", function() local s = string.rep(text) end },
		{ "@ bad argument #1 to 'ipairs' (table expected, got nil)", function() ipairs(nil) end },
		{ "@ bad argument #1 to 'insert' (table expected, got nil)", function() table.insert(nil, 1) end },
		{ "@ bad argument #1 to 'select' (index out of range)", function() local n = select(0, 1) end },
		{ "@ bad argument #1 to 'random' (interval is empty)", function() local n = math.random(0) end },
		{ "@ invalid value (table) at index 2 in table for 'concat'", function() local s = table.concat({ 1, {}, 3 }) end },
		{ "@ bad argument #1 to 'date' (string expected, got table)", function() local s = date({}) end },
		{ "@ text", function() error("text") end },
		{ "@ assertion failed!", function() assert(false) end },
		{ "@ text", function() assert(nil, "text") end },
		{ "text", function() error("text", 0) end },
	})
end)

C.documented("library.long-file-names", "client:error logs of build 12.2.0", function()
	local function messageIn(chunk)
		return (select(2, pcall(loadstring("error('x')", chunk))))
	end
	C.eq(messageIn("@Interface/AddOns/Blizzard_UnitFrame/Shared/CompactUnitFrame.lua"),
		"...ddOns/Blizzard_UnitFrame/Shared/CompactUnitFrame.lua:1: x", "the end of a file name")
	C.eq(messageIn("for f in EnumerateFrames() do if rawget(f,'x') then print(f) end end"),
		"[string \"for f in EnumerateFrames() do if rawget(f,'...\"]:1: x", "the start of a text")
	C.eq(messageIn("return function()\nend"), "[string \"return function()...\"]:1: x", "the first line of a text")
end)

C.documented("library.patterns", MANUAL .. "lstrlib.c", function()
	errors({
		{ "@ malformed pattern (ends with '%')", function() local a = ("a"):find("%") end },
		{ "@ malformed pattern (missing ']')", function() local a = ("a"):find("[a") end },
		{ "@ unfinished capture", function() local a = ("a"):find("(a") end },
		{ "@ invalid capture index", function() local a = ("a"):gsub("a", "%2") end },
	})
	C.eq((""):find("", 2, true), 1, "a plain search from behind the end")
	C.eq(("abc"):find("", 10), 4, "a search from behind the end")
	C.eq(("a.b"):gsub("%.", 5), "a5b", "a number as the replacement")
	C.eq(("THE (quick) fox"):find("%((%a+)%)"), 5, "a capture")
	C.eq(("  text "):match("^%s*(.-)%s*$"), "text", "trim")
end)

C.documented("library.values", MANUAL .. "ltablib.c, lbaselib.c", function()
	local list = { "a", "b" }
	C.eq(table.remove(list, 5), nil, "remove behind the end")
	C.eq(table.concat(list), "ab", "the list afterwards")
	C.eq(table.remove(list), "b", "remove the last one")
	C.eq(tonumber("0x1F"), 31, "a hexadecimal number")
	C.eq(tonumber("1F", 16), 31, "a base")
	C.eq(tonumber("12abc"), nil, "text behind a number")
	C.eq(tonumber(" 12 "), 12, "spaces around a number")
	C.eq(select("#", unpack({}, 1, 3)), 3, "unpack with a length")
	C.eq(select(-1, 1, 2, 3), 3, "select from the end")
end)

C.documented("library.ipairs-of-a-frame", MANUAL .. "lbaselib.c", function()
	local frame = CreateFrame("Frame", nil, UIParent)
	CreateFrame("Frame", nil, frame)
	frame[1], frame[2] = "one", "two"
	local found = ""
	for _, value in ipairs(frame) do
		found = found .. tostring(value)
	end
	C.eq(found, "onetwo", "the numbered entries, not the children")
end)

-- ── Errors of the client ───────────────────────────────────────────────────

C.documented("errors.missing-hook-target", "wiki:API_hooksecurefunc; error reports quote the text", function()
	errors({
		{ "@ hooksecurefunc(): MechaConfNoFunction is not a function", function() hooksecurefunc("MechaConfNoFunction", print) end },
		{ "@ hooksecurefunc(): NoMethod is not a function", function() hooksecurefunc(UIParent, "NoMethod", print) end },
	})
	C.eq(pcall(hooksecurefunc, "MechaConfNoFunction"), false, "without a function to call")
end)

-- These name the object or the function, but neither a file nor a line.
C.documented("errors.missing-template", "client:error reports since October 2026, such as github.com/Jaliborc/Bagnonium/issues/217", function()
	local own = "\nLua Taint: MechaConformance"
	errors({
		{ "CreateFrame(): Couldn't find inherited node 'NoSuchTemplate'" .. own, function()
			CreateFrame("Frame", "MechaConfNoTemplate", UIParent, "NoSuchTemplate")
		end },
	})
	C.eq(MechaConfNoTemplate, nil, "no frame was made")
	C.eq(CreateFrame("Button", nil, UIParent, "uipanelbuttontemplate"):GetObjectType(), "Button", "upper and lower case")
	C.eq(CreateFrame("Button", nil, UIParent, "UIPanelButtonTemplate, ").Left ~= nil, true, "a list with an empty name")
end)

C.inferred("errors.missing-template-in-a-list", "client:PitBull4's issue 95 quotes it for 12.0, with double quotes", function()
	errors({
		{ "CreateFrame(): Couldn't find inherited node 'UIPanelButtonTemplate, NoSuchTemplate'\nLua Taint: MechaConformance", function()
			CreateFrame("Button", nil, UIParent, "UIPanelButtonTemplate, NoSuchTemplate")
		end },
	})
end)

C.documented("errors.missing-template-of-a-region", "client:error reports up to November 2026, such as github.com/Mortalknight/GW2_UI/issues/289", function()
	local own = '(): Couldn\'t find inherited node "NoSuchTemplate"\nLua Taint: MechaConformance'
	local frame = CreateFrame("Frame", "MechaConfRegions", UIParent)
	errors({
		{ "MechaConfRegions:CreateTexture" .. own, function() frame:CreateTexture(nil, "ARTWORK", "NoSuchTemplate") end },
		{ "MechaConfRegions:CreateFontString" .. own, function() frame:CreateFontString(nil, "ARTWORK", "NoSuchTemplate") end },
		{ "AnimationGroup:CreateAnimation" .. own, function() frame:CreateAnimationGroup():CreateAnimation("Alpha", nil, "NoSuchTemplate") end },
	})
end)

C.documented("errors.scale", "client:SetScale(0) and SetScale(-1), saved by an addon", function()
	local own = "\nLua Taint: MechaConformance"
	local frame = CreateFrame("Frame", nil, UIParent)
	errors({
		{ "Frame:SetScale(): Scale must be > 0" .. own, function() frame:SetScale(0) end },
		{ "Frame:SetScale(): Scale must be > 0" .. own, function() frame:SetScale(-1) end },
	})
end)

C.documented("errors.fonts", "client:error reports of 12.0 to 12.2, such as github.com/korallis/KstyleUI/issues/444; wowinterface.com thread 'Font not set'", function()
	local own = "\nLua Taint: MechaConformance"
	local text = UIParent:CreateFontString()
	errors({
		{ "FontString:SetText(): Font not set" .. own, function() text:SetText("x") end },
		{ "FontString:SetFormattedText(): Font not set" .. own, function() text:SetFormattedText("%d", 1) end },
		{ "FontString:SetFont(): Invalid font asset (Fonts\\nope.ttf): file not found" .. own, function() text:SetFont("Fonts\\nope.ttf", 12, "") end },
		{ "FontString:SetFont(): Invalid font height (0.000000): height must be > 0" .. own, function() text:SetFont("Fonts\\FRIZQT__.TTF", 0, "") end },
	})
	C.eq(text:SetFont("Fonts\\MORPHEUS.TTF", 12, ""), true, "a font of the client")
	text:SetText("x")
	C.eq(text:GetText(), "x", "the text with a font")
end)

C.documented("errors.unknown-event", "client:github.com/Xuerian/XLoot/issues/87", function()
	local frame = CreateFrame("Frame", "MechaConfEvents", UIParent)
	errors({
		{ 'MechaConfEvents:RegisterEvent(): MechaConfEvents:RegisterEvent(): Attempt to register unknown event "MECHA_NO_SUCH_EVENT"', function()
			frame:RegisterEvent("MECHA_NO_SUCH_EVENT")
		end },
	})
end)

C.documented("errors.point-names", "client:wowless checks these texts there (addon/Wowless/uiobjects.lua)", function()
	local frame = CreateFrame("Frame", nil, UIParent)
	errors({
		{ "Frame:SetPoint(): Invalid region point nonsense", function() frame:SetPoint("nonsense") end },
		{ "Frame:SetPoint(): Unknown region point nonsense", function() frame:SetPoint("CENTER", UIParent, "nonsense") end },
		{ 'Frame:SetPoint(): Usage: ("point" [, region or nil] [, "relativePoint"] [, offsetX, offsetY]', function() frame:SetPoint() end },
	})
	C.eq(frame:GetNumPoints(), 0, "nothing was set")
	frame:SetPoint("center", UIParent, "TopLeft", 1, 2)
	C.eq((frame:GetPoint()), "CENTER", "upper and lower case")
end)

local ANCHOR_FAILED = "@ Action[SetPoint] failed because[%s]: attempted from: %s."

C.documented("errors.anchor-to-itself", "client:error reports of 2024 to 2026", function()
	local itself = CreateFrame("Frame", "MechaConfAnchor", UIParent)
	local first, second = CreateFrame("Button", nil, UIParent), CreateFrame("Button", "MechaConfSecond", UIParent)
	second:SetPoint("LEFT", first, "RIGHT")
	local names = "[MechaConfSecond UIParent, MechaConfSecond]"
	local dependent = "\nRelative: " .. names .. "\nDependent: " .. names
	errors({
		{ ANCHOR_FAILED:format("Cannot anchor to itself", "MechaConfAnchor:SetPoint"), function() itself:SetPoint("LEFT", itself) end },
		{ ANCHOR_FAILED:format("Cannot anchor to a region dependent on it", "Button:SetPoint") .. dependent, function() first:SetPoint("LEFT", second) end },
		{ ANCHOR_FAILED:format("Cannot anchor to a region dependent on it", "Button:SetAllPoints") .. dependent, function() first:SetAllPoints(second) end },
	})
end)

C.documented("errors.names-of-dependent-frames", "client:about thirty error reports of 2025 and 2026", function()
	local window = CreateFrame("Frame", "MechaConfWindow", UIParent)
	window.List = CreateFrame("Frame", nil, window)
	local row = CreateFrame("Frame", nil, window.List)
	row.Icon = row:CreateTexture()
	local named = CreateFrame("Frame", "MechaConfNamedChild", window.List)
	local address = row:GetDebugName():match("^MechaConfWindow%.List%.(%x+)$")
	C.eq(address ~= nil, true, "the debug name of an unnamed frame: " .. row:GetDebugName())
	local function dependent(region, name)
		window:ClearAllPoints()
		region:ClearAllPoints()
		region:SetPoint("LEFT", window)
		local _, message = pcall(function() window:SetPoint("LEFT", region) end)
		C.eq(message:match("\n(Relative: [^\n]*)"), "Relative: [" .. name .. "]", name)
		region:ClearAllPoints()
	end
	dependent(window.List, "MechaConfWindow.List UIParent, MechaConfWindow.List")
	dependent(row, ("MechaConfWindow.List.%s UIParent, MechaConfWindow.List.%s"):format(address, address))
	dependent(row.Icon, ("MechaConfWindow.List.%s.Icon UIParent, MechaConfWindow.List.%s.Icon"):format(address, address))
	dependent(named, "MechaConfNamedChild UIParent, MechaConfWindow.List, MechaConfNamedChild")
	window.List.Named = named
	dependent(named, "MechaConfNamedChild UIParent, MechaConfWindow.List.Named")
end)

C.documented("frames.debug-name", "wiki:Object:GetDebugName", function()
	local parent = CreateFrame("Frame", "MechaConfDebug", UIParent)
	parent.Title = parent:CreateTexture("$parentTitleText")
	parent.Back = parent:CreateTexture()
	C.eq(parent.Title:GetDebugName(), "MechaConfDebugTitleText", "the global name")
	C.eq(parent.Back:GetDebugName(), "MechaConfDebug.Back", "the parent's key")
	C.eq(parent:CreateTexture():GetDebugName():match("^MechaConfDebug%.%x+$") ~= nil, true, "an address")
	local alone = CreateFrame("Frame")
	C.eq(alone:GetDebugName(), "", "an unnamed frame without a parent")
	alone:SetParent(parent)
	C.eq(alone:GetDebugName():match("^MechaConfDebug%.%x+$") ~= nil, true, "with a parent")
	C.eq(parent.Title:GetDebugName(true), "MechaConfDebug.Title", "the key in front of the name (inferred)")
end)

C.documented("errors.secure-frame-at-a-text", "client:error reports of September to November 2026", function()
	local reason = "Cannot anchor protected frames to regions"
	local button = CreateFrame("Button", "MechaConfAtText", UIParent, "SecureActionButtonTemplate")
	local holder = CreateFrame("Frame", nil, UIParent)
	holder:SetPoint("CENTER")
	local text = holder:CreateFontString(nil, "ARTWORK", "GameFontNormal")
	text:SetPoint("CENTER")
	errors({
		{ ANCHOR_FAILED:format(reason, "MechaConfAtText:SetPoint"), function() button:SetPoint("LEFT", text, "RIGHT") end },
		{ ANCHOR_FAILED:format(reason, "MechaConfAtText:SetAllPoints"), function() button:SetAllPoints(text) end },
	})
	button:SetPoint("LEFT", holder, "RIGHT")
	C.eq(button:GetNumPoints(), 1, "at a frame")
end)

C.documented("errors.unknown-region", "client:12.2.0.71601-probe9.json error.widget.SetPoint.unknown-relative", function()
	local frame = CreateFrame("Frame", "MechaConfLost", UIParent)
	C.eq(C.raises(function() frame:SetPoint("CENTER", "MechaConfNoRegion") end), "MechaConfLost:SetPoint(): Couldn't find region named 'MechaConfNoRegion'", "SetPoint")
	C.eq(C.raises(function() frame:SetAllPoints("MechaConfNoRegion") end), "MechaConfLost:SetAllPoints(): Couldn't find region named 'MechaConfNoRegion'", "SetAllPoints")
	C.eq(frame:GetNumPoints(), 0, "nothing was set")
end)

-- The PTR and beta clients name what was called ("attempt to call field 'gone' (a nil value)"), the released ones do not.
C.documented("errors.call-of-nothing", "client:error logs of released Retail and Forever, 2026-12-30", function()
	local missing = {}
	errors({
		{ "@ attempt to call a nil value", function() MechaConfNothing() end },
		{ "@ attempt to call a nil value", function() missing.gone() end },
		{ "@ attempt to call a nil value", function() missing:Gone() end },
	})
end)

C.documented("errors.library-and-write", "client:12.2.0.71601-probe9.json error.lua.index.write, error.library.*", function()
	local up = nil
	errors({
		{ "@ attempt to perform indexed assignment on local 'x' (a nil value)", function() local x; x.y = 1 end },
		{ "@ bad argument #1 to 'random' (interval is empty)", function() local n = random(5, 1) end },
		{ "@ bad argument #2 to 'strsplit' (string expected, got nil)", function() local s = strsplit(",", up) end },
		{ "invalid key to 'next'", function() local k = next({}, "gone") end },
	})
	C.eq(("%q"):format("a\nb"), '"a\\\nb"', "%q keeps the line break")
end)

C.documented("errors.division-by-zero", "client:released builds give inf; the PTR (12.2.0.71601) raises \"Division by zero\"", function()
	local zero = 0
	C.eq(1 / zero, math.huge, "1 / 0")
end)

C.documented("secret.what-stays-public", "client:12.2.0.71601-probe9.json op.equal-nil, open.tonumber, open.extra-argument, open.next, lib.math.floor", function()
	C.eq(secretwrap(true) == nil, false, "a secret boolean and nil")
	C.eq(issecretvalue(tonumber(secretwrap(5))), true, "tonumber")
	CreateFrame("Frame"):SetScale(1, secretwrap(2))
	C.eq(errorOf(function() local k = next(secretwrap({})) end), "@ bad argument #1 to 'next' (table expected, got secret)", "next")
	C.eq(C.raises(function() local n = math.floor(secretwrap(1)) end):find("attempt to perform numeric conversion on a secret number value", 1, true), 1, "no file and line")
end)

C.documented("frames.no-parent-without-the-argument", "wiki:API_CreateFrame", function()
	C.eq(CreateFrame("Frame"):GetParent(), nil, "only a type")
	C.eq(CreateFrame("Frame", "MechaConfNoParent"):GetParent(), nil, "a type and a name")
	C.eq(CreateFrame("Frame", nil, UIParent):GetParent(), UIParent, "with a parent")
end)

-- ── How arguments are read ─────────────────────────────────────────────────

C.documented("arguments.numbers-as-text", MANUAL .. "lapi.c lua_tonumber; " .. WIDGETS, function()
	local frame = CreateFrame("Frame", nil, UIParent)
	local bar = CreateFrame("StatusBar", nil, frame)
	local text = frame:CreateFontString(nil, "ARTWORK", "GameFontNormal")
	local edit = CreateFrame("EditBox", nil, frame)
	frame:SetSize("84", "20")
	C.eq(frame:GetWidth() + frame:GetHeight(), 104, "SetSize")
	frame:SetFrameLevel("7")
	C.eq(frame:GetFrameLevel(), 7, "SetFrameLevel")
	frame:SetID("5")
	C.eq(frame:GetID(), 5, "SetID")
	bar:SetMinMaxValues("0", "10")
	bar:SetValue("4")
	C.eq(select(2, bar:GetMinMaxValues()) + bar:GetValue(), 14, "SetMinMaxValues and SetValue")
	text:SetTextColor("0", "1", "0")
	C.eq(select(2, text:GetTextColor()) - text:GetTextColor(), 1, "SetTextColor")
	text:SetSpacing("3")
	C.eq(text:GetSpacing(), 3, "SetSpacing")
	edit:SetMaxLetters("12")
	C.eq(edit:GetMaxLetters(), 12, "SetMaxLetters")
	C.eq(C_Map.GetMapInfo("84").mapID, 84, "C_Map.GetMapInfo")
	C.eq((C_Item.GetItemInfoInstant("6948")), 6948, "C_Item.GetItemInfoInstant")
	local fired = 0
	C_Timer.After("0.5", function() fired = fired + 1 end)
	Mecha.AdvanceTime(1)
	C.eq(fired, 1, "C_Timer.After")
	C.eq(pcall(C_Map.GetMapInfo, "Stormwind"), false, "text that is no number")
end)

C.documented("arguments.fractions-are-cut-off", "doc:TooltipInfoDocumentation.lua; whole numbers of the client", function()
	local frame = CreateFrame("Frame", nil, UIParent)
	frame:SetFrameLevel(7.9)
	C.eq(frame:GetFrameLevel(), 7, "SetFrameLevel")
	frame:SetID(5.7)
	C.eq(frame:GetID(), 5, "SetID")
	C.eq(C_Map.GetMapInfo(84.5).mapID, 84, "C_Map.GetMapInfo")
	C.eq(C_Spell.GetSpellName(133.2), "Fireball", "C_Spell.GetSpellName")
end)

C.documented("arguments.one-is-true", MANUAL .. "lapi.c lua_toboolean; " .. WIDGETS, function()
	local frame = CreateFrame("Frame", nil, UIParent)
	local texture = frame:CreateTexture()
	local text = frame:CreateFontString(nil, "ARTWORK", "GameFontNormal")
	local edit = CreateFrame("EditBox", nil, frame)
	frame:EnableMouse(1)
	C.eq(frame:IsMouseEnabled(), true, "EnableMouse")
	texture:SetDesaturated(1)
	C.eq(texture:IsDesaturated(), true, "SetDesaturated")
	text:SetWordWrap(false)
	text:SetWordWrap(1)
	C.eq(text:CanWordWrap(), true, "SetWordWrap")
	edit:SetAutoFocus(false)
	edit:SetAutoFocus(1)
	C.eq(edit:IsAutoFocus(), true, "SetAutoFocus")
	frame:SetShown(nil)
	C.eq(frame:IsShown(), false, "SetShown(nil)")
end)

C.documented("arguments.wrong-type", WIDGETS .. "and error reports of 12.0 to 12.2, which quote the texts", function()
	local frame = CreateFrame("Frame", nil, UIParent)
	local texture = frame:CreateTexture()
	local text = frame:CreateFontString(nil, "ARTWORK", "GameFontNormal")
	local scroll = CreateFrame("ScrollFrame", nil, frame)
	local usage = "@ bad argument #%d to '%s' (Usage: %s)"
	errors({
		{ usage:format(1, "SetText", "self:SetText(text [, color, alpha, wrap])"), function() GameTooltip:SetText(nil) end },
		{ usage:format(1, "SetFrameStrata", "self:SetFrameStrata(strata)"), function() frame:SetFrameStrata("TOP") end },
		{ usage:format(1, "SetDrawLayer", "self:SetDrawLayer(layer [, sublevel])"), function() texture:SetDrawLayer("FRONT") end },
		{ usage:format(1, "SetBlendMode", "self:SetBlendMode(blendMode)"), function() texture:SetBlendMode("SHINE") end },
		{ usage:format(1, "SetJustifyV", "self:SetJustifyV(justifyV)"), function() text:SetJustifyV("CENTER") end },
		{ usage:format(1, "SetScrollChild", "self:SetScrollChild(scrollChild)"), function() scroll:SetScrollChild(texture) end },
		{ "@ bad argument #1 to 'SetParent' (Attempt to find 'this' in non-table object (used '.' instead of ':' ?) - Usage: self:SetParent([parent]))", function() frame:SetParent("UIParent") end },
		{ usage:format(2, "SetSize", "self:SetSize(x, y)"), function() frame:SetSize(10) end },
		{ usage:format(1, "SetAlpha", "self:SetAlpha(alpha)"), function() frame:SetAlpha(1.5) end },
		{ usage:format(2, "After", "C_Timer.After(seconds, callback)"), function() C_Timer.After(1) end },
	})
	frame:SetFrameStrata("high")
	C.eq(frame:GetFrameStrata(), "HIGH", "upper and lower case")
end)

C.documented("arguments.out-of-range", "client:error reports of 12.0 to 12.2, such as eu.forums.blizzard.com thread 609505", function()
	local frame = CreateFrame("Frame", nil, UIParent)
	local whole = "outside of expected range -2147483648 to 2147483647 - Usage: "
	local float = "outside of expected range -3.402823e+38 to 3.402823e+38 - Usage: "
	local usage = "self:SetText(text [, color, alpha, wrap])"
	errors({
		{ "@ bad argument #1 to 'SetFrameLevel' (" .. whole .. "self:SetFrameLevel(frameLevel))", function() frame:SetFrameLevel(1e12) end },
		{ "@ bad argument #1 to 'SetFrameLevel' (" .. whole .. "self:SetFrameLevel(frameLevel))", function() frame:SetFrameLevel("top") end },
		{ "@ bad argument #1 to 'SetWidth' (must be a finite number - Usage: self:SetWidth(width))", function() frame:SetWidth(math.huge) end },
		{ "@ bad argument #5 to 'SetText' (" .. float .. usage .. ")", function() GameTooltip:SetText("text", 1, 1, 1, true) end },
	})
end)

-- ── What public addons rely on ─────────────────────────────────────────────

C.documented("timers.keep-their-fields", "wiki:API_C_Timer.NewTimer", function()
	local seen = {}
	do
		local timer = C_Timer.NewTimer(1, function(self) seen[#seen + 1] = self.tag end)
		timer.tag = "timer"
		local ticker = C_Timer.NewTicker(1, function(self) seen[#seen + 1] = self.tag end, 2)
		ticker.tag = "ticker"
	end
	collectgarbage()
	Mecha.AdvanceTime(1.1)
	collectgarbage()
	Mecha.AdvanceTime(1.1)
	table.sort(seen)
	C.eq(table.concat(seen, " "), "ticker ticker timer", "the fields that the callbacks saw")
end)

C.documented("classes.of-the-client", "client:wago.tools/db2/ChrClasses and ChrSpecialization, build 12.2.0.71601", function()
	C.eq(C_CreatureInfo.GetClassInfo(13).classFile, "EVOKER", "class 13")
	C.eq(C_CreatureInfo.GetClassInfo(16), nil, "class 16")
	local counts = {}
	for class = 1, 13 do
		counts[class] = C_SpecializationInfo.GetNumSpecializationsForClassID(class)
	end
	C.eq(table.concat(counts, " "), "3 3 3 3 3 3 3 3 3 3 4 3 3", "specializations by class")
end)

C.documented("results.with-the-methods-of-a-mixin", "doc:ClassColorDocumentation.lua and MapDocumentation.lua, Mixin of the result", function()
	local class = C_ClassColor.GetClassColor("MAGE")
	C.eq(class.WrapTextInColorCode, ColorMixin.WrapTextInColorCode, "a color")
	C.eq(class:WrapTextInColorCode("Jaina"), "|cff3fc7ebJaina|r", "a colored text")
	local name = RAID_CLASS_COLORS.MAGE:WrapTextInColorCode(secretwrap("Jaina"))
	C.eq(issecretvalue(name), true, "a colored secret name")
	local position = C_Map.GetPlayerMapPosition(C_Map.GetBestMapForUnit("player"), "player")
	C.eq(position.GetLength, Vector2DMixin.GetLength, "a position")
	C.eq(position:GetXY(), position.x, "its coordinates")
end)

C.documented("files.known-by-path", "doc:UIFileAssetDocumentation.lua IsKnownFile", function()
	local known = C_UIFileAsset.IsKnownFile
	C.eq(known("Interface\\Buttons\\WHITE8X8"), true, "a picture without its ending")
	C.eq(known("interface/buttons/white8x8.blp"), true, "slashes and lower case")
	C.eq(known("Fonts\\FRIZQT__.TTF"), true, "a font")
	C.eq(known("Interface\\Nothing\\Here"), false, "a path that is not there")
end)

-- [*FloatingChatFrame.xml:378_OnClick]:1: in function <[string "*FloatingChatFrame.xml:378_OnClick"]:1>
C.documented("errors.xml-script", "client:12.1.7, an error report of 12 December 2026", function()
	local errors = Mecha.CaptureErrors(function()
		MechaConfScriptButton:Click()
	end)
	local function withoutLine(text)
		return (text:gsub("xml:%d+_", "xml:N_"))
	end
	C.eq(withoutLine(errors[1]:match("^[^\n]+")), '[string "*Fixture.xml:N_OnClick"]:2: oops', "the message")
	C.eq(
		withoutLine(MechaConfScriptButton.stack:match("^[^\n]+")),
		'[*Fixture.xml:N_OnClick]:1: in function <[string "*Fixture.xml:N_OnClick"]:1>',
		"the stack"
	)
end)

C.done()
