-- What Mecha still assumes and no other file asks: macro conditions, texts and edit boxes, ranges of options, the events of a click,
-- the pace of power and of speech, and what functions really say that Mecha only gives a default answer for.
local _, probe = ...
local ask, remember, describe = probe.ask, probe.remember, probe.describe

local function sorted(list) table.sort(list); return table.concat(list, "; ") end
local function text(...)
	local out = {}
	for i = 1, select("#", ...) do out[i] = describe((select(i, ...))) end
	return table.concat(out, "/")
end

-- In every situation: which conditions of a macro are true. Only conditions that the game knows: others may bring a line in the chat.
function probe.parts.macros()
	for word in ([[combat nocombat exists harm help dead party raid group group:party group:raid stance stance:0 stance:1 stance:2 form form:1 stealth
		mounted flying flyable advflyable swimming indoors outdoors resting pet nopet pet:nope petbattle channeling channeling:nope equipped:Shield
		equipped:Cloth worn:Cloth spec spec:1 spec:2 spec:3 known:6603 known:585 talent:1/1 bonusbar bonusbar:1 bonusbar:5 bar bar:1 actionbar:1
		extrabar possessbar overridebar vehicleui unithasvehicleui canexitvehicle mod mod:shift button button:1 btn:2 cursor pvpcombat
		@player,exists @player,help @player,harm @player,dead @target,exists @focus,exists @mouseover,exists @none,exists @pet,exists @party1,exists
		@boss1,exists @arena1,exists @nameplate1,harm @player,party @player,raid]]):gmatch("%S+") do
		ask("macro." .. word, SecureCmdOptionParse, "[" .. word .. "] yes; no")
	end
	for name, line in pairs({
		target = "[@focus,noexists] a; b", empty = "[] a", none = "[combat,nocombat] a", several = "[combat][nocombat] a; b", spaces = "[ @player , exists ]  a b ; c",
		["old-target"] = "[target=player,exists] a",
	}) do ask("macro.line." .. name, SecureCmdOptionParse, line) end
end

-- Once: conditions that may not exist and lines that are wrong.
local function oddMacros()
	for name, line in pairs({
		upper = "[COMBAT] a; [NOCOMBAT] b", unclosed = "[nocombat a", unknown = "[nosuchcondition] a; b", ["not-unknown"] = "[nonosuchcondition] a; b", house = "[house] a; b",
	}) do ask("macro.line." .. name, SecureCmdOptionParse, line) end
end

local FRIZ = "Fonts\\FRIZQT__.TTF"
-- On a frame of our own, which is not protected in combat. Almost invisible, but drawn.
local page = CreateFrame("Frame", nil, UIParent)
page:SetAllPoints(); page:SetAlpha(0.01)
local function line(content, width)
	local it = page:CreateFontString(nil, "ARTWORK")
	it:SetFont(FRIZ, 16, ""); it:SetPoint("BOTTOMLEFT", 100, 100)
	if width then it:SetWidth(width) end
	it:SetText(content)
	return it
end

