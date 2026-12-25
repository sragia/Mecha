-- hooksecurefunc puts such a function around the one that was there, once for each hook. The
-- client has a C function in this place, and callstack.rs shows this one as a C function. It is
-- Lua code because a native function would stop the taint of the original.
local runScript = ...
local select = select

local function packResults(...)
  return { n = select("#", ...), ... }
end

local function unpackResults(results, index)
  if index <= results.n then
    return results[index], unpackResults(results, index + 1)
  end
end

return function(original, hook)
  -- An error of the original ends the call. An error of the hook goes to the error handler.
  return function(...)
    local results = packResults(original(...))
    runScript(hook, ...)
    return unpackResults(results, 1)
  end
end
