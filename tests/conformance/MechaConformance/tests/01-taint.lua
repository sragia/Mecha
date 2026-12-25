local C = MechaConformance
local WIKI = "wiki:Secure Execution and Tainting"

C.documented("taint.global-written-by-addon", WIKI .. "#What can be tainted; wiki:API issecurevariable", function()
	MechaConfGlobal = 1
	local secure, source = issecurevariable("MechaConfGlobal")
	C.eq(secure, false, "isSecure")
	C.eq(source, "MechaConformance", "taint source")
end)

C.documented("taint.unused-variable-is-secure", "wiki:API issecurevariable#Details", function()
	local secure, source = issecurevariable("MechaConfNeverDefined")
	C.eq(secure, true, "isSecure")
	C.eq(source, nil, "taint source")
end)

C.documented("taint.secure-global", WIKI .. "#What can be tainted", function()
	C.secure("MechaConfSecure = 1")
	C.eq(issecurevariable("MechaConfSecure"), true, "global written by secure code")
end)

C.documented("taint.reading-secure-global-stays-secure", WIKI .. "#What can be tainted", function()
	local after = C.secure("MechaConfSecure = 1; local _ = MechaConfSecure; return issecure()")
	C.eq(after, true, "issecure")
end)

C.documented("taint.reading-tainted-global-taints", WIKI .. "#What can be tainted", function()
	MechaConfGlobal = 1
	local before, after = C.secure("local before = issecure(); local _ = MechaConfGlobal; return before, issecure()")
	C.eq(before, true, "before the read")
	C.eq(after, false, "after the read")
end)

C.documented("taint.written-after-tainted-read", WIKI .. "#What can be tainted", function()
	MechaConfGlobal = 1
	C.secure("MechaConfBefore = 1; local _ = MechaConfGlobal; MechaConfAfter = 1")
	C.eq(issecurevariable("MechaConfBefore"), true, "written before the read")
	C.eq(issecurevariable("MechaConfAfter"), false, "written after the read")
end)

C.documented("taint.addon-overwrites-secure-global", WIKI .. "#What can be tainted", function()
	C.secure("MechaConfOverwrite = 1")
	MechaConfOverwrite = 2
	C.eq(issecurevariable("MechaConfOverwrite"), false, "overwritten global")
end)

C.documented("taint.table-fields-are-separate", WIKI .. "#What can be tainted; wiki:API issecurevariable", function()
	local t = C.secure("return { a = 1, b = 2 }")
	t.b = 3
	C.eq(issecurevariable(t, "a"), true, "untouched field")
	local secure, source = issecurevariable(t, "b")
	C.eq(secure, false, "field written by the addon")
	C.eq(source, "MechaConformance", "taint source")
	C.eq(C.secure("local t = ...; local _ = t.a; return issecure()", t), true, "after reading the clean field")
	C.eq(C.secure("local t = ...; local _ = t.b; return issecure()", t), false, "after reading the tainted field")
end)

C.inferred("taint.array-slots", WIKI .. "#What can be tainted; elune:tests/luatest_scriptcases.lua", function()
	local t = C.secure("return { 1, 2 }")
	t[2] = 3
	C.eq(C.secure("local t = ...; local _ = t[1]; return issecure()", t), true, "after reading the clean slot")
	C.eq(C.secure("local t = ...; local _ = t[2]; return issecure()", t), false, "after reading the tainted slot")
end)

C.inferred("taint.nil-write", "elune:tests/luatest_scriptcases.lua OP_LOADNIL", function()
	local t = C.secure("return { a = 1 }")
	t.a = nil
	C.eq(issecurevariable(t, "a"), false, "field the addon set to nil")
end)

