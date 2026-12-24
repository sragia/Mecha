I.scenario {
	name = "solo-idle",
	description = "Alone in the open world, out of combat. No restrictions.",
	gaps = { "capabilities", "healthSecret", "powerSecret" },
	apply = function(_, state)
		state.setParty(0)
	end,
}
