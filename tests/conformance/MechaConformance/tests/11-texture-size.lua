-- A texture has the size of its file on each side that it was not given, once the file is loaded.
local C = MechaConformance
local PROBE = "client:12.2.0.71601-probe7.json natural-loaded."
local ICON = "Interface\\Icons\\INV_Misc_QuestionMark" -- 64 x 64

local function check(name, width, height, hasRect, setup)
	C.documented("texture-size." .. name, PROBE .. name, function()
		local box = CreateFrame("Frame", nil, UIParent)
		box:SetSize(200, 30)
		box:SetPoint("CENTER")
		local t = box:CreateTexture()
		setup(t)
		Mecha.AdvanceTime(1)
		C.eq(math.floor(t:GetWidth() + 0.5), width, "width")
		C.eq(math.floor(t:GetHeight() + 0.5), height, "height")
		C.eq(t:GetRect() ~= nil, hasRect, "has a rect")
		box:Hide()
	end)
end

check("center", 64, 64, true, function(t) t:SetTexture(ICON) t:SetPoint("CENTER") end)
check("no-anchor", 64, 64, false, function(t) t:SetTexture(ICON) end)
check("left-right", 200, 64, true, function(t) t:SetTexture(ICON) t:SetPoint("LEFT") t:SetPoint("RIGHT") end)
check("left-right-sliced", 200, 64, true, function(t)
	t:SetTexture(ICON)
	t:SetTextureSliceMargins(2, 10, 2, 10)
	t:SetPoint("LEFT")
	t:SetPoint("RIGHT")
end)
check("width-only", 20, 64, true, function(t) t:SetTexture(ICON) t:SetWidth(20) t:SetPoint("CENTER") end)
check("texcoord", 64, 64, true, function(t) t:SetTexture(ICON) t:SetTexCoord(0, 0.5, 0, 0.5) t:SetPoint("CENTER") end)
check("four-anchors", 200, 30, true, function(t) t:SetTexture(ICON) t:SetAllPoints() end)
check("cleared", 0, 0, false, function(t) t:SetTexture(ICON) t:SetPoint("CENTER") t:SetTexture(nil) end)
check("no-file", 0, 0, false, function(t) t:SetPoint("CENTER") end)
check("color", 1, 1, true, function(t) t:SetColorTexture(1, 1, 1) t:SetPoint("CENTER") end)
-- Without useAtlasSize it is the whole sheet, not the piece.
check("atlas", 2048, 1024, true, function(t) t:SetAtlas("common-icon-checkmark") t:SetPoint("CENTER") end)
check("atlas-size", 25, 25, true, function(t) t:SetAtlas("common-icon-checkmark", true) t:SetPoint("CENTER") end)

C.done()