C.inferred("taint.constants-of-secure-code", "elune:tests/luatest_scriptcases.lua Write secure constant from tainted context; Plater sets options of Blizzard's nameplates this way", function()
	local t = C.secure("return { on = false }")
	t.on = 1
	C.eq(issecurevariable(t, "on"), false, "written by the addon")
	TextureLoadingGroupMixin.AddTexture({ textures = t }, "on")
	C.eq(t.on, true, "the value")
	C.eq(issecurevariable(t, "on"), true, "a constant written by Blizzard's code for the addon")
	TextureLoadingGroupMixin.RemoveTexture({ textures = t }, "on")
	C.eq(t.on, nil, "emptied")
	C.eq(issecurevariable(t, "on"), true, "the nil of Blizzard's code")
end)

C.inferred("taint.rawset", WIKI .. "#What can be tainted", function()
	local t = C.secure("return {}")
	rawset(t, "a", 1)
	C.eq(issecurevariable(t, "a"), false, "field written with rawset")
end)

C.inferred("taint.table-insert", WIKI .. "#What can be tainted", function()
	local t = C.secure("return {}")
	table.insert(t, 1)
	C.eq(C.secure("local t = ...; local _ = t[1]; return issecure()", t), false, "after reading the inserted value")
end)

C.documented("taint.script-in-xml", "github:Townlong-Yak TaintLess.xml, which finds its addon with issecurevariable", function()
	C.eq(C.xml.secure, false, "code in a Script element of an addon")
	C.eq(C.xml.name, "MechaConformance", "its first argument")
	C.eq(type(C.xml.ns), "table", "its second argument")
end)

C.inferred("taint.names-and-lists-of-frames", WIKI .. "#What can be tainted", function()
	for _, name in ipairs({ "MechaConfXmlFrame", "MechaConfXmlFrameChild" }) do
		C.eq(select(2, issecurevariable(name)), "MechaConformance", name .. " from XML")
	end
	C.eq(select(2, issecurevariable(MechaConfXmlFrame, "Children")), "MechaConformance", "the list that parentArray makes")
	C.eq(select(2, issecurevariable(MechaConfXmlFrame.Children, 1)), "MechaConformance", "an entry in it")
	CreateFrame("Frame", "MechaConfNamed")
	C.eq(select(2, issecurevariable("MechaConfNamed")), "MechaConformance", "a name given to CreateFrame")
	C.secure("CreateFrame('Frame', 'MechaConfSecurelyNamed')")
	C.eq(issecurevariable("MechaConfSecurelyNamed"), true, "a name that secure code gave")
end)

C.documented("taint.field-of-a-frame", WIKI .. "#What can be tainted", function()
	local frame = C.secure("local f = CreateFrame('Frame'); f.theirs = 1; return f")
	frame.mine = 1
	C.eq(issecurevariable(frame, "theirs"), true, "field of secure code")
	local secure, source = issecurevariable(frame, "mine")
	C.eq(secure, false, "new field written by the addon")
	C.eq(source, "MechaConformance", "taint source")
	C.eq(C.secure("local f = ...; local _ = f.theirs; return issecure()", frame), true, "after reading the clean field")
	C.eq(C.secure("local f = ...; local _ = f.mine; return issecure()", frame), false, "after reading the addon's field")
end)

-- Blizzard's code calls these through securecallfunction wherever a table may hold values of addons.
C.inferred("taint.reads-through-functions", "ui:Blizzard_SharedXMLBase/SecureTypes.lua (securecallfunction(next, ...), securecallfunction(tremove, ...)); CallbackRegistry.lua", function()
	for name, source in pairs({
		rawget = "rawget(t, 1)", next = "next(t)", unpack = "unpack(t)", tremove = "tremove(t)", concat = "table.concat(t)",
		pairs = "(function() for _ in pairs(t) do end end)()", ipairs = "(function() for _ in ipairs(t) do end end)()",
	}) do
		local code = "local t = ...; local _ = " .. source .. "; return issecure()"
		C.eq(C.secure(code, C.secure("return { 1, 2 }")), true, name .. " of a table of secure code")
		C.eq(C.secure(code, { 1, 2 }), false, name .. " of a table of the addon")
	end
	C.eq(C.secure("securecallfunction(next, ...); return issecure()", { 1 }), true, "after securecallfunction(next, ...)")
end)

