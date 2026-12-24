I.scenario {
	name = "vehicle",
	description = "Driving a single-seat vehicle that shows the vehicle UI, out of combat.",
	gaps = { "capabilities", "vehicleBar", "vehicleUnit", "healthSecret" },
	apply = function(_, state)
		state.setParty(0)
		state.enterVehicle()
	end,
}
