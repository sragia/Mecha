-- The ways of Path animations, to be compared with a screenshot of the client. /pathcard shows and hides them.
-- In the game: type /pathcard, or /pathcard 2 for the order of the points, wait two seconds and take a picture of the whole screen.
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
-- Page 2: which way do the points take? The third list is for SetOrder after all points are there, false leaves a point alone.
-- Under each cell: GetControlPoints as "point:order", in the order in which it gives them, and GetMaxControlPointOrder.
local NONE = { false, false, false, false }
local ORDERS = {
	{ { 1, 3, 2, 4 } }, { { 2, 1, 4, 3 } }, { { 2, 3, 1, 4 } }, { { 3, 1, 4, 2 } }, { { 4, 1, 3, 2 } }, { { 1, 2, 3, 4 } }, { { 10, 20, 30, 40 } },
	{ { 1, 1, 2, 2 } }, { { 1, 2, 2, 3 } }, { { 2, 2, 2, 2 } }, { { 1, false, 2, false } }, { NONE }, { NONE, { 4, 3, 2, 1 } }, { NONE, { 2, 1, 4, 3 } },
	{ NONE, { 1, 1, 2, 2 } }, { NONE, { false, false, false, 1 } }, { { 1, 2, 3, 4 }, { 1, 2, 3, 4 } }, { { 1, 2, 3, 4 }, { 4, 3, 2, 1 } },
	{ { 4, 3, 2, 1 } }, { { 0, 1, 2, 3 } }, { xml = "MechaProbePath" },
}
local cards = {}

local function build(page)
	local rows = page == 2 and 3 or 2
	local _, height = GetPhysicalScreenSize()
	local card = CreateFrame("Frame", nil, UIParent); card:SetFrameStrata("TOOLTIP"); card:SetIgnoreParentScale(true); card:SetIgnoreParentAlpha(true)
	card:SetScale(768 / height * 2); card:SetPoint("CENTER"); card:SetSize(COLUMNS * STEP + 20, rows * STEP + 20)
	local back = card:CreateTexture(nil, "BACKGROUND"); back:SetAllPoints(); back:SetColorTexture(0.12, 0.12, 0.12)

	local function text(f, font, value, x, y)
		local s = f:CreateFontString(nil, "OVERLAY", font); s:SetPoint("CENTER", f, "BOTTOMLEFT", x, y); s:SetText(value)
	end
	local function cell(row, column, curve, label, points, orders, later, xml)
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
			local group = f:CreateAnimationGroup(nil, xml)
			local path = xml and group:GetAnimations() or group:CreateAnimation("Path"); path:SetTarget(dot); path:SetOrder(1); path:SetDuration(DURATION); path:SetCurveType(curve)
			local made = {}
			for index, point in ipairs(xml and {} or points) do
				made[index] = orders[index] and path:CreateControlPoint(nil, nil, orders[index]) or path:CreateControlPoint()
				made[index]:SetOffset(point[1], point[2])
			end
			for index, order in ipairs(later or {}) do if order then made[index]:SetOrder(order) end end
			if i == 0 and page == 2 then
				local list = {}
				for _, point in ipairs({ path:GetControlPoints() }) do
					local x, y = point:GetOffset()
					for index, own in ipairs(points) do
						if math.abs(own[1] - x) < 1 and math.abs(own[2] - y) < 1 then list[#list + 1] = index .. ":" .. point:GetOrder() end
					end
				end
				text(f, "GameFontHighlightSmall", table.concat(list, " ") .. "  max " .. path:GetMaxControlPointOrder(), 50, -34)
			end
			-- Just before the end, where the group would be over.
			group:Play(false, math.min(part * DURATION, DURATION - 0.5)); group:Pause()
		end
	end
	if page == 2 then
		local function name(orders) local all = {}; for i = 1, 4 do all[i] = orders[i] or "-" end; return table.concat(all, " ") end
		for i, case in ipairs(ORDERS) do
			local label = case.xml and "XML" or name(case[1]) .. (case[2] and " > " .. name(case[2]) or "")
			cell(math.floor((i - 1) / COLUMNS) + 1, (i - 1) % COLUMNS + 1, "NONE", label, { A, B, C, D }, case[1], case[2], case.xml)
		end
		return card
	end
	for row, curve in ipairs({ "NONE", "SMOOTH" }) do
		for column, case in ipairs(CASES) do cell(row, column, curve, unpack(case, 1, 4)) end
	end
	return card
end

SLASH_PATHCARD1 = "/pathcard"
SlashCmdList.PATHCARD = function(text)
	local page = text:trim() == "2" and 2 or 1
	if cards[3 - page] then cards[3 - page]:Hide() end
	if cards[page] then cards[page]:SetShown(not cards[page]:IsShown()) else cards[page] = build(page) end
end