-- Addons clean a table of secure code this way: they assign nil to new keys until the table is built anew.
C.inferred("taint.emptied-field-until-a-rehash", "github:Nevcairiel/Bartender4/ActionBars.lua PurgeKey; townlong-yak.com/addons/taintless", function()
	local t = C.secure("return { kept = 1 }")
	t.gone = nil
	C.eq(C.secure("local t = ...; local _ = t.never; return issecure()", t), true, "after reading a field nobody wrote")
	C.eq(C.secure("local t = ...; local _ = t.gone; return issecure()", t), false, "after reading the emptied field")
	local key, rounds = 42, 0
	repeat
		if t[key] == nil then t[key] = nil end
		key, rounds = key + 1, rounds + 1
	until issecurevariable(t, "gone") or rounds == 10000
	C.eq(rounds < 10000, true, "the field is clean at last")
	C.eq(C.secure("local t = ...; local _ = t.gone; return issecure()", t), true, "after reading it then")
	C.eq(issecurevariable(t, "kept"), true, "the other field")
end)

C.documented("taint.issecurevariable-follows-metatable", "wiki:API issecurevariable#Details", function()
	local base = C.secure("return { clean = 1 }")
	base.dirty = 1
	local t = C.secure("return setmetatable({}, { __index = ... })", base)
	C.eq(issecurevariable(t, "clean"), true, "clean inherited field")
	C.eq(issecurevariable(t, "dirty"), false, "tainted inherited field")
end)

C.documented("taint.calling-addon-closure", WIKI .. "#What can be tainted (function closures)", function()
	local inside
	local before = C.secure("local f = ...; local before = issecure(); f(); return before", function()
		inside = issecure()
	end)
	C.eq(before, true, "before the call")
	C.eq(inside, false, "inside the addon function")
end)

C.inferred("taint.persists-after-addon-closure-returns", WIKI .. "#Honey analogy; elune:liblua/ldo.c", function()
	local after = C.secure("local f = ...; f(); return issecure()", function() end)
	C.eq(after, false, "after the addon function returned")
end)

C.documented("taint.secure-function-called-by-addon", WIKI .. "#What can be tainted", function()
	C.secure("function MechaConfIsSecure() return issecure() end")
	C.eq(MechaConfIsSecure(), false, "secure function called from addon code")
	C.eq(C.secure("return MechaConfIsSecure()"), true, "the same function called from secure code")
end)

C.documented("taint.upvalue-written-by-addon", WIKI .. "#What can be tainted (local variables); elune:OP_GETUPVAL read tainted upvalue", function()
	local get, set = C.secure("local v = 1; return function() local _ = v; return issecure() end, function(n) v = n end")
	C.eq(C.secure("return (...)()", get), true, "before the addon wrote the upvalue")
	set(2)
	C.eq(C.secure("return (...)()", get), false, "after the addon wrote the upvalue")
end)

C.documented("taint.local-holding-tainted-value", WIKI .. "#What can be tainted (local variables)", function()
	MechaConfGlobal = 1
	-- The barrier returns execution to secure, the value itself stays tainted.
	local before, after = C.secure([[
		local value
		securecallfunction(function() value = MechaConfGlobal end)
		local before = issecure()
		local copy = value
		return before, issecure()
	]])
	C.eq(before, true, "after the barrier")
	C.eq(after, false, "after reading the tainted local")
end)

C.inferred("taint.loadstring-by-addon", WIKI .. "#What can be tainted", function()
	local f = assert(loadstring("return issecure()"))
	C.eq(C.secure("return (...)()", f), false, "chunk compiled by an addon")
end)

C.documented("taint.forceinsecure", "wiki:API forceinsecure", function()
	local before, after = C.secure("local before = issecure(); forceinsecure(); return before, issecure()")
	C.eq(before, true, "before")
	C.eq(after, false, "after")
end)

C.documented("securecall.caller-stays-secure", "wiki:API securecall#Details", function()
	function MechaConfAddonFunc(a, b)
		return a + b, issecure()
	end
	local sum, inside, after = C.secure("local s, i = securecall('MechaConfAddonFunc', 2, 3); return s, i, issecure()")
	C.eq(sum, 5, "return value")
	C.eq(inside, false, "inside the addon function")
	C.eq(after, true, "after securecall")
end)

