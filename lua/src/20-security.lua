-- Security helpers and assertions.

local function requireTainted(what)
	if issecure() then
		error(what .. " was called from secure code: the check would prove nothing about an addon", 3)
	end
end

-- The addon a function belongs to, as far as Mecha knows; the engine has no getter for it.
I.owners = setmetatable({}, { __mode = "k" })
local function ownerOf(fn)
	return I.owners[fn] or I.testOwner
end

local function runAs(owner, fn, ...)
	local before = ownerOf(fn)
	debug.setobjecttaint(fn, owner)
	local r = I.pack(pcall(fn, ...))
	debug.setobjecttaint(fn, before)
	if not r[1] then
		error(r[2], 0)
	end
	return unpack(r, 2, r.n)
end

local runAsClean = I.entry(runAs)

-- Mecha.RunTainted([addon,] fn, ...): runs fn as code of `addon`; what it creates belongs to it.
function Mecha.RunTainted(addon, fn, ...)
	if type(addon) == "function" then
		return Mecha.RunTainted("MechaTest", addon, fn, ...)
	end
	return runAsClean(addon, fn, ...)
end

-- Mecha.RunSecure(fn | source, ...): runs it as Blizzard code would run. Reading anything an addon
-- wrote taints it again, as in the game.
Mecha.RunSecure = I.entry(function(fn, ...)
	if type(fn) == "string" then
		return assert(loadstring(fn, "=Mecha.RunSecure"))(...)
	end
	return runAs(nil, fn, ...)
end)

local function capMask(caps)
	if type(caps) == "number" then
		return caps
	end
	local enum = Enum and Enum.SecretCapability
	if not enum then
		error("this engine has no Enum.SecretCapability: 12.2 secret capabilities are unmodelled", 0)
	end
	local mask = 0
	for _, name in ipairs(type(caps) == "table" and caps or { caps }) do
		local value = enum[name]
		if not value then
			error("unknown secret capability " .. tostring(name), 0)
		end
		mask = bit.bor(mask, value)
	end
	return mask
end

-- Mecha.Secret(value [, caps]). caps: a mask, a name ("Scalar") or a list of names.
function Mecha.Secret(value, caps)
	if caps == nil then
		return (secretwrap(value))
	end
	local mask = capMask(caps)
	if type(secretwrapwithcaps) ~= "function" then
		error("this engine has no secretwrapwithcaps: 12.2 secret capabilities are unmodelled", 2)
	end
	local secret = secretwrapwithcaps(mask, value)
	if value ~= nil and not issecretvalue(secret) then
		error("secretwrapwithcaps returned no secret: 12.2 secret capabilities are unmodelled in this engine", 2)
	end
	return secret
end

local function describe(value)
	if issecretvalue(value) then
		return "<secret " .. type(value) .. ">"
	end
	return tostring(value)
end
I.describe = describe

function assertSecret(value, message)
	if not issecretvalue(value) then
		error((message and message .. ": " or "") .. "expected a secret value, got " .. describe(value), 2)
	end
end

function assertNotSecret(value, message)
	if issecretvalue(value) then
		error((message and message .. ": " or "") .. "expected a public value, got " .. describe(value), 2)
	end
end

