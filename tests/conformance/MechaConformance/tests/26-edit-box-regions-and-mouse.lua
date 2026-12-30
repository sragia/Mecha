-- What an edit box consists of, and the mouse in it.
local C = MechaConformance
-- The client of 3.3.5, github.com/whoahq/whoa, src/ui/simple/CSimpleEditBox.cpp
local OLD_CLIENT = "client:3.3.5, whoa CSimpleEditBox::"
local FOX = "The quick brown fox jumps over the lazy dog"

local function editBox(text, lines)
	local box = CreateFrame("EditBox", nil, UIParent)
	box:SetSize(400, 20)
	box:SetPoint("CENTER")
	box:SetFont("Fonts\\ARIALN.TTF", 14, "")
	box:SetAutoFocus(false)
	box:SetMultiLine(lines or false)
	box:SetText(text or "")
	Mecha.AdvanceTime(0.1)
	return box
end
local function near(actual, expected, what)
	C.eq(math.abs(actual - expected) < 1.5, true, ("%s: %s instead of %s"):format(what, actual, expected))
end
-- What a letter replaces: the selection as <>.
local function typedOver(box)
	box:Insert("<>")
	return box:GetText()
end

C.inferred("edit-box.regions", OLD_CLIENT .. "CSimpleEditBox", function()
	local box = CreateFrame("EditBox", nil, UIParent)
	local kinds = {}
	for _, region in ipairs({ box:GetRegions() }) do
		local shown = region:IsShown() and "shown" or "hidden"
		kinds[#kinds + 1] = strjoin(" ", region:GetObjectType(), region:GetDrawLayer() .. "", shown, tostring(region:GetName()))
	end
	local selection = "Texture ARTWORK hidden nil"
	C.eq(
		table.concat(kinds, ", "),
		strjoin(", ", "FontString ARTWORK shown nil", selection, selection, selection, "Texture OVERLAY hidden nil"),
		"regions"
	)
	C.eq(box.Text, nil, "a key for the text")
end)

C.documented("edit-box.a-font-of-its-own", "client:wowless, Wowless/uiobjects.lua", function()
	local box = CreateFrame("EditBox")
	local own = box:GetFontObject()
	C.eq(own:GetObjectType(), "Font", "its kind")
	C.eq(strjoin(",", tostringall(own:GetFont())), "nil,0,", "its font")
	C.eq(strjoin(",", tostringall(box:GetFont())), "nil,0,", "the font of the box")
	box:SetFontObject("ChatFontNormal")
	C.eq(box:GetFontObject(), own, "after SetFontObject")
	C.eq((select(2, box:GetFont())) > 0, true, "a height after SetFontObject")
	C.raises(function()
		box:SetFontObject(nil)
	end, "SetFontObject(nil)")
	C.eq(strjoin(",", tostringall(UIParent:CreateFontString():GetFont())), "nil,0,", "a FontString")
end)

C.documented("edit-box.xml", "ui:Blizzard_SharedXML/UI.xsd EditBoxType", function()
	local function colorOf(...)
		return strjoin(",", ...)
	end
	local named = MechaConfBoxOfFont
	C.eq(strjoin(",", tostringall(named:GetFont())), strjoin(",", tostringall(GameFontNormal:GetFont())), "font")
	C.eq(colorOf(named:GetTextColor()), colorOf(GameFontNormal:GetTextColor()), "the color of the font")
	local box = MechaConfBoxOfFile
	local file, height, flags = box:GetFont()
	C.eq(file:gsub("/", "\\"):upper() .. " " .. height .. " " .. flags, "FONTS\\ARIALN.TTF 20 OUTLINE", "FontString")
	C.eq(colorOf(box:GetTextColor()), "0,1,0,1", "Color")
	C.eq(colorOf(box:GetShadowColor()), "0,0,1,1", "the color of the shadow")
	C.eq(colorOf(box:GetShadowOffset()), "1,-2", "the offset of the shadow")
	C.eq(box:GetJustifyH(), "RIGHT", "justifyH")
	C.eq(box:GetMaxBytes(), 5, "bytes")
end)

C.inferred("edit-box.several-lines-give-the-height", OLD_CLIENT .. "UpdateTextInfo", function()
	local box = editBox("one", true)
	local line = box:GetHeight()
	near(line, 14, "one line")
	box:SetHeight(200)
	box:SetText("one\ntwo\nthree")
	Mecha.AdvanceTime(0.1)
	near(box:GetHeight(), 3 * line, "three lines")
	box:SetTextInsets(0, 0, 5, 7)
	Mecha.AdvanceTime(0.1)
	near(box:GetHeight(), 3 * line + 12, "with insets")
	C.eq(box:GetNumLines(), 3, "GetNumLines")
end)

C.inferred("edit-box.cursor", OLD_CLIENT .. "OnLayerUpdate", function()
	local box = editBox("abc")
	local cursor = select(5, box:GetRegions())
	C.eq(cursor:IsShown(), false, "without the focus")
	box:SetFocus()
	Mecha.AdvanceTime(0.1)
	C.eq(cursor:IsShown(), true, "with the focus")
	Mecha.AdvanceTime(0.5)
	C.eq(cursor:IsShown(), false, "half a second later")
	Mecha.AdvanceTime(0.5)
	C.eq(cursor:IsShown(), true, "after a second")
	near(cursor:GetLeft() - box:GetLeft(), box:GetRegions():GetStringWidth(), "its place behind the text")
	box:ClearFocus()
	Mecha.AdvanceTime(0.1)
	C.eq(cursor:IsShown(), false, "after ClearFocus")
end)

C.inferred("edit-box.cursor-script", OLD_CLIENT .. "UpdateVisibleCursor", function()
	local box = editBox("ab\ncd", true)
	local calls = {}
	box:SetScript("OnCursorChanged", function(_, x, y, width, height)
		calls[#calls + 1] = { x, y, width, height }
	end)
	box:SetCursorPosition(3)
	C.eq(#calls, 0, "calls at once")
	Mecha.AdvanceTime(0.1)
	C.eq(#calls, 1, "calls a frame later")
	C.eq(calls[1][1], 0, "x")
	C.eq(calls[1][2], -calls[1][4], "y of the second line")
	box:SetCursorPosition(3)
	Mecha.AdvanceTime(0.1)
	C.eq(#calls, 2, "calls for the same place")
	Mecha.AdvanceTime(1)
	C.eq(#calls, 2, "calls without a change")
end)

C.inferred("edit-box.selection", OLD_CLIENT .. "UpdateVisibleHighlight", function()
	local box = editBox("abcdef")
	local _, first, second, third = box:GetRegions()
	local function shown()
		Mecha.AdvanceTime(0.1)
		return strjoin(",", tostringall(first:IsShown(), second:IsShown(), third:IsShown()))
	end
	box:HighlightText(1, 4)
	C.eq(shown(), "true,false,false", "within a line")
	C.eq(first:GetLeft() > box:GetLeft(), true, "it starts at its letter")
	box:HighlightText(0, 0)
	C.eq(shown(), "false,false,false", "HighlightText(0, 0)")
	box:SetMultiLine(true)
	box:SetText("ab\ncd\nef\ngh")
	box:HighlightText()
	C.eq(shown(), "true,true,true", "over four lines")
	near(second:GetHeight(), 2 * first:GetHeight(), "the lines between")
	C.eq(typedOver(box), "<>", "the text")
end)

C.inferred("edit-box.keys-for-lines", OLD_CLIENT .. "OnLayerKeyDown", function()
	local box = editBox("abc\ndef\nghi", true)
	box:SetFocus()
	box:SetCursorPosition(5)
	local places = {}
	for _, key in ipairs({ "HOME", "END", "UP", "HOME", "DOWN", "CTRL-END", "CTRL-HOME" }) do
		Mecha.PressKey(key)
		places[#places + 1] = box:GetCursorPosition()
	end
	C.eq(table.concat(places, ","), "4,7,3,0,4,11,0", "places")
end)

C.inferred("edit-box.click", OLD_CLIENT .. "OnLayerMouseDown", function()
	local other = editBox("other")
	other:SetFocus()
	local box = editBox(FOX)
	local calls = {}
	local function record(frame, script, name)
		frame:SetScript(script, function()
			calls[#calls + 1] = name
		end)
	end
	record(other, "OnEditFocusLost", "lost")
	record(box, "OnEditFocusGained", "gained")
	record(box, "OnMouseDown", "down")
	record(box, "OnMouseUp", "up")
	Mecha.Click(box)
	-- Blizzard's ClearCurrentKeyboardFocus takes the focus away at GLOBAL_MOUSE_DOWN, before the scripts.
	C.eq(table.concat(calls, " "), "lost down gained up", "scripts")
	C.eq(box:HasFocus(), true, "focus")
	local before = box:GetText():sub(1, box:GetCursorPosition())
	local ruler = box:CreateFontString()
	ruler:SetFontObject(box:GetFontObject())
	ruler:SetFont(box:GetFont())
	ruler:SetText(before)
	C.eq(math.abs(ruler:GetStringWidth() - 200) < 10, true, "the letter in the middle of the box: " .. before)
	other:SetFocus()
	Mecha.Click(box, "RightButton")
	C.eq(box:HasFocus(), true, "focus after a click with the right button")
end)

C.inferred("edit-box.drag-selects", OLD_CLIENT .. "OnLayerMouseDown", function()
	local box = editBox(FOX)
	Mecha.Click(box)
	local middle = box:GetCursorPosition()
	Mecha.Drag(box, 60, 0)
	local cursor = box:GetCursorPosition()
	C.eq(cursor > middle, true, "the cursor follows the mouse")
	C.eq(typedOver(box), FOX:sub(1, middle) .. "<>" .. FOX:sub(cursor + 1), "to the right")
	box:SetText(FOX)
	Mecha.Drag(box, -500, 0)
	C.eq(typedOver(box), "<>" .. FOX:sub(middle + 1), "to the left, beyond the box")
	box:SetText(FOX)
	Mecha.Drag(box, 60, 0)
	Mecha.Click(box)
	C.eq(typedOver(box), FOX:sub(1, middle) .. "<>" .. FOX:sub(middle + 1), "a click ends the selection")
end)

C.documented("edit-box.a-click-can-select-all", "ui:Blizzard_SharedXML InputBoxTemplates.lua, InputBoxTemplate has HighlightText() in OnEditFocusGained", function()
	local box = CreateFrame("EditBox", nil, UIParent, "InputBoxTemplate")
	box:SetSize(200, 20)
	box:SetPoint("CENTER")
	box:SetAutoFocus(false)
	box:SetText("12345")
	Mecha.AdvanceTime(0.1)
	Mecha.Click(box)
	C.eq(typedOver(box), "<>", "the first click")
	Mecha.Click(box)
	C.eq(typedOver(box), "<><>", "a click with the focus")
end)

C.documented("edit-box.focus-and-clicks-elsewhere", "ui:Blizzard_Game/Mainline/EventImplementation.lua ClearCurrentKeyboardFocus", function()
	local box = editBox("text")
	box:ClearAllPoints()
	box:SetPoint("CENTER", 0, 200)
	local button = CreateFrame("Button", nil, UIParent)
	button:SetSize(50, 20)
	button:SetPoint("CENTER")
	local function focusAfter(mouseButton)
		box:SetFocus()
		Mecha.Click(button, mouseButton)
		return box:HasFocus()
	end
	C.eq(focusAfter("LeftButton"), false, "left")
	C.eq(focusAfter("RightButton"), true, "right")
	C.eq(focusAfter("SHIFT-LeftButton"), true, "left with Shift, as for item links")
	C.eq(IsShiftKeyDown(), false, "Shift afterwards")
	box.HasStickyFocus = function()
		return true
	end
	C.eq(focusAfter("LeftButton"), true, "left with HasStickyFocus")
	box.HasStickyFocus = nil
	box:SetFocus()
	Mecha.Click(box)
	C.eq(box:HasFocus(), true, "in the box")
end)

C.documented("edit-box.without-the-mouse", "client:Questie calls EnableMouse(false) for a box that only shows a text", function()
	local box = editBox("text")
	C.eq(box:IsMouseEnabled(), true, "a new box")
	box:EnableMouse(false)
	C.raises(function()
		Mecha.Click(box)
	end, "a click")
	C.eq(box:HasFocus(), false, "focus")
end)

C.inferred("edit-box.disabled", "wiki:API:EditBox_SetEnabled", function()
	local box = editBox("text")
	box:Disable()
	Mecha.Click(box)
	C.eq(box:HasFocus(), false, "focus after a click")
	box:Enable()
	Mecha.Click(box)
	C.eq(box:HasFocus(), true, "focus after Enable")
end)

C.done()
