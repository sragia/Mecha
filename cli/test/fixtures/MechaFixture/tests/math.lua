local addon, ns = ...

test("tests get the addon's name and private table", function()
	assertEquals("MechaFixture", addon)
	assertEquals(3, ns.Add(1, 2))
end)

test("the addon saw PLAYER_LOGIN", function()
	assertTrue(ns.loggedIn)
	print("logged in")
end)

async_test("timers run in simulated time", function(done)
	C_Timer.After(5, done)
end)
