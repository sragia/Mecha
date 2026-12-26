-- Opens one of Blizzard's windows, clicks every button in it and prints the Lua errors. run-windows.mjs puts the line
-- `local OPEN = function() ... end` in front.
local MAX_CLICKS, MAX_DEPTH, MAX_ROUNDS = 500, 14, 4
-- These end the session, close the window, or lead out of the game.
local SKIPPED = { "Logout", "Quit", "Exit", "Reload", "Shop", "Close", "Minimize", "Maximize", "Report", "Submit" }

local seen, different = {}, 0
local function report(what, errors)
	for _, entry in ipairs(errors) do
		local message = tostring(type(entry) == "table" and (entry.message or entry[1]) or entry):gsub("\n.*", "")
		if not seen[message] then
			seen[message] = true
			different = different + 1
			print(("ERROR\t%s\t%s"):format(what, message))
		end
	end
end

-- Runs fn and half a second of the game. That a button cannot be clicked is no error of the client.
local function try(what, fn)
	report(what, Mecha.CaptureErrors(function()
		local ok, message = pcall(fn)
		if not ok and not tostring(message):find("^cannot click") then
			error(message, 0)
		end
		Mecha.AdvanceTime(0.3)
	end))
end

local function visibleFrames()
	local set, frame = {}, EnumerateFrames()
	while frame do
		if frame:IsVisible() then
			set[frame] = true
		end
		frame = EnumerateFrames(frame)
	end
	return set
end

local function isWindow(frame)
	local width, height = frame:GetSize()
	return not issecretvalue(width) and width > 80 and height > 60 and frame ~= GameTooltip
end

-- The frames that opening the window brought up, without those inside of them.
local function openedFrames(before)
	local after, list = visibleFrames(), {}
	for frame in pairs(after) do
		local parent = frame:GetParent()
		if not before[frame] and (not parent or before[parent]) and isWindow(frame) then
			list[#list + 1] = frame
		end
	end
	return list
end

local function isSkipped(button)
	local name, text = button:GetDebugName() or "", button:GetText()
	text = type(text) == "string" and not issecretvalue(text) and text or ""
	for _, word in ipairs(SKIPPED) do
		if name:find(word, 1, true) or text:find(word, 1, true) then
			return true
		end
	end
	return false
end

local clicked, clicks = {}, 0
local function canClick(button)
	return not clicked[button] and button:IsVisible() and button:IsEnabled() and button:IsMouseEnabled()
end
local function collect(frame, list, depth)
	for _, child in ipairs(depth < MAX_DEPTH and { frame:GetChildren() } or {}) do
		if child:IsVisible() then
			if child:IsObjectType("Button") and canClick(child) and not isSkipped(child) then
				list[#list + 1] = child
			end
			collect(child, list, depth + 1)
		end
	end
	return list
end

local function closeWhatOpened()
	if Menu.GetManager():GetOpenMenu() then
		Menu.GetManager():CloseMenus()
	end
	for i = 1, 4 do
		_G["StaticPopup" .. i]:Hide()
	end
end

local before = visibleFrames()
try("open", OPEN)
Mecha.AdvanceTime(1)
Mecha.FinishAnimations()
local roots = openedFrames(before)

local function anyOpen()
	for _, root in ipairs(roots) do
		if root:IsVisible() then
			return true
		end
	end
	return false
end

for _ = 1, MAX_ROUNDS do
	local list = {}
	for _, root in ipairs(roots) do
		if root:IsVisible() then
			collect(root, list, 0)
		end
	end
	for _, button in ipairs(list) do
		if clicks < MAX_CLICKS and canClick(button) then
			clicked[button] = true
			clicks = clicks + 1
			local name = tostring(button:GetDebugName())
			try(name, function() Mecha.Click(button) end)
			try("after " .. name, closeWhatOpened)
			if not anyOpen() then
				try("open again", OPEN)
			end
		end
	end
end

local names = {}
for i, root in ipairs(roots) do
	names[i] = root:GetDebugName() ~= "" and root:GetDebugName() or root:GetObjectType()
end
table.sort(names)
print(("DONE\t%d\t%d\t%s"):format(clicks, different, table.concat(names, ", ")))
