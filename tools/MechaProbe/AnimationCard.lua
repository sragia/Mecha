-- Animations that stand still, to be compared with a screenshot of the client. /animationcard shows and hides them.
-- In the game: type /animationcard, wait two seconds and take a picture of the whole screen.
-- Every group lasts a thousand seconds and starts in the middle. Grey lines show where a thing is without its animation.
local CELL, STEP, COLUMNS, HALF = 40, 100, 12, 500
local ICON, WHITE = "Interface\\Icons\\INV_Misc_QuestionMark", "Interface\\Buttons\\WHITE8X8"
local card

local function build()
	local _, height = GetPhysicalScreenSize()
	card = CreateFrame("Frame", nil, UIParent); card:SetFrameStrata("TOOLTIP"); card:SetIgnoreParentScale(true); card:SetIgnoreParentAlpha(true)
	card:SetScale(768 / height * 2); card:SetPoint("CENTER"); card:SetSize(COLUMNS * STEP + 20, 5 * (STEP + 20) + 20)
	local back = card:CreateTexture(nil, "BACKGROUND"); back:SetAllPoints(); back:SetColorTexture(0.12, 0.12, 0.12)
	local count = 0

	local function cell(label, width, height)
		width, height = width or CELL, height or CELL
		local f = CreateFrame("Frame", nil, card); f:SetSize(width, height)
		f:SetPoint("CENTER", card, "TOPLEFT", 10 + STEP * (count % COLUMNS + 0.5), -50 - math.floor(count / COLUMNS) * (STEP + 20)); count = count + 1
		for _, side in ipairs({ { "TOPLEFT", "TOPRIGHT", 0, 1 }, { "BOTTOMLEFT", "BOTTOMRIGHT", 0, 1 }, { "TOPLEFT", "BOTTOMLEFT", 1, 0 }, { "TOPRIGHT", "BOTTOMRIGHT", 1, 0 } }) do
			local line = f:CreateTexture(nil, "BACKGROUND"); line:SetColorTexture(0.5, 0.5, 0.5); line:SetPoint(side[1]); line:SetPoint(side[2])
			if side[3] == 1 then line:SetWidth(1) else line:SetHeight(1) end
		end
		local s = card:CreateFontString(nil, "OVERLAY", "GameFontNormalSmall"); s:SetPoint("TOP", f, "CENTER", 0, -44); s:SetWidth(STEP - 4); s:SetText(count .. " " .. label)
		return f
	end
	local function icon(f) local t = f:CreateTexture(nil, "ARTWORK"); t:SetAllPoints(); t:SetTexture(ICON); return t end

	-- Settings of an animation: { kind, method = { values }, ... }. Order 1, no delay and a thousand seconds unless it says something else.
	local function animate(group, target, settings)
		local a = group:CreateAnimation(settings[1]); a:SetTarget(target); a:SetOrder(1); a:SetDuration(1000)
		-- The client makes some kinds without their methods (anim.kinds.* of the probe). Their cells stay as they are, and the others are drawn.
		for method, values in pairs(settings) do if type(method) == "string" and a[method] then a[method](a, unpack(values)) end end
		return a
	end
	local function play(owner, target, ...)
		local group = owner:CreateAnimationGroup()
		for i = 1, select("#", ...) do animate(group, target, (select(i, ...))) end
		group:Play(false, HALF)
		return group
	end
	local function picture(label, width, height, ...) local f = cell(label, width, height); local t = icon(f); play(f, t, ...); return t, f end
	local function scale(fromX, fromY, toX, toY, more) local a = more or {}; a[1] = "Scale"; a.SetScaleFrom = { fromX, fromY }; a.SetScaleTo = { toX, toY }; return a end
	local function turn(degrees, more) local a = more or {}; a[1] = "Rotation"; a.SetDegrees = { degrees }; return a end
	local function move(x, y, more) local a = more or {}; a[1] = "Translation"; a.SetOffset = { x, y }; return a end

	-- One animation, and its origin.
	picture("scale 1 to 2", nil, nil, scale(1, 1, 2, 2))
	picture("origin LEFT", nil, nil, scale(1, 1, 2, 2, { SetOrigin = { "LEFT", 0, 0 } }))
	picture("origin TOPRIGHT -20,0", nil, nil, scale(1, 1, 2, 2, { SetOrigin = { "TOPRIGHT", -20, 0 } }))
	picture("SetScale 2", nil, nil, { "Scale", SetScale = { 2, 2 } })
	picture("turn 90", nil, nil, turn(90))
	picture("wide, turn 90", 60, 20, turn(90))
	picture("origin BOTTOMLEFT", nil, nil, turn(90, { SetOrigin = { "BOTTOMLEFT", 0, 0 } }))
	picture("move 40,20", nil, nil, move(40, 20))
	picture("scale in its delay", nil, nil, scale(0.5, 0.5, 2, 2, { SetStartDelay = { 700 } }))
	picture("scale 1.5 is over", nil, nil, scale(1, 1, 1.5, 1.5, { SetDuration = { 200 } }), { "Animation" })
	picture("1.5, then half of 1 to 0.5", nil, nil, scale(1, 1, 1.5, 1.5, { SetDuration = { 250 } }), scale(1, 1, 0.5, 0.5, { SetOrder = { 2 }, SetDuration = { 500 } }))
	picture("1.5 and 0.5 together", nil, nil, scale(1.5, 1.5, 1.5, 1.5), scale(0.5, 0.5, 0.5, 0.5))

	-- Several together: does one change the other, and does it depend on the order of the list?
	picture("move 40, scale 1.5", nil, nil, move(40, 0), scale(1.5, 1.5, 1.5, 1.5))
	picture("scale 1.5, move 40", nil, nil, scale(1.5, 1.5, 1.5, 1.5), move(40, 0))
	picture("move 40, turn 90", nil, nil, move(40, 0), turn(90))
	picture("turn 90, move 40", nil, nil, turn(90), move(40, 0))
	picture("turn 90, scale 2,1", nil, nil, turn(90), scale(2, 1, 2, 1))
	picture("scale 2,1, turn 90", nil, nil, scale(2, 1, 2, 1), turn(90))
	picture("scale LEFT, turn RIGHT", nil, nil, scale(1.5, 1.5, 1.5, 1.5, { SetOrigin = { "LEFT", 0, 0 } }), turn(90, { SetOrigin = { "RIGHT", 0, 0 } }))
	picture("two turns 90 0.2 over", nil, nil, turn(90, { SetDuration = { 200 } }), turn(90))
	do local t = picture("SetRotation 45, turn 90", nil, nil, turn(90)); t:SetRotation(math.pi / 4) end
	do local f = cell("two groups: move, turn"); local t = icon(f); play(f, t, move(20, 0)); play(f, t, turn(90)) end
	do local f = cell("group paused at 0.5"); play(f, icon(f), turn(90)):Pause() end
	do local f = cell("stopped"); play(f, icon(f), turn(90)):Stop() end

	-- Masks and cuts: what moves, and what stays.
	local function masked(label, moves)
		local f = cell(label); local t, m = icon(f), f:CreateMaskTexture(); m:SetTexture(WHITE, "CLAMPTOBLACKADDITIVE", "CLAMPTOBLACKADDITIVE"); m:SetPoint("CENTER"); m:SetSize(CELL, CELL / 2); t:AddMaskTexture(m)
		moves(f, t, m)
	end
	masked("masked", function() end)
	masked("masked, picture turns", function(f, t) play(f, t, turn(90)) end)
	masked("masked, mask turns", function(f, _, m) play(f, m, turn(90)) end)
	masked("masked, mask scale 2", function(f, _, m) play(f, m, scale(2, 2, 2, 2)) end)
	local function cut(label, moves)
		local f = cell(label); local clip = CreateFrame("Frame", nil, f); clip:SetAllPoints(); clip:SetClipsChildren(true)
		local t = clip:CreateTexture(nil, "ARTWORK"); t:SetTexture(ICON); t:SetSize(60, 60); t:SetPoint("CENTER"); moves(f, clip, t)
	end
	cut("cut", function() end)
	cut("cut, picture turns", function(f, _, t) play(f, t, turn(90)) end)
	cut("cut, frame scale 1.5", function(f, clip) play(f, clip, scale(1.5, 1.5, 1.5, 1.5)) end)
	cut("cut, frame turns", function(f, clip) play(f, clip, turn(90)) end)

	-- A frame with a texture, a text and a child frame with a texture of its own.
	local function family(label, ...)
		local f = cell(label); local owner = CreateFrame("Frame", nil, f); owner:SetAllPoints(); icon(owner)
		local s = owner:CreateFontString(nil, "OVERLAY", "GameFontHighlight"); s:SetPoint("BOTTOM"); s:SetText("Abg")
		local child = CreateFrame("Frame", nil, owner); child:SetSize(12, 12); child:SetPoint("TOPRIGHT"); local t = child:CreateTexture(); t:SetAllPoints(); t:SetColorTexture(0, 0.5, 1)
		if ... then play(f, owner, ...) end
	end
	family("frame")
	family("frame, scale 1.5", scale(1.5, 1.5, 1.5, 1.5))
	family("frame, turn 90", turn(90))
	family("frame, move 40,20", move(40, 20))

	-- Texts.
	local function text(label, mode, corner, ...)
		local f = cell(label, 60, 40); local s = f:CreateFontString(nil, "ARTWORK", "GameFontHighlight"); s:SetAllPoints(); s:SetText("Abg fj"); s:SetJustifyH(corner and "RIGHT" or "CENTER"); s:SetJustifyV(corner and "BOTTOM" or "MIDDLE")
		if mode then s:SetScaleAnimationMode(mode) end
		if ... then play(f, s, ...) end
	end
	local MODE = Enum.FontStringScaleAnimationMode
	text("text")
	text("text, scale 1.5", nil, false, scale(1.5, 1.5, 1.5, 1.5))
	text("text, scale 1.5, corner", nil, true, scale(1.5, 1.5, 1.5, 1.5))
	text("vertex, scale 1.5", MODE.Vertex, false, scale(1.5, 1.5, 1.5, 1.5))
	text("vertex, scale 1.5, corner", MODE.Vertex, true, scale(1.5, 1.5, 1.5, 1.5))
	text("vertex, scale 1.5, LEFT", MODE.Vertex, false, scale(1.5, 1.5, 1.5, 1.5, { SetOrigin = { "LEFT", 0, 0 } }))
	text("text, turn 90", nil, false, turn(90))
	text("text, move 40,20", nil, false, move(40, 20))

	-- The rest.
	do local t = picture("coordinates 0.5,0", nil, nil, { "TextureCoordTranslation", SetOffset = { 0.5, 0 } }); t:SetTexture(ICON, "REPEAT", "REPEAT") end
	picture("coordinates, no repeat", nil, nil, { "TextureCoordTranslation", SetOffset = { 0.5, 0 } })
	do local t = picture("coordinates, half file", nil, nil, { "TextureCoordTranslation", SetOffset = { 0.5, 0 } }); t:SetTexCoord(0, 0.5, 0, 1) end
	picture("frame 3 of 2x4", nil, nil, { "FlipBook", SetFlipBookRows = { 2 }, SetFlipBookColumns = { 4 }, SetFlipBookFrames = { 6 } })
	for _, curve in ipairs({ "NONE", "SMOOTH" }) do
		local f = cell("path " .. curve)
		for i, at in ipairs({ 100, 250, 400, 600, 750, 900 }) do
			local dot = f:CreateTexture(nil, "ARTWORK"); dot:SetColorTexture(1, 1 - i / 7, 0); dot:SetSize(5, 5); dot:SetPoint("BOTTOMLEFT")
			local group = f:CreateAnimationGroup(); local a = animate(group, dot, { "Path", SetCurveType = { curve } })
			for order, point in ipairs(a.CreateControlPoint and { { 10, 40 }, { 40, 40 }, { 50, 0 } } or {}) do local p = a:CreateControlPoint(nil, nil, order); p:SetOffset(unpack(point)) end
			group:Play(false, at)
		end
	end
	local function line(label, ...)
		local f = cell(label); local l = f:CreateLine(nil, "ARTWORK"); l:SetColorTexture(0, 0.5, 1); l:SetThickness(6); l:SetStartPoint("BOTTOMLEFT", f, 0, 0); l:SetEndPoint("TOPRIGHT", f, 0, 0)
		if ... then play(f, l, ...) end
	end
	line("line, half scale LEFT", { "LineScale", SetScaleFrom = { 0.5, 1 }, SetScaleTo = { 0.5, 1 }, SetOrigin = { "LEFT", 0, 0 } })
	line("line, move 40,0", { "LineTranslation", SetOffset = { 40, 0 } })
	do
		local f = cell("bar and cooldown, scale 1.5"); local owner = CreateFrame("Frame", nil, f); owner:SetAllPoints()
		local b = CreateFrame("StatusBar", nil, owner); b:SetPoint("BOTTOMLEFT"); b:SetPoint("BOTTOMRIGHT"); b:SetHeight(10); b:SetStatusBarTexture(WHITE); b:SetStatusBarColor(0, 0.5, 1); b:SetMinMaxValues(0, 1); b:SetValue(0.6)
		local i = CreateFrame("Frame", nil, owner); i:SetSize(26, 26); i:SetPoint("TOP"); icon(i)
		local cd = CreateFrame("Cooldown", nil, i, "CooldownFrameTemplate"); cd:SetAllPoints(); cd:SetHideCountdownNumbers(true); cd:SetCooldown(GetTime() - 4, 10); cd:Pause()
		play(f, owner, scale(1.5, 1.5, 1.5, 1.5))
	end
	do
		local f = cell("button, scale 1.5", 60, 22); local b = CreateFrame("Button", nil, f, "UIPanelButtonTemplate"); b:SetAllPoints(); b:SetText("Abg")
		play(f, b, scale(1.5, 1.5, 1.5, 1.5))
	end
	do
		local f = cell("alpha 0.5 of a frame"); local owner = CreateFrame("Frame", nil, f); owner:SetAllPoints(); icon(owner)
		play(f, owner, { "Alpha", SetFromAlpha = { 0.5 }, SetToAlpha = { 0.5 } })
	end
end

SLASH_ANIMATIONCARD1 = "/animationcard"
SlashCmdList.ANIMATIONCARD = function()
	if card then card:SetShown(not card:IsShown()) else build() end
end
