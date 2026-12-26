-- Escape sequences in texts, and the links of a text under the mouse.
local C = MechaConformance
local WIKI = "wiki:UI escape sequences "

local text = UIParent:CreateFontString(nil, "ARTWORK", "GameFontNormal")
local function width(shown)
	text:SetText(shown)
	C.eq(text:GetText(), shown, "GetText")
	return text:GetStringWidth()
end

C.documented("texts.two-bars-show-one", WIKI .. "||", function()
	C.eq(width("a||b"), width("a|b"), "width")
	C.eq(width("||||"), width("||||||||") / 2, "four bars show two")
	C.eq(width("||cffff0000red||r") > width("cffff0000red"), true, "no color")
	C.eq(width("||T134400:0|t") > width("T134400:0"), true, "no picture")
end)

C.inferred("texts.a-typed-bar-is-doubled", "ui:Blizzard_GlueXML/Mainline/AccountLogin.lua string.gsub(username, \"||\", \"|\"); whoa CSimpleEditBox::Insert(uint32_t)", function()
	local box = CreateFrame("EditBox", nil, UIParent)
	box:SetFontObject("GameFontNormal")
	box:SetSize(200, 20)
	box:SetFocus()
	local letters = {}
	box:SetScript("OnChar", function(_, letter) letters[#letters + 1] = letter end)
	Mecha.PressKey("A")
	Mecha.PressKey("|")
	C.eq(box:GetText(), "a||", "text")
	C.eq(table.concat(letters, " "), "a ||", "OnChar")
	Mecha.PressKey("BACKSPACE")
	C.eq(box:GetText(), "a", "after deleting it")
	box:ClearFocus()
	box:Hide()
end)

-- Links under the mouse.
local BUTTON = "wiki:UIHANDLER_OnHyperlinkClick "
local ITEM = "|cff0070dd|Hitem:6948::::|h[Hearthstone]|h|r"

local function lines(shown, parent)
	local frame = CreateFrame("Frame", nil, parent or UIParent)
	frame:SetSize(400, 100)
	frame:SetPoint("CENTER")
	local region = frame:CreateFontString(nil, "ARTWORK", "GameFontNormal")
	region:SetPoint("TOPLEFT", 10, -10)
	region:SetText(shown)
	return frame, region
end

local function recorder(frame, into)
	for _, script in ipairs({ "OnHyperlinkEnter", "OnHyperlinkLeave", "OnHyperlinkClick" }) do
		frame:SetScript(script, function(...) into[#into + 1] = { script, select("#", ...), ... } end)
	end
end

C.documented("links.a-click-tells-the-link", BUTTON .. "self, link, text, button, region, left, bottom, width, height", function()
	local frame, region = lines("You receive: " .. ITEM .. ".")
	local calls = {}
	recorder(frame, calls)
	frame:SetHyperlinksEnabled(true)
	Mecha.ClickLink(frame, "item:6948", "RightButton")
	local script, count, owner, link, shown, button, text, left, bottom, wide, high = unpack(calls[1])
	C.eq(script, "OnHyperlinkClick", "script")
	C.eq(count, 9, "arguments")
	C.eq(owner == frame and text == region, true, "frame and region")
	C.eq(link, "item:6948::::", "link")
	C.eq(shown, ITEM, "text")
	C.eq(button, "RightButton", "button")
	local before, label = width("You receive: "), width("[Hearthstone]")
	C.eq(math.abs(left - before) < 2, true, "left " .. left)
	C.eq(math.abs(wide - label) < 2, true, "width " .. wide)
	C.eq(bottom < 0 and high > 0 and high <= -bottom + 1, true, "bottom and height")
	frame:Hide()
end)

C.documented("links.the-mouse-goes-over-them", "wiki:UIHANDLER_OnHyperlinkEnter self, link, text, region, left, bottom, width, height", function()
	local frame, region = lines("|Hfirst:1|hone|h and |Hsecond:2|htwo|h")
	local calls = {}
	recorder(frame, calls)
	frame:SetHyperlinksEnabled(true)
	Mecha.HoverLink(frame, "two")
	C.eq(frame:IsMouseOver(), true, "the mouse is over the frame")
	Mecha.HoverLink(frame, "first")
	Mecha.Unhover()
	local names = {}
	for index, call in ipairs(calls) do names[index] = call[1] .. " " .. call[2] end
	C.eq(table.concat(names, ", "), "OnHyperlinkEnter 8, OnHyperlinkLeave 1, OnHyperlinkEnter 8, OnHyperlinkLeave 1", "scripts")
	C.eq(calls[1][4], "second:2", "link")
	C.eq(calls[1][5], "|Hsecond:2|htwo|h", "text without a color")
	C.eq(calls[1][6] == region, true, "region")
	frame:Hide()
end)

C.documented("links.only-where-enabled", "api:SimpleFrameAPI SetHyperlinkPropagateToParent", function()
	local outer = CreateFrame("Frame", nil, UIParent)
	outer:SetSize(400, 100)
	outer:SetPoint("CENTER")
	local inner = lines(ITEM, outer)
	local calls = {}
	recorder(outer, calls)
	C.eq(outer:GetHyperlinksEnabled(), false, "not enabled at first")
	C.eq(pcall(Mecha.ClickLink, inner), false, "not enabled")
	outer:SetHyperlinksEnabled(true)
	C.eq(pcall(Mecha.ClickLink, inner), false, "not handed on")
	inner:SetHyperlinkPropagateToParent(true)
	Mecha.ClickLink(inner)
	C.eq(#calls, 1, "calls")
	C.eq(calls[1][3] == outer, true, "the parent runs its script")
	outer:Hide()
end)

C.inferred("links.a-chat-line", "ui:Blizzard_SharedXML/ScrollingMessageFrame.xml propagateHyperlinksToParent", function()
	local frame = CreateFrame("ScrollingMessageFrame", nil, UIParent)
	frame:SetFontObject(GameFontNormal)
	frame:SetSize(400, 100)
	frame:SetPoint("CENTER")
	frame:SetFading(false)
	frame:SetHyperlinksEnabled(true)
	local links = {}
	frame:SetScript("OnHyperlinkClick", function(_, link) links[#links + 1] = link end)
	frame:AddMessage("Player: " .. ITEM)
	Mecha.AdvanceTime(0.1)
	Mecha.ClickLink(frame, "Hearthstone")
	C.eq(table.concat(links, " "), "item:6948::::", "links")
	frame:Hide()
end)

C.done()
