-- opts.size (2, 3 or 5; default 3), opts.combat (default true)
I.scenario {
	name = "pvp-arena",
	description = "Arena match in progress against visible opponents. PvP match, map, chat and combat restrictions.",
	restrictions = { "PvPMatch", "Map", "Chat", "Combat" },
	adjust = function(expected, opts)
		if opts.combat == false then
			expected.Combat = nil
		end
	end,
	gaps = {
		"chatLockdown", "capabilities", "healthSecret", "powerSecret", "cooldownsSecret", "regenOrder", "arenaHealth", "arenaMap", "enemies",
		"enemyCasts", "loadingScreen", "inferredOrder",
	},
	apply = function(opts, state)
		local size = opts.size or 3
		state.setParty(size - 1)
		state.enterInstance({ name = "Mecha Test Arena", type = "arena", difficulty = 0, maxPlayers = size })
		state.startArena({ size = size })
		if opts.combat ~= false then
			state.enterCombat()
		end
	end,
}
