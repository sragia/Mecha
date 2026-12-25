-- What the control window shows about the client. Runs as one step of a chunk from execlua.mjs.
local info = {
	t = "info",
	combat = InCombatLockdown() and true or false,
	uiScale = GetCVarBool("useUiScale") and tonumber(GetCVar("uiScale")) or nil,
	classes = {},
	races = {},
	class = (UnitClass("player")),
	race = (UnitRace("player")),
	scenario = Mecha and Mecha.CurrentScenario() or nil,
	scenarios = Mecha and Mecha.ListScenarios() or {},
}
info.world = {
	players = math.max(GetNumGroupMembers(), 1),
	enemies = Mecha and #Mecha.GetEnemies() or 0,
	moving = IsPlayerMoving() and true or false,
	mounted = IsMounted() and true or false,
	flying = IsFlying() and true or false,
	falling = IsFalling() and true or false,
	swimming = IsSwimming() and true or false,
}
info.width, info.height = GetPhysicalScreenSize()
local current = C_SpecializationInfo.GetSpecialization()
info.spec = current and select(2, C_SpecializationInfo.GetSpecializationInfo(current)) or nil
for class = 1, GetNumClasses() do
	local specs = {}
	for spec = 1, C_SpecializationInfo.GetNumSpecializationsForClassID(class) do
		specs[spec] = select(2, GetSpecializationInfoForClassID(class, spec))
	end
	info.classes[class] = { name = (GetClassInfo(class)), specs = specs }
end
for race = 1, 100 do
	local known = C_CreatureInfo.GetRaceInfo(race)
	if not known or known.raceName == "Unknown" then
		break
	end
	info.races[race] = known.raceName
end
emit(info)
