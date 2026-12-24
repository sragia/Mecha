local _, ns = ...

test("assertion", function()
	print("before the assertion")
	assertEquals(1, 2)
end)

test("error in addon code", function()
	ns.Outer()
end)

test("error in a handler", function()
	local frame = CreateFrame("Frame")
	frame:SetScript("OnShow", function() ns.Outer() end)
	frame:Hide()
	frame:Show()
end)

test("forbidden action", function()
	ns.Forbidden()
end)

async_test("never done", function() end)

async_test("fails later", function(done)
	C_Timer.After(1, function() done(function() assertTrue(false) end) end)
end)
