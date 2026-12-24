-- opts.releaseTime: seconds until automatic release
I.scenario {
	name = "dead",
	description = "The player died in the open world and has not released. The death dialog is up.",
	gaps = { "capabilities", "healthSecret", "ghost" },
	apply = function(opts, state)
		state.setParty(0)
		state.enterCombat()
		state.die(opts)
	end,
}
