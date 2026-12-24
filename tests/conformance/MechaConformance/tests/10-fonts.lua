-- Font objects are linked: a font takes from the one it inherits whatever it does not set itself, also later.
local C = MechaConformance
local PROBE = "client:12.2.0.71601-probe6.json "
local FRIZ, ARIAL = "Fonts\\FRIZQT__.TTF", "Fonts\\ARIALN.TTF"

local count = 0
local function font(from)
	count = count + 1
	local f = CreateFont("MechaConfFont" .. count)
	if from then f:SetFontObject(from) end
	return f
end
local function base()
	local f = font()
	f:SetFont(FRIZ, 12, "")
	f:SetTextColor(1, 0, 0)
	return f
end
local function is(f, name, size, flags)
	local file, height, style = f:GetFont()
	C.eq(file and file:match("([%w_]+)%.%w+$"), name, "font file")
	C.eq(math.floor(height + 0.5), size, "font size")
	C.eq(style, flags, "font flags")
end
local function colour(f, r, g, b)
	local x, y, z = f:GetTextColor()
	C.eq(("%d %d %d"):format(x, y, z), ("%d %d %d"):format(r, g, b), "colour")
end

C.documented("fonts.child-takes-parents-font", PROBE .. "fonts.child", function()
	local parent = base()
	local child = font(parent)
	C.eq(child:GetFontObject() == parent, true, "GetFontObject")
	is(child, "FRIZQT__", 12, "")
	colour(child, 1, 0, 0)
end)

C.documented("fonts.child-follows-later-changes", PROBE .. "fonts.parent-changed, fonts.parent-colour-changed", function()
	local parent = base()
	local child = font(parent)
	parent:SetFont(ARIAL, 20, "OUTLINE")
	parent:SetTextColor(0, 1, 0)
	is(child, "ARIALN", 20, "OUTLINE")
	colour(child, 0, 1, 0)
end)

C.documented("fonts.own-font-stays", PROBE .. "fonts.own-font-then-parent", function()
	local parent = base()
	local child = font(parent)
	child:SetFont(FRIZ, 9, "")
	parent:SetFont(ARIAL, 20, "OUTLINE")
	is(child, "FRIZQT__", 9, "")
	C.eq(child:GetFontObject() == parent, true, "GetFontObject")
end)

C.documented("fonts.own-colour-stays-but-font-follows", PROBE .. "fonts.own-colour-then-parent, fonts.own-colour-keeps-font-link", function()
	local parent = base()
	local child = font(parent)
	child:SetTextColor(0, 0, 1)
	parent:SetTextColor(0, 1, 0)
	parent:SetFont(ARIAL, 20, "")
	colour(child, 0, 0, 1)
	is(child, "ARIALN", 20, "")
end)

C.documented("fonts.text-follows-through-the-chain", PROBE .. "fonts.string-of-child", function()
	local parent = base()
	local text = UIParent:CreateFontString(nil, "ARTWORK", font(parent):GetName())
	parent:SetFont(ARIAL, 20, "OUTLINE")
	is(text, "ARIALN", 20, "OUTLINE")
end)

C.documented("fonts.xml-inherits-is-a-link", PROBE .. "fonts.xml-parent", function()
	C.eq(GameTooltipText:GetFontObject() == Tooltip_Med, true, "GameTooltipText")
	C.eq(GameFontNormalSmall:GetFontObject() == SystemFont_Shadow_Small, true, "GameFontNormalSmall")
end)

C.documented("fonts.edit-box-follows", PROBE .. "fonts.edit-box", function()
	local parent = base()
	local box = CreateFrame("EditBox", nil, UIParent)
	box:SetAutoFocus(false)
	box:SetFontObject(parent)
	parent:SetFont(ARIAL, 20, "OUTLINE")
	parent:SetTextColor(0, 1, 0)
	is(box, "ARIALN", 20, "OUTLINE")
	colour(box, 0, 1, 0)
	box:Hide()
end)

C.documented("fonts.copy-makes-no-link", PROBE .. "fonts.CopyFontObject", function()
	local parent = base()
	local copy = font()
	copy:CopyFontObject(parent)
	parent:SetFont(ARIAL, 20, "")
	C.eq(copy:GetFontObject(), nil, "GetFontObject")
	is(copy, "FRIZQT__", 12, "")
end)

C.done()
