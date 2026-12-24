-- opts.difficulty (default 2, heroic), opts.combat
I.scenario {
	name = "party-dungeon",
	description = "In a five-player dungeon with a full party, between pulls. Map restriction only; pass combat = true to pull.",
	restrictions = { "Map" },
	adjust = function(expected, opts)
		expected.Combat = opts.combat and true or nil
	end,
	gaps = { "capabilities", "healthSecret", "powerSecret", "identitySecret", "loadingScreen", "enemies", "inferredOrder" },
	apply = function(opts, state)
		state.setParty(4)
		state.enterInstance({ name = "Mecha Test Dungeon", type = "party", difficulty = opts.difficulty or 2, maxPlayers = 5 })
		if opts.combat then
			A_Admin.SetTarget("Mecha Dungeon Trash", 91, 1, true)
			state.enterCombat()
		end
	end,
}
