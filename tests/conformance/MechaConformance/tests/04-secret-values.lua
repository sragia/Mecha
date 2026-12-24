local C = MechaConformance
local RULES = "wiki:Secret Values#Restrictions"
local TABLES = "wiki:Secret Values#Secret tables"
local FS = "doc:FrameScriptDocumentation.lua "
local S = function(...) return Mecha.Secret(...) end

C.documented("secret.issecretvalue", FS .. "secretwrap, issecretvalue", function()
	C.eq(issecretvalue(secretwrap(5)), true, "wrapped")
	C.eq(issecretvalue(5), false, "plain")
	C.eq(issecretvalue(nil), false, "nil")
	local a, b = secretwrap(1, "x")
	C.eq(issecretvalue(a) and issecretvalue(b), true, "several values")
end)

for name, fn in pairs({
	add = function(s) return s + 1 end, sub = function(s) return 1 - s end, mul = function(s) return s * 2 end,
	div = function(s) return s / 2 end, mod = function(s) return s % 2 end, pow = function(s) return s ^ 2 end,
	unm = function(s) return -s end, ["two-secrets"] = function(s) return s + s end,
	lt = function(s) return s < 1 end, le = function(s) return 1 <= s end, gt = function(s) return s > 1 end,
	eq = function(s) return s == 5 end, ne = function(s) return s ~= 5 end, ["eq-secret"] = function(s) return s == S(5) end,
}) do
	C.documented("secret.operator." .. name, RULES, function()
		C.raises(function() return fn(S(5)) end, name)
	end)
end

C.documented("secret.operator.string-compare", RULES, function()
	C.raises(function() return S("a") < "b" end, "string <")
	C.raises(function() return S("a") == "a" end, "string ==")
end)

