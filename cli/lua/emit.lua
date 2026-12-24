-- Writes one "@@MECHA {json}" line per event to the engine's stdout. This text is pasted into every
-- chunk that reports something: sharing it through a global written by an addon would taint the reader.
local out = io and io.stdout
local ESCAPES = { ['"'] = '\\"', ["\\"] = "\\\\", ["\n"] = "\\n", ["\r"] = "\\r", ["\t"] = "\\t" }

local function text(value)
	if issecretvalue and issecretvalue(value) then
		return "<secret " .. type(value) .. ">"
	end
	local ok, result = pcall(tostring, value)
	if not ok or type(result) ~= "string" then
		return "<" .. type(value) .. ">"
	end
	return result
end

local function encode(value, depth)
	local kind = type(value)
	if issecretvalue and issecretvalue(value) then
		return '"' .. text(value) .. '"'
	elseif kind == "nil" then
		return "null"
	elseif kind == "boolean" then
		return tostring(value)
	elseif kind == "number" and value == value and value ~= math.huge and value ~= -math.huge then
		return ("%.14g"):format(value)
	elseif kind == "table" and depth < 6 then
		local parts = {}
		if #value > 0 or next(value) == nil then
			for i = 1, #value do
				parts[i] = encode(value[i], depth + 1)
			end
			return "[" .. table.concat(parts, ",") .. "]"
		end
		for key, item in next, value do
			parts[#parts + 1] = encode(text(key), depth + 1) .. ":" .. encode(item, depth + 1)
		end
		return "{" .. table.concat(parts, ",") .. "}"
	end
	local escaped = text(value):gsub('[%c"\\]', function(c)
		return ESCAPES[c] or ("\\u%04x"):format(c:byte())
	end)
	return '"' .. escaped .. '"'
end

local function emit(event)
	if out then
		out:write("@@MECHA ", encode(event, 0), "\n")
		out:flush()
	end
end
