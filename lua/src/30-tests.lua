-- Makes `wow-sim run-tests` files run as addon code.
--
-- The engine executes a test file as secure host code. Its functions would then stay secure when a
-- timer, event or script calls them, which hides the taint bugs these tests exist to find. The
-- TestFramework addon loads after this file, so `test` and `async_test` are wrapped as they are
-- defined: on the first use in a file, the file, the globals it created and the functions it can
-- reach become tainted by its addon. Code between two `test` calls is tainted as "TestFramework" until
-- the first test runs.

local function fileOwner(source)
	return source:match("([^/\\]+)[/\\]tests[/\\][^/\\]+%.lua$") or "MechaTest"
end

local function stamp(fn, owner, source, seen)
	if seen[fn] then
		return
	end
	seen[fn] = true
	local info = debug.getinfo(fn, "S")
	if info.what == "C" or info.source ~= source then
		return
	end
	debug.setobjecttaint(fn, owner)
	I.owners[fn] = owner
	local index = 1
	while true do
		local name, value = debug.getupvalue(fn, index)
		if not name then
			break
		end
		if type(value) == "function" then
			stamp(value, owner, source, seen)
		elseif type(value) == "table" and not seen[value] then
			seen[value] = true
			local k, v = securecall(next, value)
			while k ~= nil do
				if type(v) == "function" then
					stamp(v, owner, source, seen)
				end
				k, v = securecall(next, value, k)
			end
		end
		index = index + 1
	end
end

local known
local function snapshot()
	known = {}
	for key in next, _G do
		known[key] = true
	end
end

local function rewriteTainted(owner, keys)
	debug.setstacktaint(owner)
	for _, key in ipairs(keys) do
		_G[key] = rawget(_G, key)
	end
end

local adopt = I.entry(function(fn, source, rescan)
	local owner = fileOwner(source)
	I.testOwner = owner
	local seen = {}
	if I.testSource ~= source or rescan then
		I.testSource = source
		local fresh = {}
		for key, value in next, _G do
			local secure, by = securecall(issecurevariable, _G, key)
			if not known[key] and (secure or by == "TestFramework") then
				fresh[#fresh + 1] = key
				if type(value) == "function" then
					stamp(value, owner, source, seen)
				end
			end
		end
		securecall(rewriteTainted, owner, fresh)
		if rescan then
			snapshot()
		end
	end
	stamp(fn, owner, source, seen)
	return owner
end)

local function guarded(fn)
	return function(...)
		if issecure() then
			error("mecha: the test is running as secure code", 0)
		end
		return fn(...)
	end
end

local function wrap(register)
	return function(name, fn)
		local source = debug.getinfo(fn, "S").source
		local owner = adopt(fn, source)
		local body = function(...)
			if I.scanned ~= source then
				-- The file has finished loading: pick up what it defined after its first test.
				I.scanned = source
				adopt(fn, source, true)
			end
			debug.setstacktaint(owner)
			return guarded(fn)(...)
		end
		I.runClean(register, name, body)
		-- Returning tainted taints the calling file, like code loaded from an addon.
		debug.setstacktaint(owner)
	end
end

-- Watch for the framework's two definitions, then restore the metatable. When nothing defines them
-- before the first timer tick (a dev window), the watch is dropped, because writes that pass through
-- it lose their owner's taint.
local mt = getmetatable(_G) or {}
local previous = rawget(mt, "__newindex")
local hooked, remaining, armed = { test = true, async_test = true }, 2, true
local function disarm()
	if armed then
		armed = false
		rawset(mt, "__newindex", previous)
		snapshot()
	end
end
rawset(mt, "__newindex", function(t, key, value)
	local wanted = hooked[key] and type(value) == "function"
	if wanted then
		value = wrap(value)
	end
	if type(previous) == "function" then
		previous(t, key, value)
	else
		rawset(type(previous) == "table" and previous or t, key, value)
	end
	if wanted then
		remaining = remaining - 1
		if remaining == 0 then
			disarm()
		end
	end
end)
if not getmetatable(_G) then
	setmetatable(_G, mt)
end
C_Timer.After(0, disarm)
