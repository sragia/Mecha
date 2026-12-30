-- The ways of Path animations, to be compared with a screenshot of the client. /pathcard shows and hides them.
-- In the game: type /pathcard, wait two seconds and take a picture of the whole screen.
-- Every dot is the same animation, paused at another moment: red at its start, yellow in the middle, green at its end.
-- The numbers stand where the points are, in the order of the calls. The grey cross is where the dot is without its animation.
local STEP, COLUMNS, DOTS = 170, 7, 24
-- The client starts no later than 60 seconds into a group, so the whole way has to fit into that.
local DURATION = 60
-- No way comes back to where it was, so that the picture shows which point is first.
local A, B, C, D = { 0, 80 }, { 100, 100 }, { 80, 10 }, { 40, 45 }
-- What each cell calls: the points, and the order that each of them gets. false creates the point without an order.
local CASES = {
	{ "one point", { B }, { 1 } },
	{ "two points", { A, B }, { 1, 2 } },
	{ "orders 1 2 3 4", { A, B, C, D }, { 1, 2, 3, 4 } },
	{ "orders 4 3 2 1", { A, B, C, D }, { 4, 3, 2, 1 } },
	{ "orders 0 1 2 3", { A, B, C, D }, { 0, 1, 2, 3 } },
	{ "no orders", { A, B, C, D }, { false, false, false, false } },
	{ "SetOrder 1 2 3 4", { A, B, C, D }, { false, false, false, false }, { 1, 2, 3, 4 } },
}
local card

local function build()
	local _, height = GetPhysicalScreenSize()
	card = CreateFrame("Frame", nil, UIParent); card:SetFrameStrata("TOOLTIP"); card:SetIgnoreParentScale(true); card:SetIgnoreParentAlpha(true)
	card:SetScale(768 / height * 2); card:SetPoint("CENTER"); card:SetSize(COLUMNS * STEP + 20, 2 * STEP + 20)
	local back = card:CreateTexture(nil, "BACKGROUND"); back:SetAllPoints(); back:SetColorTexture(0.12, 0.12, 0.12)

	local function text(f, font, value, x, y)
		local s = f:CreateFontString(nil, "OVERLAY", font); s:SetPoint("CENTER", f, "BOTTOMLEFT", x, y); s:SetText(value)
	end
	local function cell(row, column, curve, label, points, orders, later)
		local f = CreateFrame("Frame", nil, card); f:SetSize(100, 100); f:SetPoint("TOPLEFT", 35 + (column - 1) * STEP, -35 - (row - 1) * STEP)
		for _, size in ipairs({ { 11, 1 }, { 1, 11 } }) do
			local line = f:CreateTexture(nil, "BACKGROUND"); line:SetColorTexture(0.5, 0.5, 0.5); line:SetSize(unpack(size)); line:SetPoint("CENTER", f, "BOTTOMLEFT")
		end
		text(f, "GameFontNormalSmall", curve .. " " .. label, 50, -20)
		for i, point in ipairs(points) do text(f, "GameFontHighlightSmall", i, point[1] + 9, point[2] + 5) end
		for i = 0, DOTS do
			local dot = f:CreateTexture(nil, "ARTWORK"); dot:SetSize(4, 4); dot:SetPoint("CENTER", f, "BOTTOMLEFT")
			local part = i / DOTS
			dot:SetColorTexture(math.min(1, 2 - 2 * part), math.min(1, 2 * part), 0)
			local group = f:CreateAnimationGroup()
			local path = group:CreateAnimation("Path"); path:SetTarget(dot); path:SetOrder(1); path:SetDuration(DURATION); path:SetCurveType(curve)
			local made = {}
			for index, point in ipairs(points) do
				made[index] = orders[index] and path:CreateControlPoint(nil, nil, orders[index]) or path:CreateControlPoint()
				made[index]:SetOffset(point[1], point[2])
			end
			for index, order in ipairs(later or {}) do made[index]:SetOrder(order) end
			-- Just before the end, where the group would be over.
			group:Play(false, math.min(part * DURATION, DURATION - 0.5)); group:Pause()
		end
	end
	for row, curve in ipairs({ "NONE", "SMOOTH" }) do
		for column, case in ipairs(CASES) do cell(row, column, curve, unpack(case, 1, 4)) end
	end
end

SLASH_PATHCARD1 = "/pathcard"
SlashCmdList.PATHCARD = function()
	if card then card:SetShown(not card:IsShown()) else build() end
end
