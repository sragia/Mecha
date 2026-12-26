-- Loaded as an ordinary addon, so everything here is tainted by "MechaConformance".
MechaConformance = {}
local C = MechaConformance
MAX_PLAYER_LEVEL = 77 -- a name that older clients had: 16-globals.lua

-- Evidence prefixes used by the cases:
--   doc:   Interface/AddOns/Blizzard_APIDocumentationGenerated/<file> of 12.2.0.71601
--   lua:   Blizzard Lua, path below Interface/AddOns
--   wiki:  warcraft.wiki.gg page
--   elune: Meorawr/elune, a reimplementation of the client's Lua taint model (always "inferred")

local function oneLine(value)
	return (tostring(value):gsub("[\t\r\n]+", " | "))
end

local function report(kind, ...)
	C_Log.LogMessage("##" .. strjoin("\t", kind, ...))
end

local function register(basis, id, evidence, fn)
	if type(fn) ~= "function" or not evidence:match("^%a+:") then
		error("case " .. id .. " needs evidence and a body", 3)
	end
	report("PLAN", id, basis, evidence)
	test(id, function()
		local ok, err = pcall(function()
			if issecure() then
				error("the case is running as secure code")
			end
			fn()
		end)
		local resetOk, resetErr = pcall(Mecha.Reset)
		if ok and not resetOk then
			ok, err = false, "reset failed: " .. tostring(resetErr)
		end
		report("RESULT", id, ok and "pass" or "fail", ok and "" or oneLine(err))
		if not ok then
			error(err, 0)
		end
	end)
end

-- C.documented: the evidence states the expected behaviour.
-- C.inferred: the expectation follows from the evidence, but no source states it.
function C.documented(id, evidence, fn)
	register("documented", id, evidence, fn)
end
function C.inferred(id, evidence, fn)
	register("inferred", id, evidence, fn)
end

-- Last line of every test file, so the runner can tell that the whole file loaded.
function C.done()
	report("DONE")
end

local function show(value)
	return issecretvalue(value) and "<secret " .. type(value) .. ">" or tostring(value)
end
C.show = show

function C.eq(actual, expected, what)
	if issecretvalue(actual) or actual ~= expected then
		error(("%s: expected %s, got %s"):format(what or "value", show(expected), show(actual)), 2)
	end
end

-- fn must raise an error. Returns the message.
function C.raises(fn, what)
	local ok, err = pcall(fn)
	if ok then
		error((what or "the call") .. " should raise an error", 2)
	end
	return tostring(err)
end

function C.allowed(fn, what)
	local result = { pcall(fn) }
	if not result[1] then
		error((what or "the call") .. " should be allowed, but raised: " .. show(result[2]), 2)
	end
	return unpack(result, 2, 10)
end

-- Runs source text as Blizzard code. Tainted values can be passed as arguments.
function C.secure(source, ...)
	return Mecha.RunSecure(source, ...)
end

-- Compares the content of a secret. Blizzard removes secretunwrap from the addon environment.
function C.contains(value, expected)
	return C.secure([[
		local value, expected = ...
		if issecretvalue(value) then
			value = (secretunwrap or __secureenv.secretunwrap)(value)
		end
		return value == expected
	]], value, expected)
end

-- Runs fn with only the given addon restrictions: Combat, Encounter, ChallengeMode, PvPMatch or Map.
function C.withRestriction(name, fn)
	local map, own = name == "Map", nil
	if name == "Combat" then
		Mecha.EnterCombat()
	elseif name == "ChallengeMode" then
		Mecha.StartKeystone()
	else
		own = true
		C.secure("A_Admin.SetRestrictionContext(...)", name == "Encounter", 0, name == "PvPMatch" and 3 or 0, map and 1 or 0, 0, map)
	end
	local ok, err = pcall(function()
		for kind, active in pairs(Mecha.Restrictions()) do
			C.eq(active, kind == name, "precondition: restriction " .. kind)
		end
		fn()
	end)
	if own then
		C.secure("A_Admin.SetRestrictionContext(false, 0, 0, 0, 0, false)")
	end
	if not ok then
		error(name .. ": " .. tostring(err), 0)
	end
	Mecha.Reset()
end

-- A secure frame method or function call on behalf of Blizzard code.
function C.secureCall(object, method, ...)
	return Mecha.RunSecure("local o, m = ...; return o[m](o, select(3, ...))", object, method, ...)
end

-- Two windows of the addon that open while the player logs in: 08-scenarios.lua.
for _, event in ipairs({ "PLAYER_LOGIN", "PLAYER_ENTERING_WORLD" }) do
	local window = CreateFrame("Frame", "MechaConfWindow_" .. event, UIParent)
	window:SetSize(1, 1)
	window:SetPoint("BOTTOMLEFT")
	window:Hide()
	tinsert(UISpecialFrames, window:GetName())
	window:RegisterEvent(event)
	window:SetScript("OnEvent", function(self) self:Show() end)
end
