-- Text, textures and tooltips. Asked once, by /mechaprobe.
-- Some answers come up to two seconds later. What must be shown sits in the corner, too faint to notice.
local _, probe = ...
local ask, holder = probe.ask, probe.holder

local function render()
	local FRIZ, ARIAL, ICON = "Fonts\\FRIZQT__.TTF", "Fonts\\ARIALN.TTF", "Interface\\Icons\\INV_Misc_QuestionMark"
	local FOX = "The quick brown fox"
	local resume, corner = probe.remember(), CreateFrame("Frame", nil, UIParent)
	corner:SetSize(1, 1); corner:SetPoint("BOTTOMLEFT"); corner:SetAlpha(0.01)
	local function text(face, size, flags, parent)
		local f = (parent or holder):CreateFontString()
		f:SetFont(face or FRIZ, size or 12, flags or "")
		return f
	end
	local function widthOf(f, words) f:SetText(words); return f:GetStringWidth() end
	local function add(list, ...) for i = 1, select("#", ...) do list[#list + 1] = (select(i, ...)) end end

	-- How far each letter moves the next one: the width of two minus the width of one.
	for name, font in pairs({ ["FRIZQT.12"] = { FRIZ, 12 }, ["FRIZQT.16"] = { FRIZ, 16 }, ["ARIALN.12"] = { ARIAL, 12 } }) do
		ask("text.advance." .. name, function()
			local f, list = text(font[1], font[2]), {}
			for letter in ("abcdefghijklmnopqrstuvwxyzAMTVW0159 .,:%/-"):gmatch(".") do add(list, widthOf(f, letter .. letter) - widthOf(f, letter)) end
			return unpack(list)
		end)
	end
	-- One letter alone, the same letters in another order (kerning), and spaces and line breaks at the ends.
	ask("text.single", function()
		local f, list = text(), {}
		for letter in ("aiWfj1. "):gmatch(".") do add(list, widthOf(f, letter)) end
		add(list, widthOf(f, "AVAVA"), widthOf(f, "AAVVA"), widthOf(f, "ToToT"), widthOf(f, "TTooT"))
		return unpack(list)
	end)
	ask("text.ends", function()
		local f, list = text(), {}
		for _, words in ipairs({ "abc", "abc ", "abc   ", " abc", "abc\n", "abc\n\nabc" }) do add(list, widthOf(f, words), f:GetStringHeight(), f:GetNumLines()) end
		return unpack(list)
	end)
	ask("text.empty", function()
		local never, empty, space, list = text(), text(), text(), {}
		empty:SetText(""); space:SetText(" ")
		for _, f in ipairs({ never, empty, space }) do
			f:SetPoint("CENTER", UIParent)
			local left, _, width, height = f:GetRect()
			add(list, f:GetWidth(), f:GetHeight(), f:GetStringHeight(), f:GetNumLines(), left ~= nil, width or -1, height or -1)
		end
		return unpack(list)
	end)
	ask("text.sizes", function()
		local list = {}
		for _, size in ipairs({ 6, 7, 8, 11, 12.5, 13, 13.2, 15, 20, 22, 30, 40 }) do local f = text(FRIZ, size); add(list, widthOf(f, FOX), f:GetLineHeight()) end
		return unpack(list)
	end)
	ask("text.scales", function()
		local list = {}
		for _, scale in ipairs({ 0.5, 0.71, 0.9, 1.1, 1.5, 2.5 }) do
			local parent = CreateFrame("Frame", nil, holder); parent:SetScale(scale)
			local f = text(FRIZ, 12, "", parent); add(list, widthOf(f, FOX), f:GetLineHeight())
		end
		return unpack(list)
	end)
	ask("text.other-faces", function()
		local list = {}
		for _, face in ipairs({ "MORPHEUS", "SKURRI" }) do
			for _, size in ipairs({ 14, 24 }) do local f = text("Fonts\\" .. face .. ".TTF", size); add(list, widthOf(f, FOX), f:GetLineHeight(), f:GetStringHeight()) end
		end
		return unpack(list)
	end)
	ask("text.text-scale", function()
		local f, list = text(), {}
		f:SetText(FOX)
		for _, scale in ipairs({ 1.1, 2 }) do
			f:SetTextScale(scale)
			add(list, f:GetStringWidth(), f:GetUnboundedStringWidth(), f:GetStringHeight(), f:GetLineHeight(), f:GetWidth(), f:GetHeight(), (select(2, f:GetFont())))
		end
		return unpack(list)
	end)
	ask("text.smooth-scaling", function()
		local list = {}
		for _, size in ipairs({ 12, 13.2 }) do
			local f = text(FRIZ, size); f:SetSmoothScaling(true)
			add(list, widthOf(f, FOX), f:GetStringHeight(), f:GetLineHeight(), widthOf(f, "aa") - widthOf(f, "a"))
		end
		return unpack(list)
	end)
	-- The narrowest box in which words stay on one line, next to their width; then a word that is too long for its box.
	ask("text.wrap-limit", function()
		local f, list = text(), {}
		for _, words in ipairs({ "hello world", FOX }) do
			f:SetWidth(0); f:SetText(words)
			local width = f:GetUnboundedStringWidth()
			local narrow = width - 6
			f:SetWidth(narrow)
			while f:GetNumLines() > 1 and narrow < width + 6 do narrow = narrow + 0.1; f:SetWidth(narrow) end
			add(list, width, narrow, f:GetStringWidth())
		end
		f:SetWidth(30); f:SetText("Incomprehensibilities"); add(list, f:GetNumLines(), f:GetStringWidth(), f:GetStringHeight(), f:IsTruncated())
		return unpack(list)
	end)
	ask("text.wrapped", function()
		local f, list = text(), {}
		f:SetWidth(60); f:SetText("The quick brown fox jumps over the lazy dog")
		local function look() add(list, f:GetNumLines(), f:GetStringWidth(), f:GetWrappedWidth(), f:GetStringHeight(), f:GetHeight()) end
		look(); f:SetSpacing(4); look(); f:SetMaxLines(2); look(); f:SetMaxLines(0); f:SetIndentedWordWrap(true); look()
		return unpack(list)
	end)
	ask("text.truncated", function()
		local f = text()
		f:SetWordWrap(false); f:SetWidth(50); f:SetText(FOX)
		return f:GetStringWidth(), f:GetUnboundedStringWidth(), f:GetWidth(), f:IsTruncated(), f:GetNumLines(), widthOf(f, "..."), widthOf(f, "The q")
	end)
	ask("text.icons", function()
		local f, list = text(), {}
		for _, size in ipairs({ "0", "16", "32", "16:32", "16:16:0:5" }) do add(list, widthOf(f, "|T" .. ICON .. ":" .. size .. "|t"), f:GetStringHeight()) end
		add(list, widthOf(f, "a|T" .. ICON .. ":32|ta"), f:GetStringHeight(), widthOf(f, "a\na|T" .. ICON .. ":32|ta\na"), f:GetStringHeight())
		add(list, widthOf(f, "|A:common-icon-checkmark:16:16|a"), f:GetStringHeight())
		return unpack(list)
	end)
	-- Is a colour name that does not exist removed from the text, or shown?
	ask("text.colour-names", function()
		local f = text()
		return widthOf(f, "abc"), widthOf(f, "|cnGREEN_FONT_COLOR:abc|r"), widthOf(f, "|cnMECHA_NO_COLOR:abc|r"), widthOf(f, "|cff00ff00abc|r"), widthOf(f, "|cnGREEN_FONT_COLOR:abc"), widthOf(f, "|cn")
	end)

	-- What a bar does with its picture: the size and place of the picture for each value, and which part of the file it shows.
	-- Other frames are anchored to it, for example the spark of a cast bar.
	for name, setup in pairs({
		horizontal = function() end,
		vertical = function(b) b:SetOrientation("VERTICAL") end,
		reverse = function(b) b:SetReverseFill(true) end,
		["vertical-reverse"] = function(b) b:SetOrientation("VERTICAL"); b:SetReverseFill(true) end,
		center = function(b) b:SetFillStyle(Enum.StatusBarFillStyle.Center) end,
	}) do
		ask("bar.fill." .. name, function()
			local b = CreateFrame("StatusBar", nil, holder); b:SetSize(100, 10); b:SetPoint("CENTER", UIParent)
			b:SetStatusBarTexture(ICON); b:SetMinMaxValues(0, 100); setup(b)
			local list, t = {}, b:GetStatusBarTexture()
			local after = CreateFrame("Frame", nil, b); after:SetSize(5, 5); after:SetPoint("CENTER", t, "RIGHT")
			for _, value in ipairs({ 0, 1, 50, 100 }) do
				b:SetValue(value)
				add(list, value, t:GetWidth(), t:GetHeight(), t:IsShown(), t:GetNumPoints(), after:GetLeft() and after:GetCenter() - b:GetLeft() or "nowhere")
				if value == 0 or value == 50 then add(list, t:GetTexCoord()) end
			end
			return unpack(list)
		end)
	end
	-- The same when the picture is an own texture with own points, and when the bar has no size yet.
	ask("bar.own-texture", function()
		local b = CreateFrame("StatusBar", nil, holder); b:SetSize(100, 10); b:SetPoint("CENTER", UIParent)
		local t = b:CreateTexture(); t:SetTexture(ICON); t:SetPoint("TOPLEFT", 10, -2); t:SetSize(30, 4)
		b:SetMinMaxValues(0, 100); b:SetValue(50); b:SetStatusBarTexture(t)
		local point, to, relative, x, y = t:GetPoint(1)
		return t:GetNumPoints(), point, to == b, relative, x, y, t:GetWidth(), t:GetHeight(), t:GetLeft() - b:GetLeft(), (t:GetDrawLayer())
	end)
	ask("bar.no-size", function()
		local b = CreateFrame("StatusBar", nil, holder)
		b:SetStatusBarTexture(ICON); b:SetMinMaxValues(0, 100); b:SetValue(50)
		local t = b:GetStatusBarTexture()
		return t:GetNumPoints(), t:GetWidth(), t:GetHeight(), t:GetLeft()
	end)
	-- As a circle: who gets the value, and does the picture still change its size?
	ask("bar.radial", function()
		local b, list = CreateFrame("StatusBar", nil, holder), {}
		b:SetSize(40, 40); b:SetPoint("CENTER", UIParent); b:SetStatusBarTexture(ICON); b:SetMinMaxValues(0, 100); b:SetRenderMode(Enum.StatusBarRenderMode.Radial)
		local t = b:GetStatusBarTexture()
		for _, value in ipairs({ 0, 25, 100 }) do b:SetValue(value); add(list, t:GetWidth(), t:GetHeight(), t:GetRadialProgressBarPercent()) end
		return b:GetRenderMode(), t:GetRadialProgressBarReverse(), t:GetRadialProgressBarStartOffset(), t:GetRadialProgressBarEndOffset(), unpack(list)
	end)

	-- Bars that move by themselves: with a timer, and smoothly to a value. Each is looked at when it starts, after a while and at the end.
	local moving, EASE = {}, Enum.StatusBarInterpolation.ExponentialEaseOut
	local function movingBar(name, parent)
		local b, seen = CreateFrame("StatusBar", nil, parent or corner), { changes = 0 }
		b:SetSize(100, 10); b:SetPoint("CENTER", UIParent); b:SetStatusBarTexture(ICON); b:SetMinMaxValues(0, 7); b:SetValue(3)
		b:SetScript("OnValueChanged", function(_, value) seen.changes, seen.last = seen.changes + 1, value end)
		moving[name] = function() return seen.changes, seen.last, b:GetValue(), b:GetInterpolatedValue(), b:IsInterpolating(), b:GetStatusBarTexture():GetWidth(), b:GetMinMaxValues() end
		return b, moving[name]
	end
	local function timer(seconds) local d = C_DurationUtil.CreateDuration(); d:SetTimeFromStart(GetTime(), seconds); return d end
	local DIRECTION = Enum.StatusBarTimerDirection
	local function begin(name, fn, parent)
		local b, look = movingBar(name, parent)
		ask("bar.moving." .. name .. ".start", function() fn(b); return look() end)
		return b
	end
	begin("timer", function(b) b:SetTimerDuration(timer(2)) end)
	begin("timer-remaining", function(b) b:SetTimerDuration(timer(2), nil, DIRECTION.RemainingTime) end)
	begin("timer-smooth", function(b) b:SetTimerDuration(timer(2), EASE) end)
	begin("timer-ends", function(b) b:SetTimerDuration(timer(0.3)) end)
	begin("timer-remaining-ends", function(b) b:SetTimerDuration(timer(0.3), nil, DIRECTION.RemainingTime) end)
	begin("timer-empty", function(b) b:SetTimerDuration(C_DurationUtil.CreateDuration()) end)
	begin("timer-hidden", function(b) b:SetTimerDuration(timer(2)) end, holder)
	begin("timer-then-value", function(b) b:SetTimerDuration(timer(2)); b:SetValue(5) end)
	begin("timer-then-range", function(b) b:SetTimerDuration(timer(2)); b:SetMinMaxValues(0, 50) end)
	-- Does a change of the duration reach the bar, or did the bar take a copy?
	local changed = timer(100)
	begin("timer-changed", function(b) b:SetTimerDuration(changed); changed:SetTimeFromStart(GetTime(), 2) end)
	ask("bar.timer-object", function()
		local b, d = CreateFrame("StatusBar", nil, holder), timer(2)
		local before = b:GetTimerDuration()
		b:SetTimerDuration(d)
		return before, b:GetTimerDuration() == d, b:GetTimerDuration():GetTotalDuration(), pcall(b.SetTimerDuration, b, nil)
	end)
	begin("smooth-hidden", function(b) b:SetValue(7, EASE) end, holder)
	begin("smooth-range", function(b) b:SetMinMaxValues(0, 100, EASE) end)
	begin("smooth-stopped", function(b) b:SetValue(7, EASE); b:SetToTargetValue() end)
	begin("smooth-same", function(b) b:SetValue(3, EASE) end)
	-- The way of a smooth bar: seconds and value, for the first frames and later at some distance.
	local smooth, way, begun = begin("smooth", function(b) b:SetMinMaxValues(0, 100); b:SetValue(0); b:SetValue(100, EASE) end), {}, GetTimePreciseSec()
	local final
	smooth:SetScript("OnUpdate", function(b, elapsed)
		local passed, value = GetTimePreciseSec() - begun, b:GetInterpolatedValue()
		if #way < 8 or passed > #way * 0.05 and #way < 24 then way[#way + 1] = ("%.4f %.4f %.9g %.4f"):format(passed, elapsed, value, b:GetStatusBarTexture():GetWidth()) end
		if not b:IsInterpolating() then final = final or ("%.4f %.9g"):format(passed, value) end
	end)
	local mask = corner:CreateMaskTexture(); mask:SetTexture("Interface\\CharacterFrame\\TempPortraitAlphaMask"); mask:SetPoint("CENTER", UIParent)

	-- How many frames and seconds a file takes that nothing else has loaded, and whether a second texture knows its size at once.
	local file, frames, start = "Interface\\Icons\\INV_Misc_Fish_35", 0, GetTime()
	local fish = corner:CreateTexture(); fish:SetTexture(file); fish:SetPoint("CENTER", UIParent)
	corner:SetScript("OnUpdate", function()
		frames = frames + 1
		if fish:GetWidth() == 0 and frames < 200 then return end
		corner:SetScript("OnUpdate", nil)
		local second = corner:CreateTexture(); second:SetTexture(file)
		resume()
		ask("texture.loading", function() return frames, GetTime() - start, fish:GetWidth(), second:GetWidth() end)
	end)

	-- Does a file load for a texture that nobody can see: in a hidden frame, hidden itself, or fully transparent?
	local unseen = { holder:CreateTexture(), corner:CreateTexture(), corner:CreateTexture() }
	for i, t in ipairs(unseen) do t:SetTexture("Interface\\Icons\\INV_Misc_Fish_" .. (35 + i)); t:SetPoint("CENTER", UIParent) end
	unseen[2]:Hide(); unseen[3]:SetAlpha(0)

	-- Where the text cursor stands and how high it is. The boxes never take the keyboard.
	local cursors = {}
	for position = 0, 3 do
		local e = CreateFrame("EditBox", nil, corner)
		e:SetAutoFocus(false); e:EnableMouse(false); e:SetFont(FRIZ, 12, ""); e:SetSize(100, 20); e:SetPoint("CENTER", UIParent)
		e:SetScript("OnCursorChanged", function(_, x, y, width, height) cursors[position] = { x, y, width, height } end)
		e:SetText("abc"); e:SetCursorPosition(position)
	end

	-- Tooltips: the size around their rows, the gaps, where rows wrap, and what stays of old rows.
	local function tooltip()
		local t = CreateFrame("GameTooltip", "MechaProbeRenderTooltip", corner, "GameTooltipTemplate")
		t:SetOwner(UIParent, "ANCHOR_NONE"); t:SetPoint("CENTER", UIParent)
		return t
	end
	local LONG = "A long line that has to wrap because it was added with the wrap flag set to true, so it takes several rows"
	ask("tooltip.rows", function()
		local t, list = tooltip(), {}
		t:AddLine("Header"); t:AddLine("Body line"); t:AddLine("Last"); t:Show()
		add(list, t:GetWidth(), t:GetHeight())
		for i = 1, 3 do local row = t:GetLeftLine(i); add(list, t:GetTop() - row:GetTop(), row:GetLeft() - t:GetLeft(), row:GetStringWidth(), row:GetWidth(), row:GetHeight()) end
		return unpack(list)
	end)
	ask("tooltip.double-line", function()
		local t = tooltip()
		t:AddLine("H"); t:AddDoubleLine("Left column", "Right column"); t:Show()
		local left, right = t:GetLeftLine(2), t:GetRightLine(2)
		return t:GetWidth(), left:GetStringWidth(), right:GetStringWidth(), right:GetLeft() - left:GetRight(), t:GetRight() - right:GetRight()
	end)
	ask("tooltip.wrap", function()
		local t, list = tooltip(), {}
		t:AddLine("Header"); t:AddLine(LONG, 1, 1, 1, true); t:Show()
		local row = t:GetLeftLine(2)
		add(list, t:GetWidth(), t:GetHeight(), row:GetWidth(), row:GetStringWidth(), row:GetNumLines(), row:GetHeight())
		t:ClearLines(); t:SetMinimumWidth(300); t:AddLine("Header"); t:AddLine(LONG, 1, 1, 1, true); t:Show()
		add(list, t:GetWidth(), t:GetHeight(), row:GetWidth(), row:GetNumLines(), row:GetHeight())
		return unpack(list)
	end)
	ask("tooltip.old-rows", function()
		local t = tooltip()
		t:AddLine("one"); t:AddDoubleLine("two", "right"); t:AddLine("three"); t:Show()
		local second, right = t:GetLeftLine(2), t:GetRightLine(2)
		t:SetText("new")
		local text, shown, rightText, rightShown, lines = second:GetText(), second:IsShown(), right:GetText(), right:IsShown(), t:NumLines()
		t:ClearLines()
		return text, shown, rightText, rightShown, lines, second:GetText(), second:IsShown(), t:NumLines()
	end)
	-- A row with another font: is the tooltip measured again by itself, and does the row keep the font?
	ask("tooltip.row-font", function()
		local t = tooltip()
		t:AddLine("Header"); t:AddLine("Body line"); t:Show()
		local row, before = t:GetLeftLine(2), t:GetHeight()
		row:SetFont(ARIAL, 24, "")
		local atOnce = t:GetHeight()
		t:Show()
		local shownAgain = t:GetHeight()
		t:ClearLines(); t:AddLine("Header"); t:AddLine("Body line"); t:Show()
		return before, atOnce, shownAgain, t:GetHeight(), (select(2, row:GetFont()))
	end)

	C_Timer.After(1.5, function()
		resume()
		for name, look in pairs(moving) do ask("bar.moving." .. name .. ".later", look) end
		ask("bar.smooth", function() return final, table.concat(way, "; ") end)
		ask("edit.cursor", function()
			local list = {}
			for position = 0, 3 do add(list, unpack(cursors[position] or { "no event" })) end
			return unpack(list)
		end)
		-- A mask with a file and no size; then Blizzard's own mask with an atlas, one point and no size.
		ask("texture.masks", function()
			local own = ActionButton1.IconMask
			return mask:GetWidth(), mask:GetHeight(), own:GetWidth(), own:GetHeight(), own:GetNumPoints(), own:GetAtlas(), ActionButton1:GetWidth()
		end)
		ask("texture.loading-unseen", function()
			local list = {}
			for _, t in ipairs(unseen) do add(list, t:GetWidth(), t:IsObjectLoaded()) end
			return unpack(list)
		end)
		corner:Hide()
	end)
end
probe.once.render = render