local function texts()
	-- The areas are as the client gives them, behind the place of the text. The characters are asked for relative to its corner.
	-- The spans are bytes: the first one and the one behind the last, at most #text + 1, as Blizzard's chat asks (ScrollingMessageFrame.lua).
	-- NEVER one that begins or ends inside an escape sequence or a character: the client then stops with a fatal error, which pcall does not catch.
	local SAMPLES = {
		plain = { "Hello World", spans = { { 1, 1 }, { 1, 5 }, { 2, 3 }, { 3, 12 }, { 1, 12 } } },
		wrapped = { "Hello World and more", 90, spans = { { 1, 1 }, { 1, 5 }, { 3, 15 }, { 1, 21 } } },
		colour = { "a|cffff0000bcd|re", spans = { { 1, 2 }, { 1, 18 } } },
		icon = { "a|T136235:16|tb", spans = { { 1, 2 }, { 1, 15 }, { 1, 16 } } },
		link = { "a|Hitem:6948|h[Stone]|hb", spans = { { 1, 2 }, { 1, 25 } } },
		umlaut = { "\195\164bc", spans = { { 1, 3 }, { 3, 4 }, { 1, 5 } } },
	}
	for name, sample in pairs(SAMPLES) do
		ask("span.areas." .. name, function()
			local it, out = line(unpack(sample)), {}
			out[1] = ("text at %.1f %.1f"):format(it:GetLeft(), it:GetBottom())
			for _, pair in ipairs(sample.spans) do
				local areas, list = it:CalculateScreenAreaFromCharacterSpan(unpack(pair)), {}
				for i, area in ipairs(areas or {}) do list[i] = ("%.1f %.1f %.1f %.1f"):format(area.left, area.bottom, area.width, area.height) end
				out[#out + 1] = pair[1] .. "-" .. pair[2] .. ": " .. (areas and table.concat(list, ", ") or "nil")
			end
			it:Hide()
			return table.concat(out, "; ")
		end)
		ask("span.characters." .. name, function()
			local it, out = line(unpack(sample)), {}
			local left, bottom, width, height = it:GetRect()
			for _, x in ipairs({ -5, 0, 4, 12, 20, 31, 45, width - 1, width + 20 }) do
				for _, y in ipairs({ height * 0.25, height * 0.75 }) do out[#out + 1] = ("%.0f,%.0f=%s"):format(x, y, text(it:FindCharacterIndexAtCoordinate(left + x, bottom + y))) end
			end
			it:Hide()
			return table.concat(out, "; ")
		end)
	end
	ask("text.field-size", function()
		local short, long, narrow = line("abc"), line(("word "):rep(100)), line("Hello World and more", 60)
		local a, b, c = short:GetFieldSize(), long:GetFieldSize(), narrow:GetFieldSize()
		short:SetText(""); narrow:SetText("a|cffff0000b|r|T136235:16|t")
		local d, e = short:GetFieldSize(), narrow:GetFieldSize()
		for _, it in ipairs({ short, long, narrow }) do it:Hide() end
		return a, b, c, d, e
	end)
	for _, wrap in ipairs({ true, false }) do
		ask("text.non-space-wrap." .. tostring(wrap), function()
			local it = line("Donaudampfschifffahrtsgesellschaft", 80)
			it:SetNonSpaceWrap(wrap)
			local lines, height, width, wrapped, cut = it:GetNumLines(), it:GetStringHeight(), it:GetStringWidth(), it:GetWrappedWidth(), it:IsTruncated()
			it:SetText("a Donaudampfschifffahrtsgesellschaft b")
			local mixed = it:GetNumLines()
			it:Hide()
			return lines, height, width, wrapped, cut, mixed
		end)
	end
	ask("text.scale", function()
		local it = line("Hello World")
		local before, height = it:GetStringWidth(), it:GetStringHeight()
		it:SetTextScale(0.5)
		local half, low, size = it:GetStringWidth(), it:GetStringHeight(), select(2, it:GetFont())
		it:Hide()
		return before, height, half, low, size, it:GetTextScale()
	end)

	-- Where the cursor stands behind each text, which tells how wide the edit box draws it.
	local resume = remember()
	for name, content in pairs({ plain = "ab", icon = "a|T136235:16|tb", atlas = "a|A:common-icon-checkmark:16:16|ab", colour = "a|cffff0000b|r", link = "a|Hitem:6948|h[Stone]|hb", bars = "a||b" }) do
		local box, seen = CreateFrame("EditBox", nil, page), {}
		box:SetAutoFocus(false); box:SetFont(FRIZ, 16, ""); box:SetSize(400, 20); box:SetPoint("BOTTOMLEFT", 100, 100); box:EnableMouse(false)
		box:SetScript("OnCursorChanged", function(_, x, y, width, height) seen[#seen + 1] = text(x, y, width, height) end)
		box:SetText(content)
		box:SetCursorPosition(#box:GetText())
		C_Timer.After(0.2, function()
			resume()
			ask("edit.cursor." .. name, function() return table.concat(seen, "; "), box:GetText(), box:GetNumLetters(), box:GetCursorPosition(), box:GetDisplayText() end)
			box:Hide()
		end)
	end
end

-- The first and the last value that an option takes, what it is afterwards, and the errors around them.
local function set(it, method, value)
	it[method](it, value)
	local get = it[(method:gsub("^Set", "Get"))]
	if get then return "taken", get(it) end
	return "taken"
end

local function ranges()
	local holder = probe.holder
	local calculator, seconds = CreateUnitHealPredictionCalculator, C_StringUtil and C_StringUtil.CreateSecondsFormatter
	local subjects = {
		StatusBar = { make = probe.bar, "SetFillStyle", "SetRenderMode" },
		Texture = { make = probe.texture, "SetTextureSliceMode", "SetTextureSliceShrinkMode" },
		FontString = { make = probe.fontString, "SetScaleAnimationMode" },
		Frame = { make = function() return CreateFrame("Frame", nil, holder) end, "SetOnUpdateMode" },
		Curve = { make = C_CurveUtil.CreateCurve, "SetType" },
		Calculator = { make = calculator, "SetDamageAbsorbClampMode", "SetHealAbsorbClampMode", "SetHealAbsorbMode", "SetIncomingHealClampMode", "SetMaximumHealthMode" },
		Seconds = { make = seconds, "SetDefaultAbbreviation", "SetMaxInterval", "SetMinInterval", "SetRounding", "SetStripIntervalWhitespace" },
	}
	for kind, methods in pairs(subjects) do
		for _, method in ipairs(methods) do
			if not methods.make then ask("range." .. kind .. "." .. method, function() return "cannot be made" end) end
			for _, value in ipairs(methods.make and { 0, 1, 2, 3, 4, 5, 6, 7, 8, 0.5 } or {}) do
				ask(("range.%s.%s.%s"):format(kind, method, value), function() return set(methods.make(), method, value) end)
			end
			if methods.make then ask(("range.%s.%s.string"):format(kind, method), function() return set(methods.make(), method, "NOPE") end) end
		end
	end
	for _, value in ipairs({ 0, 1, 2 }) do
		ask("range.StatusBar.interpolation." .. value, function() local b = probe.bar(); b:SetMinMaxValues(0, 10, value); b:SetValue(5, value); return "taken" end)
	end
end

-- Fields of a table that a function returned, with their kinds. Texts may be about people, so only their kind is kept.
local function fields(it)
	if type(it) ~= "table" then return describe(it) end
	local out = {}
	for key, value in pairs(it) do
		local plain = not issecretvalue(value) and (type(value) == "number" or type(value) == "boolean")
		out[#out + 1] = tostring(key) .. "=" .. (plain and tostring(value) or issecretvalue(value) and describe(value) or type(value))
	end
	return sorted(out)
end

local function defaults()
	ask("default.InCinematic", InCinematic)
	ask("default.functions", function()
		local out = {}
		for _, name in ipairs({ "PickupCompanion", "GetPetActionsUsable", "BNRequestInviteFriend", "Sound_GameSystem_RestartSoundSystem", "IsWargame", "IsChatAFK", "IsChatDND", "Screenshot", "FlashClientIcon" }) do
			out[#out + 1] = name .. "=" .. type(_G[name])
		end
		return sorted(out)
	end)
	ask("default.GetPetActionsUsable", function() return GetPetActionsUsable() end)
	for _, id in ipairs({ 0, 1, 82, 238 }) do ask("default.GetUICameraInfo." .. id, GetUICameraInfo, id) end
	ask("default.quests-on-map", function()
		local map = C_Map.GetBestMapForUnit("player")
		local list = map and C_TaskQuest.GetQuestsOnMap(map)
		return map, list and #list, list and fields(list[1])
	end)
	ask("default.quest-log", function()
		local out = {}
		for i = 1, math.min(C_QuestLog.GetNumQuestLogEntries(), 4) do out[i] = fields(C_QuestLog.GetInfo(i)) end
		return table.concat(out, "\n")
	end)
	ask("default.quest-log.outside", function() return C_QuestLog.GetInfo(999) end)
	ask("default.community-line", function() local info, club, stream, kind = C_Club.GetInfoFromLastCommunityChatLine(); return type(info), type(club), type(stream), type(kind) end)
	ask("default.voices", function()
		local out = {}
		for i, voice in ipairs(C_VoiceChat.GetTtsVoices()) do out[i] = voice.voiceID .. "=" .. voice.name end
		return table.concat(out, "; ")
	end)
end

-- The amount of the power that an event names, such as COMBO_POINTS.
local function amount(token)
	if issecretvalue(token) then return "of a secret kind" end
	for name, kind in pairs(Enum.PowerType) do
		if name:upper() == token:gsub("_", "") then return describe(UnitPower("player", kind)) end
	end
	return "of an unknown kind"
end

-- Ten seconds of the player's power: when the events come, and by how much it changed. Cast something just before, so that it moves.
local function power()
	local done = probe.wait()
	local resume, updater, start, list = remember(), CreateFrame("Frame"), GetTime(), {}
	ask("pace.regeneration", function() return select(2, UnitPowerType("player")), text(GetPowerRegen()), text(GetManaRegen()), UnitPowerMax("player"), GetHaste() end)
	updater:RegisterUnitEvent("UNIT_POWER_FREQUENT", "player")
	updater:RegisterUnitEvent("UNIT_POWER_UPDATE", "player")
	updater:SetScript("OnEvent", function(_, event, _, kind)
		if #list < 150 then list[#list + 1] = ("%.3f %s %s %s"):format(GetTime() - start, event == "UNIT_POWER_UPDATE" and "U" or "F", describe(kind), amount(kind)) end
	end)
	C_Timer.After(10, function()
		updater:UnregisterAllEvents()
		resume()
		ask("pace.power", function() return UnitAffectingCombat("player"), table.concat(list, "; ") end)
		done()
	end)
end

-- Two texts one after the other, without volume: when each begins and ends.
local function speech()
	local voice = C_VoiceChat.GetTtsVoices()[1]
	if not voice then ask("pace.speech", function() return "no voice" end) return end
	-- Blizzard's chat plays a sound of its own after every text, whoever spoke it, when this option is on.
	if C_TTSSettings.GetSetting(Enum.TtsBoolSetting.PlaySoundSeparatingChatLineBreaks) then
		ask("pace.speech", function() return "not asked: the sound between chat lines is on" end)
		return
	end
	local done = probe.wait()
	local resume, listener, start, list = remember(), CreateFrame("Frame"), GetTime(), {}
	for _, event in ipairs({ "VOICE_CHAT_TTS_PLAYBACK_STARTED", "VOICE_CHAT_TTS_PLAYBACK_FINISHED", "VOICE_CHAT_TTS_PLAYBACK_FAILED" }) do pcall(listener.RegisterEvent, listener, event) end
	listener:SetScript("OnEvent", function(_, event, ...) list[#list + 1] = ("%.2f %s %s"):format(GetTime() - start, event:match("_([A-Z]+)$"), text(...)) end)
	for index, content in ipairs({ "one two three four five", "a second text" }) do ask("pace.speech.answer." .. index, C_VoiceChat.SpeakText, voice.voiceID, content, 0, 0, false) end
	C_Timer.After(9, function()
		listener:UnregisterAllEvents()
		resume()
		ask("pace.speech", function() return table.concat(list, "; ") end)
		done()
	end)
end

-- What a click brings, in which order. A button asks for one; without a click it goes away.
local function clicks()
	if InCombatLockdown() then ask("click.order", function() return "not asked in combat" end) return end
	local resume, list, listener, done = remember(), {}, CreateFrame("Frame"), probe.wait()
	local button = CreateFrame("Button", nil, UIParent, "UIPanelButtonTemplate")
	button:SetSize(260, 40); button:SetPoint("CENTER", 0, 160); button:SetFrameStrata("DIALOG")
	button:SetText("Mecha Probe: click me, left and right")
	button:RegisterForClicks("AnyUp")
	local function note(what, ...) if #list < 40 then list[#list + 1] = strtrim(what .. " " .. strjoin(" ", ...)) end end
	for _, script in ipairs({ "PreClick", "OnMouseDown", "OnMouseUp", "OnClick", "PostClick" }) do button:HookScript(script, function(_, mouse) note(script, mouse) end) end
	for _, event in ipairs({ "GLOBAL_MOUSE_DOWN", "GLOBAL_MOUSE_UP", "GLOBAL_REGION_MOUSE_DOWN", "GLOBAL_REGION_MOUSE_UP" }) do pcall(listener.RegisterEvent, listener, event) end
	listener:SetScript("OnEvent", function(_, event, region, mouse)
		if not event:find("REGION") then note(event, tostring(region)) return end
		local ok, name = pcall(function() return region == button and "the button" or region == nil and "nil" or region:GetDebugName() end)
		note(event, ok and tostring(name) or "unreadable", tostring(mouse))
	end)
	C_Timer.After(20, function()
		listener:UnregisterAllEvents(); button:Hide()
		resume()
		ask("click.order", function() return #list == 0 and "no click" or table.concat(list, "; ") end)
		done()
	end)
end

probe.once.remainingMacros = oddMacros
probe.once.remainingTexts = texts
probe.once.remainingRanges = ranges
probe.once.remainingDefaults = defaults
probe.once.remainingPower = power
probe.once.remainingSpeech = speech
probe.once.remainingClicks = clicks
