-- opts.level, affixes, deaths, elapsed, forces, timeLimit; opts.combat, or opts.boss for a boss fight
I.scenario {
	name = "mythic-plus",
	description = "Active keystone run with a running timer. Challenge mode, map and chat restrictions; pass combat = true to pull, boss = true for a boss fight.",
	restrictions = { "ChallengeMode", "Map", "Chat" },
	adjust = function(expected, opts)
		expected.Combat = (opts.combat or opts.boss) and true or nil
		expected.Encounter = opts.boss and true or nil
	end,
	gaps = { "chatLockdown", "capabilities", "healthSecret", "powerSecret", "identitySecret", "cooldownsSecret", "loadingScreen", "enemies", "inferredOrder" },
	apply = function(opts, state)
		state.setParty(4)
		state.enterInstance({ name = "Mecha Test Dungeon", type = "party", difficulty = 8, maxPlayers = 5 })
		state.startKeystone(opts)
		if opts.boss then
			state.startEncounter(type(opts.boss) == "table" and opts.boss or nil)
		elseif opts.combat then
			A_Admin.SetTarget("Mecha Dungeon Trash", 91, 1, true)
			state.enterCombat()
		end
	end,
}
