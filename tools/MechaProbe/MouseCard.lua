-- /mousecard: a page of small tasks for the mouse. It records which frames hear a press, a click, a drag or the pointer
-- when the frame on top lets them through (SetPropagateMouseClicks, SetPropagateMouseMotion, SetPassThroughButtons).
-- No script can press a real mouse button, so a person does the tasks. The last page shows the answers as text to copy.
local _, probe = ...
local describe = probe.describe

local SIZE = 120
local COLOURS = { Top = { 0, 0.8, 0.4 }, Below = { 0.8, 0.2, 0.2 }, Third = { 0.3, 0.4, 0.9 }, Cover = { 0.9, 0.7, 0.1 } }
local MAX_LINES = 60

local card, stage, log, last

-- The same event several times in a row is one entry with a count.
local function note(text)
	if text == last then
		log[#log] = text .. " x" .. (tonumber(log[#log]:match(" x(%d+)$") or 1) + 1)
	elseif #log < MAX_LINES then
		log[#log + 1] = text
		last = text
	end
end

local function names(frames)
	local found = {}
	for i, frame in ipairs(frames) do found[i] = not frame:IsForbidden() and frame.probeName or "?" end
	return table.concat(found, ",")
end

local BUTTON_SCRIPTS = { "PreClick", "OnClick", "PostClick", "OnDoubleClick" }
local SCRIPTS = { "OnEnter", "OnLeave", "OnMouseDown", "OnMouseUp" }

local function listen(frame, scripts)
	for _, script in ipairs(scripts) do
		frame:HookScript(script, function(self, ...)
			local parts = {}
			for i = 1, select("#", ...) do parts[i] = describe((select(i, ...))) end
			local state = self.GetButtonState and " state=" .. self:GetButtonState() or ""
			note(self.probeName .. "." .. script .. "(" .. table.concat(parts, ",") .. ")" .. state)
		end)
	end
end

-- A coloured square on the page. Squares with the same x lie on each other, the higher level on top.
local function square(kind, name, level, x, silent, template)
	local frame = CreateFrame(kind, nil, stage, template)
	frame.probeName = name
	frame:SetSize(SIZE, SIZE)
	frame:SetPoint("TOPLEFT", x or 0, 0)
	frame:SetFrameLevel(stage:GetFrameLevel() + level)
	local colour = frame:CreateTexture(nil, "BACKGROUND")
	colour:SetAllPoints()
	local r, g, b = unpack(COLOURS[name] or COLOURS.Below)
	colour:SetColorTexture(r, g, b, 0.5)
	if not silent then
		listen(frame, SCRIPTS)
		if kind == "Button" then listen(frame, BUTTON_SCRIPTS) end
	end
	return frame
end

local function dragged(frame)
	frame:RegisterForDrag("LeftButton")
	listen(frame, { "OnDragStart", "OnDragStop", "OnReceiveDrag" })
end

local function clicksThrough(kind)
	local top = square(kind or "Frame", "Top", 30)
	top:SetPropagateMouseClicks(true)
	return top
end

-- The answer to a hover is asked after a moment, when the pointer rests.
local function askFoci(frame, extra)
	frame:HookScript("OnEnter", function()
		C_Timer.After(0.3, function()
			if not frame:IsVisible() then return end
			note("foci=" .. names(GetMouseFoci()))
			if extra then extra() end
		end)
	end)
end

local CLICK = "Click the square once with the left button."
local tasks = {
	{ "click", CLICK, function() clicksThrough(); square("Button", "Below", 20) end },
	{ "click-button", CLICK, function() clicksThrough("Button"); square("Button", "Below", 20) end },
	{ "click-three", CLICK, function()
		clicksThrough()
		square("Button", "Below", 20):SetPropagateMouseClicks(true)
		square("Button", "Third", 10)
	end },
	{ "click-motion-between", CLICK, function()
		clicksThrough()
		local between = square("Frame", "Below", 20, 0, true)
		between:EnableMouseMotion(true)
		between:SetMouseClickEnabled(false)
		square("Button", "Third", 10)
	end },
	{ "click-disabled", CLICK, function()
		clicksThrough()
		square("Button", "Below", 20):Disable()
		square("Button", "Third", 10)
	end },
	{ "click-higher-parent", CLICK, function()
		local parent = square("Button", "Below", 40)
		local child = clicksThrough()
		child:SetParent(parent)
		child:SetFrameLevel(stage:GetFrameLevel() + 30)
		square("Button", "Third", 20)
	end },
	{ "click-hides", CLICK, function()
		clicksThrough():HookScript("OnMouseDown", function(self) self:Hide() end)
		square("Button", "Below", 20)
	end },
	{ "double-click", "Double-click the square.", function() clicksThrough(); square("Button", "Below", 20) end },
	{ "right-click", "Click the square once with the RIGHT button.", function()
		clicksThrough()
		square("Button", "Below", 20):RegisterForClicks("AnyUp")
	end },
	{ "pass-through", CLICK, function()
		square("Frame", "Top", 30):SetPassThroughButtons("LeftButton")
		square("Button", "Below", 20)
	end },
	{ "release-on-cover", "Press on the LEFT part, hold, and let go on the YELLOW part.", function()
		clicksThrough():SetWidth(SIZE / 2)
		square("Button", "Cover", 25, SIZE / 2)
		square("Button", "Below", 20):SetWidth(SIZE * 1.5)
	end },
	{ "drag", "Press on the square, hold, move the pointer out of it to the right, and let go.", function()
		clicksThrough()
		dragged(square("Button", "Below", 20))
	end },
	{ "drag-disabled", "Again: press on the square, hold, move the pointer out of it to the right, and let go.", function()
		clicksThrough()
		local below = square("Button", "Below", 20)
		dragged(below)
		below:Disable()
	end },
	{ "drag-receive", "Press on the RED square, hold, move to the GREEN one, and let go there.", function()
		dragged(square("Button", "Below", 20))
		local top = square("Frame", "Top", 30, SIZE * 1.5)
		top:SetPropagateMouseClicks(true)
		dragged(square("Button", "Third", 20, SIZE * 1.5))
	end },
	{ "slider", "Drag the white knob to the right end, and let go.", function()
		clicksThrough():SetWidth(SIZE * 2)
		local slider = square("Slider", "Below", 20)
		slider:SetWidth(SIZE * 2)
		slider:SetOrientation("HORIZONTAL")
		slider:SetThumbTexture("Interface\\Buttons\\WHITE8X8")
		slider:GetThumbTexture():SetSize(20, SIZE)
		slider:SetMinMaxValues(0, 10)
		slider:SetValueStep(1)
		slider:SetObeyStepOnDrag(true)
		slider:SetValue(0)
		slider:SetScript("OnValueChanged", function(_, value, user) note("Below.OnValueChanged(" .. value .. "," .. tostring(user) .. ")") end)
	end },
	{ "edit-box", CLICK, function()
		clicksThrough()
		local box = square("EditBox", "Below", 20)
		box:SetFontObject("ChatFontNormal")
		box:SetAutoFocus(false)
		listen(box, { "OnEditFocusGained", "OnEditFocusLost" })
		box:SetScript("OnEscapePressed", box.ClearFocus)
	end },
	{ "motion", "Rest the pointer on the square for a second, click it once, and move away.", function()
		local top = square("Frame", "Top", 30)
		top:SetPropagateMouseMotion(true)
		askFoci(top)
		square("Button", "Below", 20)
	end },
	{ "motion-three", "Rest the pointer on the square for a second, and move away.", function()
		local top = square("Frame", "Top", 30)
		top:SetPropagateMouseMotion(true)
		askFoci(top)
		square("Button", "Below", 20):SetPropagateMouseMotion(true)
		square("Button", "Third", 10)
	end },
	{ "motion-unit", "Rest the pointer on the square for a second, and move away.", function()
		local top = square("Frame", "Top", 30)
		top:SetPropagateMouseMotion(true)
		square("Button", "Below", 20, 0, false, "SecureActionButtonTemplate"):SetAttribute("unit", "player")
		askFoci(top, function() note("mouseover=" .. describe(UnitExists("mouseover"))) end)
	end },
}

local current = 0
local answers

local function answersAsText()
	local version, build = GetBuildInfo()
	local lines = { ("Mecha mouse card, %s.%s"):format(version, build) }
	for _, task in ipairs(tasks) do
		lines[#lines + 1] = task[1] .. ": " .. table.concat(answers[task[1]] or {}, "; ")
	end
	return table.concat(lines, "\n")
end

local function show(number)
	current = number
	if stage then stage:Hide() end
	stage = CreateFrame("Frame", nil, card)
	stage:SetPoint("TOPLEFT", 60, -90)
	stage:SetSize(SIZE * 3, SIZE)
	log, last = {}, nil
	local task = tasks[number]
	card.copy:SetShown(not task)
	card.redo:SetShown(task ~= nil)
	card.next:SetText(task and "Next" or "Close")
	if task then
		card.title:SetText(("Task %d of %d"):format(number, #tasks))
		card.text:SetText(task[2])
		answers[task[1]] = log
		task[3]()
	else
		card.title:SetText("Finished, thank you")
		card.text:SetText("Press Ctrl+C to copy the answers, and paste them to Claude.")
		card.copy:SetText(answersAsText())
		card.copy:SetFocus()
		card.copy:HighlightText()
	end
end

local function button(label, x, onClick)
	local made = CreateFrame("Button", nil, card, "UIPanelButtonTemplate")
	made:SetSize(100, 24)
	made:SetPoint("BOTTOMRIGHT", x, 16)
	made:SetText(label)
	made:SetScript("OnClick", onClick)
	return made
end

local function build()
	card = CreateFrame("Frame", "MechaMouseCard", UIParent)
	card:SetSize(480, 290)
	card:SetPoint("CENTER")
	card:SetFrameStrata("DIALOG")
	card:EnableMouse(true)
	card.probeName = "Card"
	local back = card:CreateTexture(nil, "BACKGROUND")
	back:SetAllPoints()
	back:SetColorTexture(0.05, 0.05, 0.08, 0.95)
	card.title = card:CreateFontString(nil, "ARTWORK", "GameFontNormalLarge")
	card.title:SetPoint("TOPLEFT", 20, -16)
	card.text = card:CreateFontString(nil, "ARTWORK", "GameFontHighlight")
	card.text:SetPoint("TOPLEFT", 20, -44)
	card.text:SetWidth(440)
	card.text:SetJustifyH("LEFT")
	card.next = button("Next", -16, function()
		if tasks[current] then show(current + 1) else card:Hide() end
	end)
	card.redo = button("Again", -124, function() show(current) end)
	-- The text is longer than the page.
	local scroll = CreateFrame("ScrollFrame", nil, card)
	scroll:SetPoint("TOPLEFT", 20, -80)
	scroll:SetSize(440, 150)
	card.copy = CreateFrame("EditBox", nil, scroll)
	scroll:SetScrollChild(card.copy)
	card.copy:SetMultiLine(true)
	card.copy:SetFontObject("GameFontHighlightSmall")
	card.copy:SetWidth(440)
	card.copy:SetAutoFocus(false)
	card.copy:SetScript("OnEscapePressed", function() card:Hide() end)
end

SLASH_MOUSECARD1 = "/mousecard"
SlashCmdList.MOUSECARD = function()
	if InCombatLockdown() then return print("Mouse card: not in combat, please.") end
	MechaProbeDB = MechaProbeDB or { version = 4, runs = {}, moments = {} }
	answers = {}
	MechaProbeDB.mouse = answers
	if not card then build() end
	card:Show()
	show(1)
end
