-- What the other cards left open, on one page for one screenshot. /nextcard shows and hides it.
-- In the game: type /nextcard, do what the line at the bottom of the page says, and take a picture of the whole screen.
local CELL, STEP, ROW, COLUMNS = 64, 100, 120, 12
local ICON = "Interface\\Icons\\INV_Misc_QuestionMark"
local TEXT_HEIGHT = 140
local MAX_LINES = 60
local card

local function build()
	local _, height = GetPhysicalScreenSize()
	card = CreateFrame("Frame", nil, UIParent); card:SetFrameStrata("TOOLTIP"); card:SetIgnoreParentScale(true); card:SetIgnoreParentAlpha(true)
	card:SetScale(768 / height * 2); card:SetPoint("CENTER"); card:SetSize(COLUMNS * STEP + 20, 2 * ROW + 20 + TEXT_HEIGHT)
	local back = card:CreateTexture(nil, "BACKGROUND"); back:SetAllPoints(); back:SetColorTexture(0.25, 0.25, 0.25)
	local count = 0

	-- White on the left and black on the right, so that colour and alpha of what is drawn can both be read.
	local function cell(label, plain, width, cellHeight)
		local f = CreateFrame("Frame", nil, card); f:SetSize(width or CELL, cellHeight or CELL)
		f:SetPoint("CENTER", card, "TOPLEFT", 20 + CELL / 2 + (count % COLUMNS) * STEP, -20 - CELL / 2 - math.floor(count / COLUMNS) * ROW); count = count + 1
		if not plain then
			local white, black = f:CreateTexture(nil, "BACKGROUND"), f:CreateTexture(nil, "BACKGROUND")
			white:SetColorTexture(1, 1, 1); white:SetPoint("TOPLEFT"); white:SetPoint("BOTTOMRIGHT", f, "BOTTOM")
			black:SetColorTexture(0, 0, 0); black:SetPoint("TOPLEFT", f, "TOP"); black:SetPoint("BOTTOMRIGHT")
		end
		local s = card:CreateFontString(nil, "OVERLAY", "GameFontNormalSmall"); s:SetPoint("TOP", f, "CENTER", 0, -CELL / 2 - 3); s:SetWidth(STEP - 4); s:SetText(count .. " " .. label)
		return f
	end

	-- 1 to 6: the edge of a cooldown, 45 degrees from the top.
	local function cooldown(label, setup, width, cellHeight)
		local cd = CreateFrame("Cooldown", nil, cell(label, false, width, cellHeight), "CooldownFrameTemplate"); cd:SetAllPoints(); cd:SetHideCountdownNumbers(true)
		setup(cd)
		cd:SetCooldown(GetTime() - 1.25, 10); cd:Pause()
	end
	cooldown("circular, scale 1", function(cd) cd:SetUseCircularEdge(true); cd:SetEdgeScale(1) end)
	cooldown("circular, scale 2", function(cd) cd:SetUseCircularEdge(true); cd:SetEdgeScale(2) end)
	cooldown("circular, scale 0.5", function(cd) cd:SetUseCircularEdge(true); cd:SetEdgeScale(0.5) end)
	cooldown("scale 0.5", function(cd) cd:SetEdgeScale(0.5) end)
	cooldown("high frame", function() end, 40, 64)
	cooldown("circular, wide frame", function(cd) cd:SetUseCircularEdge(true) end, 90, 64)

	-- 7 to 12: a circle with a soft end.
	local function circle(label, percent, feather, more)
		local t = cell(label):CreateTexture(nil, "ARTWORK"); t:SetAllPoints(); t:SetColorTexture(0, 0.5, 1)
		t:SetRadialProgressBarPercent(percent); t:SetRadialProgressBarFeather(feather)
		if more then more(t) end
	end
	circle("half, feather, reverse", 0.5, 0.25, function(t) t:SetRadialProgressBarReverse(true) end)
	circle("whole, feather 0.25", 1, 0.25)
	circle("0.1, feather 0.25", 0.1, 0.25)
	circle("0, feather 0.25", 0, 0.25)
	circle("whole, end 0.25, feather", 1, 0.25, function(t) t:SetRadialProgressBarEndOffset(0.25) end)
	circle("whole, start 0.25, feather", 1, 0.25, function(t) t:SetRadialProgressBarStartOffset(0.25) end)

	-- 13 to 16: does the cut move with the frame? Grey is where the frame is without its animation.
	-- An animation cannot start later than after 60 seconds, so it stands still in the middle of 100.
	local function play(owner, target, kind, setup)
		local group = owner:CreateAnimationGroup(); local a = group:CreateAnimation(kind)
		a:SetTarget(target); a:SetDuration(100); setup(a); group:Play(false, 50); group:Pause()
	end
	local function cut(label, moves)
		local f = cell(label, true, 40, 40); local place = f:CreateTexture(nil, "BACKGROUND"); place:SetAllPoints(); place:SetColorTexture(0.5, 0.5, 0.5)
		local clip = CreateFrame("Frame", nil, f); clip:SetAllPoints(); clip:SetClipsChildren(true)
		local t = clip:CreateTexture(nil, "ARTWORK"); t:SetTexture(ICON); t:SetSize(60, 60); t:SetPoint("CENTER")
		moves(f, clip, t)
	end
	local function move(a) a:SetOffset(40, 0) end
	cut("cut", function() end)
	cut("cut, frame moves 20", function(f, clip) play(f, clip, "Translation", move) end)
	cut("cut, picture moves 20", function(f, _, t) play(f, t, "Translation", move) end)
	cut("cut, parent moves 20", function(f) play(f, f, "Translation", move) end)

	-- 17 to 20: a text of two lines that grows by a half.
	local function text(label, mode, corner, grows)
		local f = cell(label, true, 60, 40); local place = f:CreateTexture(nil, "BACKGROUND"); place:SetAllPoints(); place:SetColorTexture(0, 0, 0)
		local s = f:CreateFontString(nil, "ARTWORK", "GameFontHighlight"); s:SetAllPoints(); s:SetText("Abg fj\nHx"); s:SetJustifyH(corner and "RIGHT" or "CENTER"); s:SetJustifyV(corner and "BOTTOM" or "MIDDLE")
		s:SetScaleAnimationMode(mode)
		if grows then play(f, s, "Scale", function(a) a:SetScaleFrom(1.5, 1.5); a:SetScaleTo(1.5, 1.5) end) end
	end
	local MODE = Enum.FontStringScaleAnimationMode
	text("two lines", MODE.FontSize, false, false)
	text("font, 1.5", MODE.FontSize, false, true)
	text("font, 1.5, corner", MODE.FontSize, true, true)
	text("vertex, 1.5", MODE.Vertex, false, true)

	-- 21 to 24: which frame do the events of the mouse name, and when? The answers are written below.
	local log, lines = card:CreateFontString(nil, "OVERLAY", "GameFontHighlightSmall"), {}
	log:SetPoint("TOPLEFT", 20, -2 * ROW - 45); log:SetWidth(COLUMNS * STEP - 20); log:SetJustifyH("LEFT")
	local help = card:CreateFontString(nil, "OVERLAY", "GameFontNormal"); help:SetPoint("TOPLEFT", 20, -2 * ROW - 20)
	help:SetText("Click squares 21, 22, 23 and 24 once each with the left button, then once into the world beside this page. Then take the picture.")
	local function note(entry)
		if #lines < MAX_LINES then lines[#lines + 1] = entry end
		log:SetText(table.concat(lines, "   "))
	end
	local function nameOf(region)
		if region == nil then return "nil" end
		return region == WorldFrame and "WorldFrame" or region.probeName or region.GetDebugName and region:GetDebugName() or type(region)
	end
	local function square(label, kind, colour, name)
		local f = CreateFrame(kind, nil, cell(label, true)); f:SetAllPoints(); f:EnableMouse(true); f.probeName = name
		local t = f:CreateTexture(nil, "BACKGROUND"); t:SetAllPoints(); t:SetColorTexture(unpack(colour))
		f:SetScript("OnMouseDown", function() note(name .. " down") end)
		f:SetScript("OnMouseUp", function() note(name .. " up") end)
		if kind == "Button" then f:SetScript("OnClick", function() note(name .. " click") end) end
		return f, t
	end
	square("button", "Button", { 0, 0.6, 0.3 }, "Button")
	do
		local below = square("lets the click through", "Button", { 0.8, 0.2, 0.2 }, "Below")
		local top = CreateFrame("Frame", nil, below); top:SetAllPoints(); top:EnableMouse(true); top.probeName = "Top"; top:SetPropagateMouseClicks(true)
		top:SetScript("OnMouseDown", function() note("Top down") end)
	end
	square("hides on click", "Button", { 0.3, 0.4, 0.9 }, "Hider"):HookScript("OnClick", function(self) self:Hide() end)
	do
		local f, t = square("picture takes the mouse", "Frame", { 0.9, 0.7, 0.1 }, "Owner")
		t.probeName = "Picture"; t:EnableMouse(true); f:EnableMouse(false)
	end
	local events = CreateFrame("Frame", nil, card)
	for _, event in ipairs({ "GLOBAL_MOUSE_DOWN", "GLOBAL_MOUSE_UP", "GLOBAL_REGION_MOUSE_DOWN", "GLOBAL_REGION_MOUSE_UP" }) do events:RegisterEvent(event) end
	events:SetScript("OnEvent", function(_, event, first)
		if not card:IsVisible() then return end
		local direction = event:match("DOWN") and "DOWN" or "UP"
		note(event:find("REGION", 1, true) and ("REGION_%s(%s)"):format(direction, nameOf(first)) or direction)
	end)
end

SLASH_NEXTCARD1 = "/nextcard"
SlashCmdList.NEXTCARD = function()
	if card then card:SetShown(not card:IsShown()) else build() end
end
