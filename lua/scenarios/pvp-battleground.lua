-- opts.size (players of a team, default 10), opts.enemies (players of the other team near the player, default 4), opts.combat (default true)
I.scenario {
	name = "pvp-battleground",
	description = "Fighting four enemy players in a battleground, in a raid group of ten. PvP match, map, chat and combat restrictions, as in an arena.",
	restrictions = { "PvPMatch", "Map", "Chat", "Combat" },
	adjust = function(expected, opts)
		if opts.combat == false then
			expected.Combat = nil
		end
	end,
	gaps = {
		"chatLockdown", "capabilities", "healthSecret", "powerSecret", "cooldownsSecret", "regenOrder", "pvpMap", "raidMembers", "enemies",
		"loadingScreen", "inferredOrder", "battlegroundScore",
	},
	apply = function(opts, state)
		local size = opts.size or 10
		state.setRaid(size)
		state.enterInstance({ name = "Mecha Test Battleground", type = "pvp", difficulty = 0, maxPlayers = size })
		state.startMatch({ size = opts.enemies or 4, battleground = true })
		if opts.combat ~= false then
			state.enterCombat()
		end
	end,
}
