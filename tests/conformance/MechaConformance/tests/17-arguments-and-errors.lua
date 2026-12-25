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

C.documented("errors.missing-template", "wiki:API_CreateFrame; error reports quote the text", function()
	local own = "\nLua Taint: MechaConformance"
	errors({
		{ '@ CreateFrame(): Couldn\'t find inherited node "NoSuchTemplate"' .. own, function()
			CreateFrame("Frame", "MechaConfNoTemplate", UIParent, "NoSuchTemplate")
		end },
		{ '@ CreateFrame(): Couldn\'t find inherited node "NoSuchTemplate"' .. own, function()
			CreateFrame("Button", nil, UIParent, "UIPanelButtonTemplate, NoSuchTemplate")
		end },
	})
	C.eq(MechaConfNoTemplate, nil, "no frame was made")
	C.eq(CreateFrame("Button", nil, UIParent, "uipanelbuttontemplate"):GetObjectType(), "Button", "upper and lower case")
	C.eq(CreateFrame("Button", nil, UIParent, "UIPanelButtonTemplate, ").Left ~= nil, true, "a list with an empty name")
end)

C.inferred("errors.missing-template-of-a-region", "wiki:API_Frame_CreateTexture; as CreateFrame and CreateAnimation", function()
	local own = '(): Couldn\'t find inherited node "NoSuchTemplate"\nLua Taint: MechaConformance'
	local frame = CreateFrame("Frame", "MechaConfRegions", UIParent)
	errors({
		{ "@ MechaConfRegions:CreateTexture" .. own, function() frame:CreateTexture(nil, "ARTWORK", "NoSuchTemplate") end },
		{ "@ MechaConfRegions:CreateFontString" .. own, function() frame:CreateFontString(nil, "ARTWORK", "NoSuchTemplate") end },
		{ "@ MechaConfRegions:CreateAnimationGroup" .. own, function() frame:CreateAnimationGroup(nil, "NoSuchTemplate") end },
		{ "@ AnimationGroup:CreateAnimation" .. own, function() frame:CreateAnimationGroup():CreateAnimation("Alpha", nil, "NoSuchTemplate") end },
	})
end)

C.documented("errors.scale", "client:SetScale(0) and SetScale(-1), saved by an addon", function()
	local own = "\nLua Taint: MechaConformance"
	local frame = CreateFrame("Frame", nil, UIParent)
	errors({
		{ "@ Frame:SetScale(): Scale must be > 0" .. own, function() frame:SetScale(0) end },
		{ "@ Frame:SetScale(): Scale must be > 0" .. own, function() frame:SetScale(-1) end },
	})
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

C.documented("files.known-by-path", "doc:UIFileAssetDocumentation.lua IsKnownFile", function()
	local known = C_UIFileAsset.IsKnownFile
	C.eq(known("Interface\\Buttons\\WHITE8X8"), true, "a picture without its ending")
	C.eq(known("interface/buttons/white8x8.blp"), true, "slashes and lower case")
	C.eq(known("Fonts\\FRIZQT__.TTF"), true, "a font")
	C.eq(known("Interface\\Nothing\\Here"), false, "a path that is not there")
end)

C.done()