local actionCount = I.entry(function()
	return #I.actions
end)
local actionsSince = I.entry(function(first)
	local found = {}
	for i = first + 1, #I.actions do
		found[#found + 1] = I.actions[i]
	end
	return found
end)

local function expectAction(kind, fn, func)
	local before = actionCount()
	local ok, err = pcall(fn)
	local others = {}
	for _, action in ipairs(actionsSince(before)) do
		if action.kind == kind and (not func or tostring(action.func):find(func, 1, true)) then
			return action
		end
		others[#others + 1] = action.event .. "(" .. tostring(action.func) .. ")"
	end
	local detail = #others > 0 and "saw " .. table.concat(others, ", ") or "no action was reported"
	if not ok then
		detail = detail .. "; the call raised: " .. describe(err)
	end
	error(("expected a %s action%s: %s"):format(kind, func and " for " .. func or "", detail), 3)
end

-- fn must attempt an action the client reports with ADDON_ACTION_BLOCKED.
function assertBlocked(fn, func)
	requireTainted("assertBlocked")
	return expectAction("blocked", fn, func)
end

-- fn must attempt an action the client reports with ADDON_ACTION_FORBIDDEN.
function assertForbidden(fn, func)
	requireTainted("assertForbidden")
	return expectAction("forbidden", fn, func)
end

function assertNotBlocked(fn)
	requireTainted("assertNotBlocked")
	local before = actionCount()
	fn()
	local action = actionsSince(before)[1]
	if action then
		error(("unexpected %s for %s (%s)"):format(action.event, tostring(action.func), tostring(action.addon)), 2)
	end
end

local function variableSecurity(tbl, key)
	if key == nil then
		return tostring(tbl), issecurevariable(tbl)
	end
	return tostring(key), issecurevariable(tbl, key)
end

-- assertTainted([table,] key [, addon])
function assertTainted(tbl, key, addon)
	if type(tbl) ~= "table" then
		tbl, key, addon = _G, tbl, key
	end
	local name, secure, source = variableSecurity(tbl, key)
	if secure then
		error(("expected %s to be tainted, but it is secure"):format(name), 2)
	end
	if addon and source ~= addon then
		error(("expected %s to be tainted by %s, got %s"):format(name, addon, tostring(source)), 2)
	end
end

function assertNotTainted(tbl, key)
	if type(tbl) ~= "table" then
		tbl, key = _G, tbl
	end
	local name, secure, source = variableSecurity(tbl, key)
	if not secure then
		error(("%s is tainted by %s"):format(name, tostring(source)), 2)
	end
end

-- assertNoErrors(fn): fails on an error raised by fn and on errors that handlers, timers or
-- securecall send to the error handler while fn runs. Errors in callbacks of secureexecuterange,
-- such as those of EventRegistry, reach no handler: the engine collects them.
local beginErrors = I.entry(function()
	I.errors = {}
	I.previousHandler = geterrorhandler()
	seterrorhandler(function(message)
		I.errors[#I.errors + 1] = describe(message)
	end)
	if A_Admin.CaptureScriptErrors then
		A_Admin.CaptureScriptErrors(true)
	end
end)
local endErrors = I.entry(function()
	seterrorhandler(I.previousHandler)
	for _, message in ipairs(A_Admin.CaptureScriptErrors and A_Admin.CaptureScriptErrors(false) or {}) do
		I.errors[#I.errors + 1] = message
	end
	return I.errors
end)
function Mecha.CaptureErrors(fn)
	beginErrors()
	local ok, err = pcall(fn)
	local errors = endErrors()
	if not ok then
		errors[#errors + 1] = describe(err)
	end
	return errors
end
function assertNoErrors(fn)
	local errors = Mecha.CaptureErrors(fn)
	if #errors > 0 then
		error(#errors .. " error(s): " .. table.concat(errors, "\n"), 2)
	end
end

-- Input. A real click or hover starts from untainted execution, so these do too; each script
-- then runs with its own owner's taint. Blizzard's intrinsic frames, such as DropdownButton, have
-- scripts of their own before and after the one that SetScript sets.
local BINDINGS = { Enum.ScriptBindingType.Precall, Enum.ScriptBindingType.Extrinsic, Enum.ScriptBindingType.Postcall }

local function hasHandler(frame, script)
	for _, binding in ipairs(frame:HasScript(script) and BINDINGS or {}) do
		if frame:GetScript(script, binding) then
			return true
		end
	end
	return false
end

local function runScript(frame, script, ...)
	for _, binding in ipairs(frame:HasScript(script) and BINDINGS or {}) do
		local handler = frame:GetScript(script, binding)
		if handler then
			securecallfunction(handler, frame, ...)
		end
	end
end

-- An unnamed frame without a parent has no debug name.
local function nameOf(frame)
	local name = frame:GetDebugName()
	return name ~= "" and name or "an unnamed " .. frame:GetObjectType()
end

local function interactive(frame, verb)
	if not frame:IsVisible() then
		error(("cannot %s %s: it is not visible"):format(verb, nameOf(frame)), 0)
	end
end

local function takesMouse(frame, verb)
	if not frame:IsMouseEnabled() then
		error(("cannot %s %s: it ignores the mouse"):format(verb, nameOf(frame)), 0)
	end
end

local function isEnabled(frame)
	return not frame.IsEnabled or frame:IsEnabled()
end

-- Every press sends its event before the scripts of the frame, every release after them. Menus close on it.
-- The events that name the frame come before its scripts.
local function pressed(button, frame)
	I.fire("GLOBAL_MOUSE_DOWN", button)
	I.fire("GLOBAL_REGION_MOUSE_DOWN", frame, button)
end

local function letGo(button, frame)
	I.fire("GLOBAL_REGION_MOUSE_UP", frame, button)
end

local function released(button)
	I.fire("GLOBAL_MOUSE_UP", button)
end

-- Whether the press and the release of a mouse button click a frame: `RegisterForClicks`.
local function clickEdges(frame, button)
	if not frame.Click then
		return false, false
	elseif not A_Admin.GetClickEdges then
		return false, true
	end
	local onDown, onUp = A_Admin.GetClickEdges(frame, button)
	local hears = onDown or onUp or hasHandler(frame, "OnMouseDown") or hasHandler(frame, "OnMouseUp")
	if not hears and hasHandler(frame, "OnClick") then
		local reason = ("cannot click %s with %s: RegisterForClicks(\"%sUp\") is missing")
		error(reason:format(nameOf(frame), button, button), 0)
	end
	return onDown, onUp
end

-- A button is pushed in while the mouse holds it, unless SetButtonState locked it.
local function push(frame, pushed)
	if A_Admin.PushButton then
		A_Admin.PushButton(frame, pushed)
	end
end

-- The mouse goes to the middle of a frame, which only hears of it if the mouse was elsewhere.
local function pointAt(frame)
	if frame == I.hovered then
		I.need("SetMouseOverFrame")(frame)
	else
		Mecha.Hover(frame)
	end
end

-- A press in an edit box puts the cursor there and gives the box the focus; until the release the
-- mouse selects text. False for other frames.
local function pressText(frame)
	return A_Admin.PressEditBox ~= nil and frame:IsVisible() and A_Admin.PressEditBox(frame)
end

local function releaseText()
	if A_Admin.ReleaseEditBox then
		A_Admin.ReleaseEditBox()
	end
end

local MODIFIER_KEYS = { SHIFT = "SetShiftKeyDown", CTRL = "SetControlKeyDown", ALT = "SetAltKeyDown" }

-- Mecha.Click(frame, button): the left button without one; "SHIFT-LeftButton" holds Shift meanwhile.
-- The mouse goes to the frame first. A click on a nameplate targets its unit.
Mecha.Click = I.entry(function(frame, button)
	button = button or "LeftButton"
	local modifier, plainButton = button:match("^(%u+)%-(.+)$")
	local setKeyDown = A_Admin[MODIFIER_KEYS[modifier]]
	if setKeyDown then
		setKeyDown(true)
		local ok, result = pcall(Mecha.Click, frame, plainButton)
		setKeyDown(false)
		if not ok then
			error(result, 0)
		end
		return result
	end
	interactive(frame, "click")
	local nameplate = A_Admin.ClickNamePlate(frame)
	if nameplate then
		return true
	end
	if nameplate == false then
		error("cannot click " .. nameOf(frame) .. ": it ignores the mouse", 0)
	end
	takesMouse(frame, "click")
	pointAt(frame)
	local onDown, onUp
	if isEnabled(frame) then
		onDown, onUp = clickEdges(frame, button)
	end
	pressed(button, frame)
	-- The event can have hidden or disabled the frame.
	if not frame:IsVisible() then
		letGo(button)
		released(button)
		return false
	end
	local enabled = isEnabled(frame)
	-- A disabled button hears the press and the release, but is not clicked.
	runScript(frame, "OnMouseDown", button)
	if enabled then
		pressText(frame)
		if onDown then
			frame:Click(button, true)
		end
		push(frame, frame:IsVisible())
	end
	letGo(button, frame:IsVisible() and frame or nil)
	releaseText()
	-- A frame that was hidden meanwhile hears nothing of the release.
	if frame:IsVisible() then
		runScript(frame, "OnMouseUp", button, true)
		if onUp and isEnabled(frame) then
			frame:Click(button, false)
		end
		push(frame, false)
	end
	released(button)
	return enabled
end)

local function plain(text)
	if type(text) ~= "string" or issecretvalue(text) then
		return nil
	end
	return (text:gsub("|c%x%x%x%x%x%x%x%x", ""):gsub("|cn[^:]*:", ""):gsub("|r", ""))
end

-- The first text of a menu entry.
local function entryText(frame)
	for _, region in ipairs({ frame:GetRegions() }) do
		local text = region:IsObjectType("FontString") and plain(region:GetText())
		if text and text ~= "" then
			return text
		end
	end
end

-- The open menus. Blizzard_Menu gives them this method and no parent.
local function openMenus()
	local menus, frame = {}, EnumerateFrames()
	while frame do
		if frame.EnumerateElementDescriptions and frame:IsVisible() then
			menus[#menus + 1] = frame
		end
		frame = EnumerateFrames(frame)
	end
	return menus
end

-- Calls fn(entry, text, menu) for each entry of the open menus, except those in `skip`, until it returns true.
local function eachMenuEntry(skip, fn)
	local open = false
	local function walk(menu, frame)
		for _, child in ipairs({ frame:GetChildren() }) do
			local text = child.GetElementDescription and entryText(child)
			if text and fn(child, text, menu) or walk(menu, child) then
				return true
			end
		end
	end
	for _, menu in ipairs(openMenus()) do
		if not skip[menu] then
			open = true
			if walk(menu, menu) then
				break
			end
		end
	end
	return open
end

local SUBMENU_DELAY = 0.4

-- Mecha.ChooseFromMenu(text, ...): clicks an entry of the open menu, given by its text. More texts go
-- through submenus: ChooseFromMenu("Sort by", "Name") points at "Sort by" and clicks "Name".
Mecha.ChooseFromMenu = I.entry(function(...)
	local path, visited = { ... }, {}
	for depth, wanted in ipairs(path) do
		local found, foundMenu, texts = nil, nil, {}
		local open = eachMenuEntry(visited, function(entry, text, menu)
			texts[#texts + 1] = text
			if text == wanted then
				found, foundMenu = entry, menu
				return true
			end
		end)
		if not open then
			error(("cannot choose %q: no %s is open"):format(tostring(wanted), depth > 1 and "submenu" or "menu"), 0)
		elseif not found then
			error(("cannot choose %q: the menu has %s"):format(tostring(wanted), table.concat(texts, ", ")), 0)
		end
		visited[foundMenu] = true
		if depth < #path then
			Mecha.Hover(found)
			Mecha.AdvanceTime(SUBMENU_DELAY)
		else
			Mecha.Click(found)
		end
	end
end)

-- Mecha.Drag(frame, target): drags a frame with the left mouse button and lets go over another
-- frame, or over WorldFrame for the world, where no frame is.
-- Mecha.Drag(frame, x, y): the mouse moves by that much instead, to the right and up, as when a
-- window is taken to another place. In an edit box this selects text.
-- A tenth of a second passes on the way, so scripts that follow the mouse run.
Mecha.Drag = I.entry(function(frame, target, y)
	local startDrag, movePointer = I.need("StartDrag"), I.need("MovePointer")
	local byDistance = type(target) == "number" and type(y) == "number"
	if not byDistance and not (type(target) == "table" and target.IsVisible) then
		error("Mecha.Drag(frame, target): expected a frame, WorldFrame for the world, or a distance x, y", 0)
	end
	interactive(frame, "drag")
	takesMouse(frame, "drag")
	if not isEnabled(frame) then
		error("cannot drag " .. nameOf(frame) .. ": it is disabled", 0)
	end
	if not byDistance then
		interactive(target, "drop something on")
	end

	local button = "LeftButton"
	pointAt(frame)
	pressed(button, frame)
	if not frame:IsVisible() then
		letGo(button)
		released(button)
		interactive(frame, "drag")
	end
	runScript(frame, "OnMouseDown", button)
	local selects = pressText(frame)
	push(frame, frame:IsVisible())
	local dragged, isSource = startDrag(frame, button)
	-- A window can also follow the mouse from its OnMouseDown on.
	local moved = byDistance and movePointer(target, y) or selects
	if dragged or moved then
		if byDistance then
			Mecha.AdvanceTime(0.1)
		elseif target == WorldFrame then
			Mecha.Unhover()
			Mecha.AdvanceTime(0.1)
		elseif target ~= frame then
			Mecha.Hover(target)
			Mecha.AdvanceTime(0.1)
		end
	end
	local over = byDistance and frame or target
	letGo(button, over ~= WorldFrame and over:IsVisible() and over or nil)
	releaseText()
	if dragged then
		-- The dragged frame hears no OnMouseUp, one that let the press through does.
		if not isSource and frame:IsVisible() then
			runScript(frame, "OnMouseUp", button, frame:IsMouseOver())
		end
		A_Admin.FinishDrag(not byDistance and target ~= WorldFrame and target or nil)
		if target == WorldFrame then
			A_Admin.DropOnWorld()
		end
	elseif frame:IsVisible() then
		runScript(frame, "OnMouseUp", button, frame:IsMouseOver())
	end
	push(frame, false)
	released(button)
	if not (dragged or moved) then
		local reason = [[: it has no OnDragStart script, or RegisterForDrag("LeftButton") is missing]]
		error("cannot drag " .. nameOf(frame) .. reason, 0)
	end
end)

-- Mecha.PressKey(key): presses and releases a key like a player, such as "F5" or "SHIFT-T". A frame
-- that listens to the keyboard gets it, or else its key binding runs. "BUTTON4" or "MOUSEWHEELUP" is
-- the mouse where no frame takes it: only the binding runs.
Mecha.PressKey = I.entry(function(key)
	I.need("PressKey")(key)
	I.need("ReleaseKey")(key)
end)

-- Mecha.Type(text): types a text into the edit box that has the focus, letter by letter, such as
-- Mecha.Type("/reload\n"), where the last letter is ENTER.
Mecha.Type = I.entry(function(text)
	if type(text) ~= "string" then
		error("Mecha.Type(text): expected a text", 0)
	end
	for letter in text:gmatch("[%z\1-\127\194-\244][\128-\191]*") do
		if not GetCurrentKeyBoardFocus() then
			error("Mecha.Type: no edit box has the focus for " .. ("%q"):format(letter), 0)
		end
		local key = letter == "\n" and "ENTER" or letter == " " and "SPACE" or letter:upper()
		I.need("PressKey")(key, letter)
		I.need("ReleaseKey")(key)
	end
end)

-- Mecha.SetClipboard(text): what Mecha.PressKey("CTRL-V") pastes. The clipboard of the computer stays
-- as it is, and Mecha.GetClipboard() gives what "CTRL-C" in an edit box or CopyToClipboard copied.
Mecha.SetClipboard = I.entry(function(text)
	I.need("SetClipboard")(text)
end)
Mecha.GetClipboard = I.entry(function()
	return I.need("GetClipboard")()
end)

local function takesWheel(frame)
	return frame:IsMouseWheelEnabled() and hasHandler(frame, "OnMouseWheel")
end

-- Mecha.Scroll(frame, steps): turns the wheel over a frame, up by one step, or by `steps`, which are
-- negative for down. The frame gets it, or the nearest parent that listens to the wheel. If there is
-- none, the key binding of the wheel runs.
Mecha.Scroll = I.entry(function(frame, steps)
	steps = steps == nil and 1 or steps
	if type(steps) ~= "number" then
		error("Mecha.Scroll(frame, steps): expected a number of steps", 0)
	end
	interactive(frame, "scroll")
	if frame ~= I.hovered and frame:IsMouseMotionEnabled() then
		Mecha.Hover(frame)
	end
	for _ = 1, math.abs(steps) do
		local target = frame
		while target and not takesWheel(target) do
			target = target:GetParent()
		end
		if target then
			runScript(target, "OnMouseWheel", steps > 0 and 1 or -1)
		else
			Mecha.PressKey(steps > 0 and "MOUSEWHEELUP" or "MOUSEWHEELDOWN")
		end
	end
end)

Mecha.Hover = I.entry(function(frame)
	interactive(frame, "hover")
	Mecha.Unhover()
	I.hovered = frame
	I.need("SetMouseOverFrame")(frame)
	runScript(frame, "OnEnter", true)
end)

Mecha.Unhover = I.entry(function()
	local frame, link = I.hovered, I.hoveredLink
	I.hovered, I.hoveredLink = nil, nil
	I.need("SetMouseOverFrame")(nil)
	if frame then
		runScript(frame, "OnLeave", true)
	elseif link then
		I.need("RunLinkScript")(link.region, link.index, "OnHyperlinkLeave")
	end
end)

-- `wanted` is the data of the link such as "item:6948", or the start of it, or the text it shows.
local function isLink(link, wanted)
	return wanted == nil
		or wanted == link.link
		or wanted == link.text
		or wanted == link.label
		or "[" .. wanted .. "]" == link.label
		or link.link:sub(1, #wanted + 1) == wanted .. ":"
end

local function findLink(frame, wanted, verb)
	interactive(frame, verb .. " a link in")
	local links = I.need("GetLinks")(frame)
	local others = {}
	for _, link in ipairs(links) do
		if isLink(link, wanted) then
			if link.heard then
				return link
			end
			local owner = nameOf(link.region:GetParent())
			error(("cannot %s the link %s: %s:SetHyperlinksEnabled(true) is missing"):format(verb, link.link, owner), 0)
		end
		others[#others + 1] = link.link
	end
	local shown = #others > 0 and "It shows " .. table.concat(others, ", ") or "It shows no links"
	error(("cannot %s the link %s in %s. %s"):format(verb, tostring(wanted), nameOf(frame), shown), 0)
end

-- Mecha.ClickLink(frame, link, button): clicks a link in a text of the frame or its children. Without
-- `link` it takes the first one.
Mecha.ClickLink = I.entry(function(frame, wanted, button)
	local link = findLink(frame, wanted, "click")
	I.need("RunLinkScript")(link.region, link.index, "OnHyperlinkClick", button or "LeftButton")
end)

-- Mecha.Unhover() leaves the link again.
Mecha.HoverLink = I.entry(function(frame, wanted)
	local link = findLink(frame, wanted, "hover")
	Mecha.Unhover()
	I.hoveredLink = link
	I.need("RunLinkScript")(link.region, link.index, "OnHyperlinkEnter")
end)
