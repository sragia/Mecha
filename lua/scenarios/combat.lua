-- opts.enemies (default 3); opts.health, opts.maxHealth: target health
I.scenario {
	name = "combat",
	description = "Alone in the open world, fighting three enemies. Combat lockdown and combat secrets are on.",
	restrictions = { "Combat" },
	gaps = { "capabilities", "healthSecret", "powerSecret", "targetHealthMaxSecret", "cooldownsSecret", "regenOrder", "enemies" },
	apply = function(opts, state)
		state.setParty(0)
		state.addEnemies(opts.enemies or 3, true)
		if UnitExists("target") then
			A_Admin.SetWorldUnitHealth("target", opts.health or 7000000, opts.maxHealth or 10000000)
		end
	end,
}
