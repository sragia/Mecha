-- Cooldowns and circles that stand still, to be compared with a screenshot of the client. /cooldowncard shows and hides them.
-- In the game: type /cooldowncard, wait two seconds and take a picture of the whole screen.
local CELL, STEP, COLUMNS = 64, 100, 12
local ICON, RING = "Interface\\Icons\\INV_Misc_QuestionMark", "Interface\\Delves\\delves-companion-progress-fill"
local card

local function build()
	local _, height = GetPhysicalScreenSize()
	card = CreateFrame("Frame", nil, UIParent); card:SetFrameStrata("TOOLTIP"); card:SetIgnoreParentScale(true); card:SetIgnoreParentAlpha(true)
	card:SetScale(768 / height * 2); card:SetPoint("CENTER"); card:SetSize(COLUMNS * STEP + 20, 4 * (STEP + 20) + 20)
	local back = card:CreateTexture(nil, "BACKGROUND"); back:SetAllPoints(); back:SetColorTexture(0.25, 0.25, 0.25)
	local count = 0

	-- White on the left and black on the right, so that colour and alpha of what is drawn can both be read.
	local function cell(label, width)
		local f = CreateFrame("Frame", nil, card); f:SetSize(width or CELL, CELL)
		f:SetPoint("TOPLEFT", 20 + (count % COLUMNS) * STEP, -20 - math.floor(count / COLUMNS) * (STEP + 20)); count = count + 1
		local white, black = f:CreateTexture(nil, "BACKGROUND"), f:CreateTexture(nil, "BACKGROUND")
		white:SetColorTexture(1, 1, 1); white:SetPoint("TOPLEFT"); white:SetPoint("BOTTOMRIGHT", f, "BOTTOM")
		black:SetColorTexture(0, 0, 0); black:SetPoint("TOPLEFT", f, "TOP"); black:SetPoint("BOTTOMRIGHT")
		local s = card:CreateFontString(nil, "OVERLAY", "GameFontNormalSmall"); s:SetPoint("TOP", f, "BOTTOM", 0, -3); s:SetWidth(STEP - 4); s:SetText(count .. " " .. label)
		return f
	end
	local function cooldown(label, passed, setup, plain, width)
		local f = cell(label, width)
		local cd = CreateFrame("Cooldown", nil, f, not plain and "CooldownFrameTemplate" or nil); cd:SetAllPoints(); cd:SetHideCountdownNumbers(true)
		if setup then setup(cd, f) end
		cd:SetCooldown(GetTime() - passed, 10); cd:Pause()
		return cd
	end

	cooldown("template 2/10", 2)
	cooldown("reverse", 2, function(cd) cd:SetReverse(true) end)
	cooldown("start 90", 2, function(cd) cd:SetRotation(math.pi / 2) end)
	cooldown("start 90 reverse", 2, function(cd) cd:SetRotation(math.pi / 2); cd:SetReverse(true) end)
	cooldown("swipe 1,0,0", 2, function(cd) cd:SetSwipeColor(1, 0, 0) end)
	cooldown("swipe 1,0,0,0.5", 2, function(cd) cd:SetSwipeColor(1, 0, 0, 0.5) end)
	cooldown("swipe file, no colour", 2, function(cd) cd:SetSwipeTexture(ICON) end)
	cooldown("swipe file, colour", 2, function(cd) cd:SetSwipeTexture(ICON, 1, 1, 1, 1) end)
	cooldown("edge 0.3,0.6,1", 2, function(cd) cd:SetEdgeColor(0.3, 0.6, 1) end)
	cooldown("edge alpha 0.5, 3 no.", 2, function(cd) cd:SetEdgeColor(1, 1, 1, 0.5); cd:SetEdgeColor(1, 1, 1) end)
	cooldown("edge scale 1", 2, function(cd) cd:SetEdgeScale(1) end)
	cooldown("edge scale 2", 2, function(cd) cd:SetEdgeScale(2) end)

	cooldown("edge to a corner", 1.25)
	cooldown("circular edge", 1.25, function(cd) cd:SetUseCircularEdge(true) end)
	cooldown("alone", 2, nil, true)
	cooldown("alone, colour", 2, function(cd) cd:SetSwipeColor(0, 0.5, 1, 0.8) end, true)
	cooldown("alone, file", 2, function(cd) cd:SetSwipeTexture(ICON) end, true)
	cooldown("alone, no file", 2, function(cd) cd:SetSwipeTexture("") end, true)
	cooldown("range of the file", 2, function(cd) cd:SetSwipeTexture(ICON, 1, 1, 1, 1); cd:SetTexCoordRange(CreateVector2D(0.25, 0.25), CreateVector2D(0.75, 0.75)) end)
	cooldown("ring art start 180", 3, function(cd) cd:SetSwipeTexture(RING, 1, 1, 1, 1); cd:SetReverse(true); cd:SetRotation(math.pi) end)
	cooldown("alpha 0.5", 2, function(cd) cd:SetAlpha(0.5) end)
	cooldown("just started", 0)
	cooldown("just started reverse", 0, function(cd) cd:SetReverse(true) end)
	cooldown("wide", 3, nil, false, 90)

	-- The numbers, with the font and the place that the client chooses for the size of the frame.
	for _, size in ipairs({ 16, 24, 36, 45, 64 }) do
		cooldown("numbers " .. size, 2, function(cd) cd:SetHideCountdownNumbers(false); cd:SetDrawSwipe(false); cd:SetDrawEdge(false); cd:ClearAllPoints(); cd:SetPoint("CENTER"); cd:SetSize(size, size) end)
	end

	-- Circles: 1 is the whole picture; the offsets and the feather are the questions.
	local function circle(label, setup)
		local t = cell(label):CreateTexture(nil, "ARTWORK"); t:SetAllPoints(); t:SetColorTexture(0, 0.5, 1); setup(t)
	end
	circle("percent 0.25", function(t) t:SetRadialProgressBarPercent(0.25) end)
	circle("start 0.125", function(t) t:SetRadialProgressBarPercent(0.25); t:SetRadialProgressBarStartOffset(0.125) end)
	circle("start 0.125 reverse", function(t) t:SetRadialProgressBarPercent(0.25); t:SetRadialProgressBarStartOffset(0.125); t:SetRadialProgressBarReverse(true) end)
	circle("end 0.25", function(t) t:SetRadialProgressBarEndOffset(0.25) end)
	circle("start and end 0.25", function(t) t:SetRadialProgressBarStartOffset(0.25); t:SetRadialProgressBarEndOffset(0.25) end)
	circle("half, end 0.25", function(t) t:SetRadialProgressBarPercent(0.5); t:SetRadialProgressBarEndOffset(0.25) end)
	circle("feather 0.25", function(t) t:SetRadialProgressBarPercent(0.5); t:SetRadialProgressBarFeather(0.25) end)
	circle("feather 1", function(t) t:SetRadialProgressBarPercent(0.5); t:SetRadialProgressBarFeather(1) end)
	circle("turned 90", function(t) t:SetTexture(ICON); t:SetRadialProgressBarPercent(0.25); t:SetRotation(math.pi / 2) end)
	circle("half of the file", function(t) t:SetTexture(ICON); t:SetTexCoord(0, 0.5, 0, 1); t:SetRadialProgressBarPercent(0.25) end)
	for _, reverse in ipairs({ false, true }) do
		local b = CreateFrame("StatusBar", nil, cell(reverse and "bar 0.25, SetReverseFill" or "bar 0.25")); b:SetAllPoints(); b:SetStatusBarTexture("Interface\\Buttons\\WHITE8X8"); b:SetStatusBarColor(0, 0.5, 1)
		b:SetMinMaxValues(0, 1); b:SetValue(0.25); b:SetReverseFill(reverse); b:SetRenderMode(Enum.StatusBarRenderMode.Radial)
	end
end

SLASH_COOLDOWNCARD1 = "/cooldowncard"
SlashCmdList.COOLDOWNCARD = function()
	if card then card:SetShown(not card:IsShown()) else build() end
end
