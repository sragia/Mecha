-- opts.size (players, 2 to 40, default 20), difficulty (default 15, heroic, for 10 to 30 players; 16 is mythic, for 20), id, name (encounter), health, maxHealth, enemies (besides the boss, default 3)
I.scenario {
	name = "raid-boss",
	description = "Fighting a raid boss with 20 players. Combat, encounter, map and chat restrictions, as for a Mythic+ boss (assumed); pass size = 30 for a larger raid.",
	restrictions = { "Combat", "Encounter", "Map", "Chat" },
	gaps = {
		"chatLockdown", "capabilities", "healthSecret", "powerSecret", "targetHealthMaxSecret", "identitySecret", "cooldownsSecret", "regenOrder",
		"bossUnits", "raidMembers", "enemies", "loadingScreen", "inferredOrder", "assumedRaidBoss",
	},
	apply = function(opts, state)
		state.setRaid(opts.size or 20)
		local difficulty = opts.difficulty or 15
		state.enterInstance({ name = "Mecha Test Raid", type = "raid", difficulty = difficulty, maxPlayers = state.raidLimit(difficulty) })
		state.startEncounter(opts)
		state.addEnemies(opts.enemies or 3)
	end,
}
