-- The wheel, the buttons of the mouse as keys, where what no frame takes runs a key binding, and buttons
-- that are pushed in while the mouse holds them.
local C = MechaConformance
local DEFAULT_KEYS = "client:WTF/DefaultBindings.wtf"
local KEY_NAMES = "ui:Blizzard_SharedXML/BindingUtil.lua mouseButtonNameConversion"
local LISTENER = "ui:Blizzard_Settings_Shared/Blizzard_Keybindings.lua KeybindListener:OnMouseWheel"

local log = {}
local function logger(name)
	return function(_, ...)
		log[#log + 1] = strjoin(" ", name, tostringall(...))
	end
end

local function logged()
	local all = table.concat(log, ", ")
	wipe(log)
	return all
end

local function frame(kind, parent)
	local new = CreateFrame(kind, nil, parent or UIParent)
	new:SetSize(60, 60)
	new:SetPoint("CENTER")
	return new
end

-- A button that keys click: it logs their clicks.
local bound = CreateFrame("Button", "MechaConfKeyTarget", UIParent)
bound:RegisterForClicks("AnyDown", "AnyUp")
bound:SetScript("OnClick", function(_, button, down)
	log[#log + 1] = strjoin(" ", "bound", button, tostring(down))
end)

local function bind(...)
	for _, key in ipairs({ ... }) do
		SetOverrideBindingClick(bound, true, key, "MechaConfKeyTarget", key)
	end
end

local function rule(id, evidence, fn)
	C.documented(id, evidence, function()
		fn()
		ClearOverrideBindings(bound)
		wipe(log)
	end)
end

rule("mouse-keys.defaults", DEFAULT_KEYS, function()
	C.eq(GetBindingAction("BUTTON1"), "CAMERAORSELECTORMOVE", "the left button")
	C.eq(GetBindingAction("BUTTON2"), "TURNORACTION", "the right button")
	C.eq(GetBindingAction("BUTTON3"), "MOVEANDSTEER", "the middle button")
	C.eq(GetBindingAction("BUTTON4"), "TOGGLEAUTORUN", "the first side button")
	C.eq(GetBindingAction("MOUSEWHEELUP"), "CAMERAZOOMIN", "the wheel up")
	C.eq(GetBindingAction("MOUSEWHEELDOWN"), "CAMERAZOOMOUT", "the wheel down")
end)

rule("mouse-keys.names", KEY_NAMES, function()
	local names = {}
	for index, button in ipairs({ "LeftButton", "RightButton", "MiddleButton", "Button4", "Button5" }) do
		names[index] = GetConvertedKeyOrButton(button)
	end
	C.eq(table.concat(names, " "), "BUTTON1 BUTTON2 BUTTON3 BUTTON4 BUTTON5", "names in bindings")
end)

rule("mouse-keys.binding", KEY_NAMES, function()
	bind("BUTTON4", "SHIFT-BUTTON5")
	Mecha.PressKey("BUTTON4")
	C.eq(logged(), "bound BUTTON4 true, bound BUTTON4 false", "a side button")
	Mecha.PressKey("BUTTON5")
	C.eq(logged(), "", "without its modifier")
	Mecha.PressKey("SHIFT-BUTTON5")
	C.eq(logged(), "bound SHIFT-BUTTON5 true, bound SHIFT-BUTTON5 false", "with its modifier")
end)

-- Blizzard's listener turns the wheel into a key by itself, next to its OnKeyDown.
rule("mouse-keys.keyboard-does-not-hear-them", LISTENER, function()
	local listener, editBox = frame("Frame"), frame("EditBox")
	listener:EnableKeyboard(true)
	listener:SetScript("OnKeyDown", logger("key"))
	bind("MOUSEWHEELUP")
	Mecha.PressKey("MOUSEWHEELUP")
	C.eq(logged(), "bound MOUSEWHEELUP true, bound MOUSEWHEELUP false", "a frame with the keyboard")
	Mecha.PressKey("X")
	C.eq(logged(), "key X", "a real key")
	listener:Hide()
	editBox:SetFontObject("GameFontNormal")
	editBox:SetFocus()
	Mecha.PressKey("MOUSEWHEELUP")
	C.eq(logged(), "bound MOUSEWHEELUP true, bound MOUSEWHEELUP false", "an edit box with the focus")
	editBox:Hide()
end)

rule("wheel.listener", LISTENER .. " delta > 0", function()
	local list = frame("Frame")
	list:EnableMouseWheel(true)
	list:SetScript("OnMouseWheel", logger("list"))
	local row = frame("Button", list)
	bind("MOUSEWHEELUP")
	Mecha.Scroll(row)
	Mecha.Scroll(row, -2)
	C.eq(logged(), "list 1, list -1, list -1", "a row of a list")
	list:Hide()
end)

rule("wheel.binding", DEFAULT_KEYS, function()
	bind("MOUSEWHEELDOWN")
	Mecha.Scroll(WorldFrame, -1)
	C.eq(logged(), "bound MOUSEWHEELDOWN true, bound MOUSEWHEELDOWN false", "over the world")
	local button = frame("Button")
	Mecha.Scroll(button, -1)
	C.eq(logged(), "bound MOUSEWHEELDOWN true, bound MOUSEWHEELDOWN false", "over a frame without a listener")
	button:Hide()
end)

local CLIENT = "lua:github.com/whoahq/whoa CSimpleButton.cpp "

local function logState(button)
	for _, script in ipairs({ "OnMouseDown", "OnMouseUp", "OnClick" }) do
		button:SetScript(script, function(self, name, down)
			log[#log + 1] = strjoin(" ", script, self:GetButtonState(), script == "OnClick" and tostring(down) or name)
		end)
	end
	return button
end

rule("pushed.during-a-click", CLIENT .. "OnLayerMouseDown, OnLayerMouseUp", function()
	local button = logState(frame("Button"))
	Mecha.Click(button)
	C.eq(logged(), "OnMouseDown NORMAL LeftButton, OnMouseUp PUSHED LeftButton, OnClick PUSHED false", "the scripts")
	C.eq(button:GetButtonState(), "NORMAL", "afterwards")
	button:RegisterForClicks("AnyDown", "AnyUp")
	Mecha.Click(button, "Button5")
	local order = "OnMouseDown NORMAL Button5, OnClick NORMAL true, OnMouseUp PUSHED Button5, OnClick PUSHED false"
	C.eq(logged(), order, "a click for the press and one for the release")
	button:Hide()
end)

rule("pushed.lock", "doc:SimpleButtonAPI SetButtonState lock", function()
	local button = logState(frame("Button"))
	button:SetButtonState("PUSHED", true)
	Mecha.Click(button)
	C.eq(button:GetButtonState(), "PUSHED", "locked")
	C.eq(logged(), "OnMouseDown PUSHED LeftButton, OnMouseUp PUSHED LeftButton, OnClick PUSHED false", "the scripts")
	button:Hide()
	button:Show()
	C.eq(button:GetButtonState(), "PUSHED", "locked and shown again")
	button:SetButtonState("PUSHED")
	button:Hide()
	button:Show()
	C.eq(button:GetButtonState(), "NORMAL", "not locked and shown again")
	button:SetButtonState("PUSHED")
	button:Disable()
	C.eq(button:GetButtonState(), "DISABLED", "disabled")
	button:Enable()
	C.eq(button:GetButtonState(), "NORMAL", "enabled again")
	button:Hide()
end)

rule("click.only-registered-buttons", "wiki:API Button RegisterForClicks", function()
	local button = frame("Button")
	button:SetScript("OnClick", function(_, name) log[#log + 1] = name end)
	Mecha.Click(button)
	C.eq(logged(), "LeftButton", "the left button without RegisterForClicks")
	local message = C.raises(function() Mecha.Click(button, "RightButton") end, "a right click without it")
	C.eq(message:find("RegisterForClicks", 1, true) ~= nil, true, message)
	button:RegisterForClicks("RightButtonUp")
	Mecha.Click(button, "RightButton")
	C.eq(logged(), "RightButton", "the right button")
	button:Hide()
end)

rule("click.check-button", "lua:github.com/whoahq/whoa CSimpleCheckbox.cpp OnClick", function()
	local check = frame("CheckButton")
	check:RegisterForClicks("AnyUp")
	Mecha.Click(check, "RightButton")
	C.eq(check:GetChecked(), true, "after a right click")
	check:Hide()
end)

C.done()
