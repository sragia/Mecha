-- Runs one step of a chunk built by cli/src/execlua.mjs and reports how it went.
local function traceback(err)
	return { message = text(err), stack = debugstack(2) }
end

local function step(name, fn)
	local ok, err = xpcall(fn, traceback)
	emit({ t = "step", name = name, ok = ok, message = not ok and err.message or nil, stack = not ok and err.stack or nil })
	return ok
end

local function show(value)
	if type(value) ~= "table" or (issecretvalue and issecretvalue(value)) then
		return type(value) == "string" and not (issecretvalue and issecretvalue(value)) and value or text(value)
	end
	if type(rawget(value, 0)) == "userdata" and value.GetObjectType then
		-- An unnamed frame without a parent has no debug name.
		return ("<%s>"):format(strtrim(text(value:GetObjectType()) .. " " .. text(value:GetDebugName())))
	end
	local parts = {}
	for key, item in next, value do
		if #parts == 50 then
			parts[#parts + 1] = "..."
			break
		end
		parts[#parts + 1] = text(key) .. " = " .. text(item)
	end
	table.sort(parts)
	return "{ " .. table.concat(parts, ", ") .. " }"
end

-- Some engine commands swap `print` for one that skips the bridge addon's hook while this runs.
if A_Print and print == A_Print then
	hooksecurefunc("print", function(...)
		local parts = {}
		for i = 1, select("#", ...) do
			parts[i] = text((select(i, ...)))
		end
		emit({ t = "print", text = table.concat(parts, " ") })
	end)
end

local function unmodelledCalls()
	return A_Admin and A_Admin.GetUnmodelledCalls and A_Admin.GetUnmodelledCalls() or {}
end

-- Runs user code like a REPL: an expression's values are the result. With an owner it is code of
-- that addon, and errors name it.
local function evaluate(code, report, owner)
	local chunk = loadstring("return " .. code, "=lua")
	if not chunk then
		chunk = assert(loadstring(code, "=lua"))
	end
	local function collect(...)
		local shown = {}
		for i = 1, select("#", ...) do
			shown[i] = show((select(i, ...)))
		end
		return shown
	end
	local before = unmodelledCalls()
	if owner then
		report(collect(Mecha.RunTainted(owner, chunk)))
	else
		report(collect(chunk()))
	end
	-- Whoever asks for a value has to know that it is only a default.
	for name, call in next, unmodelledCalls() do
		local line = call.lastCaller and call.lastCaller:match("^lua:(%d+)$")
		if line and call.count > (before[name] and before[name].count or 0) then
			emit({ t = "unmodelled", name = name, source = "lua", line = tonumber(line) })
		end
	end
end