C.documented("securecallfunction.caller-stays-secure", "wiki:API securecallfunction#Details; wiki:Patch 12.2.0/API changes (bug fix 2026-12-03)", function()
	local after = C.secure("securecallfunction(...); return issecure()", function() end)
	C.eq(after, true, "after securecallfunction")
end)

C.documented("securecall.error-goes-to-handler", "wiki:API securecall#Details", function()
	local count
	local errors = Mecha.CaptureErrors(function()
		count = select("#", securecall(error, "mecha-expected"))
	end)
	C.eq(#errors, 1, "errors sent to the handler")
	C.eq(count, 0, "number of returns")
end)

C.documented("securecallfunction.no-name-lookup", "wiki:API securecallfunction#Details", function()
	local called = false
	function MechaConfNamed()
		called = true
	end
	Mecha.CaptureErrors(function()
		pcall(securecallfunction, "MechaConfNamed")
	end)
	C.eq(called, false, "function resolved from a string")
end)

C.inferred("securecall.does-not-clean-addon-caller", "elune:liblua/lauxlib.c luaL_securecall; wiki:API secureexecuterange#Details (same primitive)", function()
	C.secure("function MechaConfIsSecure() return issecure() end")
	C.eq(securecall(MechaConfIsSecure), false, "secure function reached through securecall")
end)

C.inferred("securecallfunction.does-not-clean-addon-caller", "elune:liblua/lauxlib.c luaL_securecall; wiki:API secureexecuterange#Details (same primitive)", function()
	C.secure("function MechaConfIsSecure() return issecure() end")
	C.eq(securecallfunction(MechaConfIsSecure), false, "secure function reached through securecallfunction")
end)

C.inferred("coroutine.inherits-taint", "elune:liblua/lstate.c luaE_newthread copies the creator's taint", function()
	C.secure("function MechaConfIsSecure() return issecure() end")
	local _, secure = coroutine.resume(coroutine.create(MechaConfIsSecure))
	C.eq(secure, false, "secure function inside an addon coroutine")
end)

C.documented("secureexecuterange.initially-insecure", "wiki:API secureexecuterange#Details", function()
	local seen
	C.secure("function MechaConfRange(_, _, out) out.secure = issecure() end")
	local out = {}
	secureexecuterange({ 1 }, MechaConfRange, out)
	seen = out.secure
	C.eq(seen, false, "callback execution when the caller is tainted")
end)

C.documented("secureexecuterange.pairs-are-isolated", "wiki:API secureexecuterange#Details", function()
	local t = C.secure("return { 1, 2, 3 }")
	t[2] = 20
	local first, second, third, after = C.secure([[
		local seen = {}
		secureexecuterange(..., function(k, v) local s = issecure(); securecallfunction(rawset, seen, k, s) end)
		return seen[1], seen[2], seen[3], issecure()
	]], t)
	C.eq(first, true, "first pair")
	C.eq(second, false, "pair inserted by the addon")
	C.eq(third, true, "pair after the tainted one")
end)

C.documented("secureexecuterange.errors-do-not-stop", "wiki:API secureexecuterange#Details", function()
	local seen = {}
	Mecha.CaptureErrors(function()
		secureexecuterange({ "a", "b", "c" }, function(key, value, extra)
			seen[#seen + 1] = value .. extra
			if key == 2 then
				error("mecha-expected")
			end
		end, "!")
	end)
	C.eq(table.concat(seen, ","), "a!,b!,c!", "pairs visited")
end)

C.documented("hooksecurefunc.original-stays-secure", "wiki:API hooksecurefunc; " .. WIKI .. "#Securely post-hooking", function()
	C.secure("function MechaConfHookMe(a, b) MechaConfOriginalSecure = issecure(); return a + b, 'kept' end")
	local args, hookSecure
	hooksecurefunc("MechaConfHookMe", function(...)
		args = { ... }
		hookSecure = issecure()
		return "discarded"
	end)
	C.eq(issecurevariable("MechaConfHookMe"), true, "hooked global")
	local sum, second, after = C.secure("local a, b = MechaConfHookMe(2, 3); return a, b, issecure()")
	C.eq(sum, 5, "first return of the original")
	C.eq(second, "kept", "second return of the original")
	C.eq(after, true, "caller after the hooked call")
	C.eq(MechaConfOriginalSecure, true, "inside the original")
	C.eq(hookSecure, false, "inside the hook")
	C.eq(args[1] == 2 and args[2] == 3 and #args == 2, true, "hook arguments")
end)

C.documented("hooksecurefunc.table-method-and-stacking", "wiki:API hooksecurefunc#Details", function()
	local obj = C.secure("return { Run = function(self, x) return x end }")
	local calls = {}
	hooksecurefunc(obj, "Run", function(_, x) calls[#calls + 1] = "a" .. x end)
	hooksecurefunc(obj, "Run", function(_, x) calls[#calls + 1] = "b" .. x end)
	C.eq(C.secure("local o = ...; local r = o:Run(7); return r, issecure()", obj), 7, "return value")
	C.eq(table.concat(calls, ","), "a7,b7", "hooks called")
	C.eq(issecurevariable(obj, "Run"), true, "hooked field")
end)

C.documented("hooksecurefunc.unhookable-names", "wiki:API hooksecurefunc#Restrictions", function()
	-- Hooked in a private table: a wrongly accepted hook on the global would break the whole client.
	local hookable = {}
	for _, name in ipairs({ "getfenv", "getmetatable", "hooksecurefunc", "ipairs", "issecurevariable", "next", "pairs",
		"pcall", "pcallwithenv", "rawget", "rawset", "scrub", "securecall", "securecallfunction", "secureexecuterange",
		"select", "setfenv", "setmetatable", "type", "unpack", "wipe", "xpcall" }) do
		if _G[name] and pcall(hooksecurefunc, { [name] = _G[name] }, name, function() end) then
			hookable[#hookable + 1] = name
		end
	end
	C.eq(table.concat(hookable, ","), "", "names that accepted a hook")
end)

C.documented("hooksecurefunc.setfenv-errors-afterwards", "wiki:API hooksecurefunc#Details", function()
	C.secure("function MechaConfFenv() end")
	hooksecurefunc("MechaConfFenv", function() end)
	C.raises(function() setfenv(MechaConfFenv, {}) end, "setfenv on a hooked function")
end)

C.documented("hookscript.original-stays-secure", WIKI .. "#Securely post-hooking", function()
	local frame = C.secure([[
		local f = CreateFrame("Frame"); f:Hide()
		f:SetScript("OnShow", function(self) self.original = issecure() end)
		return f
	]])
	local hookSecure
	frame:HookScript("OnShow", function() hookSecure = issecure() end)
	local after = C.secure("local f = ...; f:Show(); return issecure()", frame)
	C.eq(frame.original, true, "inside the original script")
	C.eq(hookSecure, false, "inside the hook")
	C.eq(after, true, "caller of Show")
end)

C.documented("script.addon-handler-is-tainted", WIKI .. "#What can be tainted (function closures)", function()
	local frame = C.secure("local f = CreateFrame('Frame'); f:Hide(); return f")
	local inside
	frame:SetScript("OnShow", function() inside = issecure() end)
	local after = C.secure("local f = ...; f:Show(); return issecure()", frame)
	C.eq(inside, false, "addon handler run by a secure Show")
	C.eq(after, true, "caller of Show")
end)

C.inferred("event.handlers-are-isolated", WIKI .. "#Taint (execution starts secure)", function()
	local seen = {}
	local mine = CreateFrame("Frame")
	mine:RegisterEvent("PLAYER_FLAGS_CHANGED")
	mine:SetScript("OnEvent", function() seen.addon = issecure() end)
	local theirs = C.secure([[
		local f = CreateFrame("Frame"); f:RegisterEvent("PLAYER_FLAGS_CHANGED")
		f:SetScript("OnEvent", function(self) self.secure = issecure() end)
		return f
	]])
	C.secure("A_Admin.FireEvent('PLAYER_FLAGS_CHANGED', 'player')")
	mine:UnregisterAllEvents()
	C.eq(seen.addon, false, "addon handler")
	C.eq(theirs.secure, true, "Blizzard handler running after it")
end)

C.inferred("timer.callback-keeps-owner", WIKI .. "#What can be tainted (function closures)", function()
	local mine
	C_Timer.After(0, function() mine = issecure() end)
	local box = C.secure("local b = {}; C_Timer.After(0, function() b.secure = issecure() end); return b")
	Mecha.AdvanceTime(0.1)
	C.eq(mine, false, "addon timer")
	C.eq(box.secure, true, "Blizzard timer")
end)

C.documented("secureget.barrier", "doc:FrameScriptDocumentation.lua secureget", function()
	local t = { field = 5 }
	local value, after = C.secure("local v = secureget(..., 'field'); return v, issecure()", t)
	C.eq(value, 5, "value")
	C.eq(after, true, "after secureget")
end)

C.documented("securecallmethod.barrier", "doc:FrameScriptDocumentation.lua securecallmethod", function()
	local object = { factor = 3 }
	function object:Times(n)
		return self.factor * n
	end
	local value, after = C.secure("local v = securecallmethod(..., 'Times', 4); return v, issecure()", object)
	C.eq(value, 12, "return value")
	C.eq(after, true, "after securecallmethod")
end)

C.documented("securecallmethod.raw-lookup", "doc:FrameScriptDocumentation.lua securecallmethod", function()
	local called = false
	local object = setmetatable({}, { __index = { Inherited = function() called = true end } })
	Mecha.CaptureErrors(function() pcall(securecallmethod, object, "Inherited") end)
	C.eq(called, false, "method found through a metatable")
end)

C.documented("securecopy.copies-take-current-taint", "doc:FrameScriptDocumentation.lua securecopy", function()
	local original = { a = { b = 1 } }
	original.self = original
	local copy = C.secure("return (securecopy(...))", original)
	C.eq(copy ~= original and copy.a ~= original.a, true, "deep copy")
	C.eq(copy.self == copy, true, "recursive reference")
	C.eq(issecurevariable(copy, "a"), true, "field copied by secure code")
	local mine = securecopy({ a = 1 })
	C.eq(issecurevariable(mine, "a"), false, "field copied by addon code")
end)

C.documented("securecopy.rejects-script-objects", "doc:FrameScriptDocumentation.lua SecureCopyOptions", function()
	C.raises(function() securecopy({ UIParent }) end, "copying a script object")
	local copy = C.allowed(function() return securecopy({ UIParent }, { permitScriptObjects = true }) end, "permitScriptObjects")
	C.eq(copy[1] == UIParent, true, "preserved reference")
end)

C.documented("securedelegate.runs-secure", "doc:FrameScriptDocumentation.lua CreateSecureDelegate", function()
	C.secure("MechaConfDelegate = CreateSecureDelegate(function(x) return x * 2, issecure() end)")
	local value, inside = MechaConfDelegate(21)
	C.eq(value, 42, "return value")
	C.eq(inside, true, "inside the delegate")
	C.eq(issecure(), false, "addon caller afterwards")
end)

C.inferred("securedelegate.not-for-addons", "doc:FrameScriptDocumentation.lua CreateSecureDelegate HasRestrictions", function()
	local ok, delegate = pcall(CreateSecureDelegate, function() return issecure() end)
	if ok and delegate then
		C.eq(delegate(), false, "delegate created by an addon runs its function")
	end
end)

C.documented("sethookable.framescript-functions", "doc:FrameScriptDocumentation.lua issecretvalue SecureHooksAllowed = false", function()
	local ok = pcall(hooksecurefunc, { issecretvalue = issecretvalue }, "issecretvalue", function() end)
	C.eq(ok, false, "hooking issecretvalue succeeded")
end)

C.done()
