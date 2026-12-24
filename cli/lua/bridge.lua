-- The "!Mecha" addon: loads before the addon under test and reports what the engine only shows in
-- game, which is blocked actions (also those during loading), print output,
-- combat, the size of the screen, and the beginning and end of a login.
emit({ t = "loading" })
local f = CreateFrame("Frame")
for _, event in ipairs({
	"ADDON_ACTION_BLOCKED",
	"ADDON_ACTION_FORBIDDEN",
	"MACRO_ACTION_BLOCKED",
	"MACRO_ACTION_FORBIDDEN",
}) do
	pcall(f.RegisterEvent, f, event)
end
f:RegisterEvent("PLAYER_ENTERING_WORLD")
f:RegisterEvent("PLAYER_REGEN_DISABLED")
f:RegisterEvent("PLAYER_REGEN_ENABLED")
f:RegisterEvent("DISPLAY_SIZE_CHANGED")
f:SetScript("OnEvent", function(_, event, a, b)
	if event == "PLAYER_ENTERING_WORLD" then
		-- A frame later, when the other addons have handled it too.
		C_Timer.After(0, function() emit({ t = "world" }) end)
		return
	elseif event == "PLAYER_REGEN_DISABLED" or event == "PLAYER_REGEN_ENABLED" then
		emit({ t = "combat", on = event == "PLAYER_REGEN_DISABLED" })
		return
	elseif event == "DISPLAY_SIZE_CHANGED" then
		local width, height = GetPhysicalScreenSize()
		emit({ t = "screen", width = width, height = height })
		return
	end
	local macro = event:sub(1, 5) == "MACRO"
	emit({
		t = "blocked",
		event = event,
		addon = not macro and a or nil,
		action = macro and a or b,
		stack = debugstack and debugstack(1) or "",
	})
end)

local prints = 0
hooksecurefunc("print", function(...)
	prints = prints + 1
	if prints > 1000 then
		return
	end
	local parts = {}
	for i = 1, select("#", ...) do
		parts[i] = text((select(i, ...)))
	end
	emit({ t = "print", text = table.concat(parts, " ") })
end)
