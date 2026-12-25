-- Core plumbing. Everything here is loaded securely; tests call it from tainted code.
--
-- Taint rules this file has to respect:
--  * state changes and the events they fire must run untainted, or Blizzard handlers would look
--    as if the test had called them. `I.entry` functions run with a clean stack for that.
--  * callbacks supplied by a test must keep the test's taint, so helpers that take one are
--    ordinary functions and only use `I.entry` functions for their own bookkeeping.
--  * reading a slot written by an addon taints the reader, so option tables go through `I.clean`.

Mecha.version = 1

local function pack(...)
	return { n = select("#", ...), ... }
end
I.pack = pack

-- Calls fn untainted even when the caller is an addon. The game has no such thing on purpose, so this
-- uses a fresh coroutine, whose stack the engine starts clean. securecall is no substitute: it only
-- protects the caller, and the engine still blames the outer addon for protected calls made inside it.
local function guard(fn, ...)
	if not issecure() then
		error("mecha: could not leave the addon's taint; state changes would be blamed on the addon", 0)
	end
	return fn(...)
end
local function runClean(fn, ...)
	if issecure() then
		return pcall(fn, ...)
	end
	if A_Admin.RunSecure then
		-- For engines whose coroutines inherit taint: there a new coroutine would not run clean.
		return pcall(A_Admin.RunSecure, guard, fn, ...)
	end
	return coroutine.resume(coroutine.create(guard), fn, ...)
end
I.runClean = runClean

function I.entry(fn)
	return function(...)
		local r = pack(runClean(fn, ...))
		if r[1] ~= true then
			error(r[2] or "mecha: internal call failed", 0)
		end
		return unpack(r, 2, r.n)
	end
end

local function clean(value, depth)
	if type(value) ~= "table" or (depth or 0) > 8 then
		return value
	end
	local copy, k, v = {}, securecall(next, value)
	while k ~= nil do
		copy[k] = clean(v, (depth or 0) + 1)
		k, v = securecall(next, value, k)
	end
	return copy
end
I.clean = clean

function I.log(text)
	if C_Log and C_Log.LogMessage then
		C_Log.LogMessage("[mecha] " .. text)
	else
		print("[mecha] " .. text)
	end
end

function I.need(name)
	local fn = A_Admin and A_Admin[name]
	if not fn then
		error("mecha: this engine has no A_Admin." .. name, 0)
	end
	return fn
end

function I.fire(event, ...)
	A_Admin.FireEvent(event, ...)
end

-- Blocked and forbidden actions, recorded for the assertions.
I.actions = {}
local KINDS = {
	ADDON_ACTION_BLOCKED = "blocked",
	ADDON_ACTION_FORBIDDEN = "forbidden",
	MACRO_ACTION_BLOCKED = "blocked",
	MACRO_ACTION_FORBIDDEN = "forbidden",
}
local listener = CreateFrame("Frame")
for event in pairs(KINDS) do
	listener:RegisterEvent(event)
end
listener:SetScript("OnEvent", function(_, event, a, b)
	local isMacro = event:sub(1, 5) == "MACRO"
	I.actions[#I.actions + 1] = {
		kind = KINDS[event],
		event = event,
		addon = not isMacro and a or nil,
		func = isMacro and a or b,
	}
end)

-- One frame at 60 Hz, in whole nanoseconds like the engine's clock.
local FRAME = 16666667

-- Mecha.AdvanceTime(seconds): simulates that much time in frames, as the game would, so timers and
-- animations started on the way progress too. AdvanceTime(0) runs one frame that takes no time.
-- The engine allows one opt-in to the manual clock per client.
Mecha.AdvanceTime = I.entry(function(seconds)
	if type(seconds) ~= "number" or seconds < 0 then
		error("Mecha.AdvanceTime(seconds): expected a non-negative number", 0)
	end
	if not I.manualClock then
		I.need("SetManualClock")(GetTime())
		I.manualClock = true
	end
	local left = math.floor(seconds * 1e9 + 0.5)
	repeat
		local step = math.min(left, FRAME)
		A_Admin.AdvanceTime(step / 1e9)
		left = left - step
	until left <= 0
end)

-- Mecha.FinishAnimations([limit]): simulates time until the running animations have ended, such as the
-- fade of a window that just opened, together with those that they start. Animations that repeat, and
-- those that would go on for longer than `limit` seconds (1), are left as they are.
Mecha.FinishAnimations = I.entry(function(limit)
	limit = limit or 1
	local waited = 0
	while waited < limit do
		local left = I.need("GetAnimationTimeLeft")(limit - waited)
		if left <= 0 then
			break
		end
		-- One more frame, for what their end changes.
		Mecha.AdvanceTime(left + FRAME / 1e9)
		waited = waited + left + FRAME / 1e9
	end
end)

local function setWaiter(event, waiter)
	local frame = I.waitFrame
	if not frame then
		frame = CreateFrame("Frame")
		I.waitFrame = frame
		frame:SetScript("OnEvent", function(_, fired, ...)
			local current = I.waiter
			if current and fired == current.event and not current.args then
				current.args = pack(...)
			end
		end)
	end
	frame:UnregisterAllEvents()
	I.waiter = waiter
	if waiter then
		frame:RegisterEvent(event)
	end
end
local beginWait = I.entry(function(event)
	setWaiter(event, { event = event })
end)
local waitResult = I.entry(function()
	return I.waiter and I.waiter.args
end)
local endWait = I.entry(function()
	setWaiter(nil, nil)
end)

-- Mecha.WaitForEvent(event [, timeout [, trigger]]) -> event arguments.
-- Advances the manual clock in 0.1 s steps, so timers and OnUpdate run while waiting.
-- `trigger` runs after listening starts and keeps the caller's taint.
function Mecha.WaitForEvent(event, timeout, trigger)
	timeout = timeout or 10
	beginWait(event)
	if trigger then
		local ok, err = pcall(trigger)
		if not ok then
			endWait()
			error(err, 0)
		end
	end
	local waited = 0
	while not waitResult() and waited < timeout do
		Mecha.AdvanceTime(0.1)
		waited = waited + 0.1
	end
	local args = waitResult()
	endWait()
	if not args then
		error(("%s did not fire within %s s"):format(event, timeout), 2)
	end
	return unpack(args, 1, args.n)
end

-- Mecha.RecordEvents(fn) -> { "EVENT", ... } in dispatch order.
local startRecording = I.entry(function()
	local frame = I.recordFrame or CreateFrame("Frame")
	I.recordFrame = frame
	I.recorded = {}
	frame:SetScript("OnEvent", function(_, event)
		I.recorded[#I.recorded + 1] = event
	end)
	frame:RegisterAllEvents()
end)
local stopRecording = I.entry(function()
	I.recordFrame:UnregisterAllEvents()
	return I.recorded
end)
function Mecha.RecordEvents(fn)
	startRecording()
	local ok, err = pcall(fn)
	local events = stopRecording()
	if not ok then
		error(err, 0)
	end
	return events
end
