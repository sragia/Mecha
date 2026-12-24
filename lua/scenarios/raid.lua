-- opts.size (players, 2 to 40, default 30), opts.difficulty (default 15, heroic), opts.combat
I.scenario {
	name = "raid",
	description = "In a raid instance with 30 players, between bosses. Map restriction only, as in a dungeon (assumed); pass combat = true to pull trash, size = 10 for a smaller raid.",
	restrictions = { "Map" },
	adjust = function(expected, opts)
		expected.Combat = opts.combat and true or nil
	end,
	gaps = { "capabilities", "healthSecret", "powerSecret", "identitySecret", "raidMembers", "loadingScreen", "enemies", "inferredOrder", "assumedRaid" },
	apply = function(opts, state)
		local difficulty = opts.difficulty or 15
		state.setRaid(opts.size or 30)
		state.enterInstance({ name = "Mecha Test Raid", type = "raid", difficulty = difficulty, maxPlayers = state.raidLimit(difficulty) })
		if opts.combat then
			A_Admin.SetTarget("Mecha Raid Trash", 92, 1, true)
			state.enterCombat()
		end
	end,
}
