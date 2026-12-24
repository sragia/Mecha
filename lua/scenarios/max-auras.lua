-- opts.buffs (default 40), opts.debuffs (default 40), opts.combat (auras become secret)
local DISPEL = { "Magic", "Curse", "Disease", "Poison", "Bleed" }
I.scenario {
	name = "max-auras",
	description = "The player has 40 buffs and 40 debuffs with mixed durations and stacks. Pass combat = true to make them secret.",
	adjust = function(expected, opts)
		expected.Combat = opts.combat and true or nil
	end,
	gaps = { "capabilities", "auraSpells", "healthSecret" },
	apply = function(opts, state)
		state.setParty(0)
		for i = 1, opts.buffs or 40 do
			state.addAura("HELPFUL", 9100000 + i, "Mecha Buff " .. i, i % 4 == 0 and 0 or i * 15, i % 5)
		end
		for i = 1, opts.debuffs or 40 do
			state.addAura("HARMFUL", 9200000 + i, "Mecha Debuff " .. i, i % 4 == 0 and 0 or i * 10, i % 5, DISPEL[i % 6])
		end
		if opts.combat then
			state.enterCombat()
		end
	end,
}
