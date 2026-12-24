-- opts.health, opts.maxHealth: target health
I.scenario {
	name = "combat",
	description = "Alone in the open world, fighting one enemy. Combat lockdown and combat secrets are on.",
	restrictions = { "Combat" },
	gaps = { "capabilities", "healthSecret", "powerSecret", "targetHealthMaxSecret", "cooldownsSecret", "regenOrder", "enemies", "enemyCasts" },
	apply = function(opts, state)
		state.setParty(0)
		A_Admin.SetTarget("Mecha Training Dummy", 90, 1, true)
		A_Admin.SetTargetHealth(opts.health or 7000000, opts.maxHealth or 10000000)
		state.enterCombat()
	end,
}