C.documented("secret.length", RULES, function()
	C.raises(function() return #S("abc") end, "# on a secret string")
	C.raises(function() return #S({}) end, "# on a secret table")
end)

for name, fn in pairs({
	["if"] = function(s) if s then return 1 end end,
	["not"] = function(s) return not s end,
	["and"] = function(s) return s and 1 end,
	["or"] = function(s) return s or 1 end,
	["while"] = function(s) while s do break end end,
}) do
	C.documented("secret.truthiness.boolean-" .. name, RULES, function()
		C.raises(function() fn(S(true)) end, name .. " on a secret true")
		C.raises(function() fn(S(false)) end, name .. " on a secret false")
	end)
end

C.documented("secret.truthiness.other-types", RULES, function()
	for _, value in ipairs({ 0, "", {}, function() end }) do
		local ok = C.allowed(function() if S(value) then return true end return false end, "if on a secret " .. type(value))
		C.eq(ok, true, "truth of a secret " .. type(value))
	end
end)

C.documented("secret.index", RULES, function()
	C.raises(function() return S({ a = 1 }).a end, "reading a field")
	C.raises(function() S({}).a = 1 end, "writing a field")
	C.raises(function() return S("abc"):upper() end, "method on a secret string")
end)

C.documented("secret.call", RULES, function()
	C.raises(function() return S(function() end)() end, "calling a secret function")
end)

C.documented("secret.table-key", RULES, function()
	local t = {}
	C.raises(function() t[S("k")] = 1 end, "storing under a secret key")
	C.raises(function() return { [S("k")] = 1 } end, "secret key in a constructor")
end)

C.inferred("secret.table-lookup-by-secret", RULES .. " (secret values are not allowed as keys)", function()
	C.raises(function() return ({ k = 1 })[S("k")] end, "looking up a secret key")
end)

C.documented("secret.storing-is-allowed", RULES, function()
	local s = S(5)
	local t = { s }
	t.field = s
	local function pass(v) return v end
	C.eq(issecretvalue(t[1]) and issecretvalue(t.field) and issecretvalue(pass(s)), true, "still secret")
end)

C.documented("secret.concat", RULES, function()
	for _, value in ipairs({ C.allowed(function() return "a" .. S("b") end), C.allowed(function() return S(5) .. "a" end) }) do
		assertSecret(value)
		C.eq(C.contains(value, "ab") or C.contains(value, "5a"), true, "content")
	end
end)

C.documented("secret.concat-other-types", RULES, function()
	C.raises(function() return "a" .. S(true) end, "concatenating a secret boolean")
end)

C.documented("secret.concat-library", RULES, function()
	assertSecret(C.allowed(function() return string.concat("a", S("b")) end, "string.concat"), "string.concat")
	assertSecret(C.allowed(function() return string.join(",", "a", S("b")) end, "string.join"), "string.join")
	assertSecret(C.allowed(function() return string.format("%s-%d", S("b"), S(3)) end, "string.format"), "string.format")
	assertSecret(C.allowed(function() return ("%.1f"):format(S(3)) end, "%.1f"), "%.1f")
end)

C.documented("secret.table-concat-refuses", "client:12.2.0.71601-probe1.json lib.table.concat (same in all five files)", function()
	local ok, message = pcall(table.concat, { "a", S("b") }, ",")
	C.eq(ok, false, "table.concat with a secret in the table")
	C.eq(C.contains(message, "invalid value (secret) at index 2 in table for 'concat'"), true, "the error text")
end)

-- A secret string is not read as a number, even when it holds one.
C.documented("secret.numeric-string-tonumber", "client:12.2.0.71601-probe5.json numeric-string.tonumber", function()
	local number = C.allowed(function() return tonumber(S("12")) end, "tonumber")
	assertNotSecret(number, "tonumber")
	C.eq(number, nil, "tonumber")
end)

C.documented("secret.numeric-string-format", "client:12.2.0.71601-probe5.json numeric-string.format", function()
	local text = C.allowed(function() return string.format("%d", S("12")) end, "string.format")
	assertNotSecret(text, "string.format")
	C.eq(text, "0", "string.format")
end)

C.documented("secret.numeric-string-floor", "client:12.2.0.71601-probe5.json numeric-string.floor", function()
	local ok, message = pcall(function() return math.floor(S("12")) end)
	C.eq(ok, false, "math.floor")
	C.eq(message:find("bad argument #1 to 'floor' (number expected, got secret)", 1, true) ~= nil, true, "the error text: " .. message)
end)

C.documented("secret.numeric-string-add", "client:12.2.0.71601-probe5.json numeric-string.add", function()
	local text = S("12")
	local ok, message = pcall(function() return text + 1 end)
	C.eq(ok, false, "adding to it")
	C.eq(message:find("attempt to perform arithmetic on upvalue 'text' (a secret string value", 1, true) ~= nil, true, "the error text: " .. message)
end)

C.documented("secret.format-content", RULES, function()
	local text = string.format("%s-%d", S("b"), S(3))
	C.eq(C.contains(text, "b-3"), true, "formatted text")
end)

C.documented("secret.format-invalid", "client:12.2.0.71601-probe1.json lib.string.format.bad and public-bad", function()
	C.eq(string.format("%d", "x"), "0", "a public string for %d")
	local text = string.format("%d", S("abc"))
	assertNotSecret(text, "a secret string for %d")
	C.eq(text, "0", "a secret string for %d")
end)

C.documented("secret.type", RULES, function()
	for _, value in ipairs({ 5, "x", true, {}, function() end }) do
		local kind = type(S(value))
		C.eq(kind, type(value), "type()")
	end
end)

C.documented("secret.nil-is-secret", "client:12.2.0.71601-probe1.json wrap.nil", function()
	local wrapped = secretwrap(nil)
	assertTrue(issecretvalue(wrapped), "issecretvalue(secretwrap(nil))")
	C.eq(type(wrapped), "nil", "type")
end)

C.inferred("secret.nil-is-false", RULES .. " (the type is not secret; nil evaluates as false)", function()
	C.eq(C.allowed(function() return secretwrap(nil) and true or false end), false, "truth of a wrapped nil")
end)

C.inferred("secret.tostring", RULES .. " (an API must be marked as accepting secrets)", function()
	-- Either answer keeps the value hidden; a public string would leak it.
	local ok, text = pcall(tostring, S(5))
	if ok then
		assertSecret(text, "tostring")
	end
end)

for name, fn in pairs({
	["math.floor"] = function(s) return math.floor(s) end, ["math.max"] = function(s) return math.max(s, 1) end,
	["tonumber"] = function(s) return tonumber(s) end, ["string.len"] = function() return string.len(S("abc")) end,
	["string.sub"] = function() return string.sub(S("abc"), 1, 1) end, ["string.find"] = function() return string.find(S("abc"), "a") end,
	["string.byte"] = function() return string.byte(S("abc")) end, ["bit.band"] = function(s) return bit.band(s, 1) end,
	["rawequal"] = function(s) return rawequal(s, 5) end,
}) do
	C.inferred("secret.c-function." .. name, RULES .. " (C functions must be marked as accepting secrets)", function()
		local ok, result = pcall(fn, S(5))
		if ok then
			assertSecret(result, name .. " accepted a secret and returned a public value")
		end
	end)
end

C.documented("secret.unmarked-api-rejects", "doc:SecretPredicateAPIDocumentation.lua C_Secrets.GetPowerTypeSecrecy SecretArguments AllowedWhenUntainted; wiki:Secret Values#Secret arguments", function()
	C.raises(function() C_Secrets.GetPowerTypeSecrecy(S(0)) end, "a secret argument from tainted code")
	C.secure("C_Secrets.GetPowerTypeSecrecy(secretwrap(0))")
end)

for name, row in pairs({
	arithmetic = { "return secretwrap(5) + 1", 6 }, comparison = { "return secretwrap(5) < 6", true },
	equality = { "return secretwrap(5) == 5", true }, length = { "return #secretwrap('abc')", 3 },
	["table-key"] = { "return ({ k = 1 })[secretwrap('k')]", 1 }, ["boolean-test"] = { "return not secretwrap(false)", true },
	concat = { "return secretwrap('a') .. 'b'", "ab" }, call = { "return secretwrap(function() return 7 end)()", 7 },
	index = { "return secretwrap({ a = 3 }).a", 3 }, method = { "return secretwrap('a'):upper()", "A" },
}) do
	C.documented("secret.secure-code." .. name, "wiki:Secret Values#Secret values (effectively regular values for untainted execution)", function()
		C.eq(C.contains(C.allowed(function() return C.secure(row[1]) end, name), row[2]), true, "result")
	end)
end

C.documented("secret.unwrap-refused", FS .. "secretunwrap HasRestrictions", function()
	local ok, value = pcall(secretunwrap, S(5))
	if ok and value ~= nil then
		assertSecret(value, "secretunwrap called by an addon")
	end
	C.eq(C.contains(S(5), 5), true, "secure caller")
end)

C.documented("secret.scrub", FS .. "scrubsecretvalues", function()
	local a, b, c = scrubsecretvalues(1, S(2), "x")
	C.eq(a, 1, "public value")
	C.eq(b, nil, "secret value")
	C.eq(c, "x", "public string")
	C.eq(select("#", scrubsecretvalues(1, S(2), "x")), 3, "count")
end)

C.documented("secret.scrub-legacy", FS .. "scrub", function()
	local a, b, c, d = scrub(1, S(2), {}, "x")
	C.eq(a, 1, "number")
	C.eq(b, nil, "secret")
	C.eq(c, nil, "table")
	C.eq(d, "x", "string")
end)

C.documented("secret.hasanysecretvalues", FS .. "hasanysecretvalues", function()
	C.eq(hasanysecretvalues(1, S(2)), true, "one secret")
	C.eq(hasanysecretvalues(1, "x"), false, "none")
end)

C.documented("secret.mapvalues", FS .. "mapvalues", function()
	local a, b = mapvalues(function(v) return issecretvalue(v) and "hidden" or v end, 1, S(2))
	C.eq(a, 1, "public value")
	C.eq(b, "hidden", "secret value")
end)

C.documented("secret.canaccess", FS .. "canaccessvalue, canaccessallvalues, canaccesssecrets", function()
	C.eq(canaccessvalue(S(5)), false, "secret, tainted caller")
	C.eq(canaccessvalue(5), true, "public, tainted caller")
	C.eq(canaccessallvalues(1, S(5)), false, "one secret, tainted caller")
	C.eq(canaccesssecrets(), false, "canaccesssecrets, tainted caller")
	local value, secrets = C.secure("return canaccessvalue(...), canaccesssecrets()", S(5))
	C.eq(value, true, "secret, secure caller")
	C.eq(secrets, true, "canaccesssecrets, secure caller")
end)

C.documented("secret.dropsecretaccess", FS .. "dropsecretaccess", function()
	local before, after, secure = C.secure([[
		local before = canaccesssecrets()
		dropsecretaccess()
		return before, canaccesssecrets(), issecure()
	]])
	C.eq(before, true, "before")
	C.eq(after, false, "after")
	C.eq(secure, true, "execution stays secure")
end)

C.documented("secret.table-with-secret-key", TABLES, function()
	local t = C.secure("local t = { a = 1 }; t[secretwrap('k')] = 1; return t")
	C.eq(issecrettable(t), true, "issecrettable")
	C.eq(canaccesstable(t), false, "canaccesstable")
	C.raises(function() return t.a end, "index")
	C.raises(function() t.a = 1 end, "assign")
	C.raises(function() return #t end, "length")
	C.raises(function() for _ in pairs(t) do end end, "pairs")
	C.raises(function() return next(t) end, "next")
end)

C.documented("secret.table-access-yields-secrets", TABLES, function()
	local secret = C.secure("local t = { a = 1 }; t[secretwrap('k')] = 1; return issecretvalue(t.a)")
	C.eq(secret, true, "value read by secure code from a table with secret keys")
end)

C.documented("secret.table-ordinary", FS .. "issecrettable, canaccesstable", function()
	C.eq(issecrettable({}), false, "issecrettable of a plain table")
	C.eq(canaccesstable({}), true, "canaccesstable of a plain table")
	C.eq(issecrettable({ S(5) }), false, "issecrettable of a table holding a secret value")
	C.eq(canaccesstable(S({})), false, "canaccesstable of a secret table value")
end)

C.documented("secret.settablesecurity", FS .. "settablesecurity TableSecurityOption", function()
	local t = C.secure("local t = { a = 1 }; settablesecurity(t, Enum.TableSecurityOption.DisallowTaintedAccess); return t")
	C.eq(canaccesstable(t), false, "DisallowTaintedAccess: canaccesstable")
	C.raises(function() return t.a end, "DisallowTaintedAccess: index")
	t = C.secure("local t = { a = 1 }; settablesecurity(t, Enum.TableSecurityOption.SecretWrapContents); return t")
	assertSecret(C.allowed(function() return t.a end), "SecretWrapContents: index")
	local ok = C.secure([[
		local t = {}; settablesecurity(t, Enum.TableSecurityOption.DisallowSecretKeys)
		return (pcall(function() t[secretwrap("k")] = 1 end))
	]])
	C.eq(ok, false, "DisallowSecretKeys: storing a secret key succeeded")
end)

C.done()
