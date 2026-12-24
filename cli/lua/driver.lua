-- The one "test file" the engine's run-tests command sees. It loads the real test files from the
-- strings in FILES, so their chunk names are those of the addon, and wraps every test they register
-- to report name, time, message and stack. FILES, FILTER and TIMEOUT come from cli/src/commands/test.mjs.
--
-- mecha.lua makes tests run as addon code, so test code is always called behind securecall:
-- without it this driver, and with it the next test, would inherit the taint.
local STEP = 0.05

local function failure(err)
	return { message = text(err), stack = debug.traceback("", 2) }
end

local function advance(seconds)
	if Mecha and Mecha.AdvanceTime then
		return Mecha.AdvanceTime(seconds)
	end
	if not MechaManualClock then
		A_Admin.SetManualClock(GetTime())
		MechaManualClock = true
	end
	A_Admin.AdvanceTime(seconds)
end

local function runAsync(fn)
	local finished, problem = false, nil
	local function done(assertion)
		if assertion and not finished then
			local ok, err = xpcall(assertion, failure)
			if not ok then
				problem = err
			end
		end
		finished = true
	end
	local ok, err = xpcall(function() fn(done) end, failure)
	if not ok then
		return err
	end
	local waited = 0
	while not finished and waited < TIMEOUT do
		securecall(advance, STEP)
		waited = waited + STEP
	end
	if not finished then
		return { message = ("done() was not called within %g simulated seconds"):format(TIMEOUT), stack = "" }
	end
	return problem
end

local function runSync(fn)
	local ok, err = xpcall(fn, failure)
	return not ok and err or nil
end

local function instrument(entry, file, index)
	local fn, run = entry.fn, entry.async and runAsync or runSync
	entry.async = false
	entry.fn = function()
		-- Each test names the calls it depends on, also when an earlier test made the same ones.
		if A_Admin.ReportUnmodelledCallsAgain then
			A_Admin.ReportUnmodelledCallsAgain()
		end
		emit({ t = "test-start", file = file, name = entry.name, index = index })
		local started = debugprofilestop()
		local called, problem = securecall(pcall, run, fn)
		if not called then
			problem = { message = text(problem), stack = "" }
		end
		emit({
			t = "test-end",
			file = file,
			name = entry.name,
			index = index,
			ok = problem == nil,
			message = problem and problem.message,
			stack = problem and problem.stack,
			ms = debugprofilestop() - started,
		})
	end
end

local kept = {}
for _, file in ipairs(FILES) do
	__addon_tests = {}
	local chunk, syntaxError = loadstring(file.source, "@" .. file.chunk)
	local ok, err = chunk ~= nil, { message = syntaxError, stack = "" }
	if chunk then
		local found, namespace = pcall(C_AddOns.GetAddOnLocalTable, file.addon)
		ok, err = securecall(xpcall, function()
			chunk(file.addon, found and namespace or nil)
		end, failure)
	end
	if not ok then
		emit({ t = "file-error", file = file.id, message = err.message, stack = err.stack })
	end
	local registered = 0
	for _, entry in ipairs(__addon_tests) do
		registered = registered + 1
		if FILTER == "" or tostring(entry.name):lower():find(FILTER, 1, true) then
			instrument(entry, file.id, registered)
			kept[#kept + 1] = entry
		end
	end
	emit({ t = "file", file = file.id, registered = registered })
end
__addon_tests = kept
emit({ t = "planned", count = #kept })
