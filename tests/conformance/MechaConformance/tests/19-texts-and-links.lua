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

C.inferred("texts.a-typed-bar-is-doubled", "ui:Blizzard_GlueXML/Mainline/AccountLogin.lua string.gsub(username, \"||\", \"|\")", function()
	local box = CreateFrame("EditBox", nil, UIParent)
	box:SetFontObject("GameFontNormal")
	box:SetSize(200, 20)
	box:SetFocus()
	local letters = {}
	box:SetScript("OnChar", function(_, letter) letters[#letters + 1] = letter end)
	Mecha.PressKey("A")
	Mecha.PressKey("|")
	C.eq(box:GetText(), "a||", "text")
	C.eq(table.concat(letters, " "), "a |", "OnChar")
	Mecha.PressKey("BACKSPACE")
	C.eq(box:GetText(), "a", "after deleting it")
	box:ClearFocus()
	box:Hide()
end)

C.done()
