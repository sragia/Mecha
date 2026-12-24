-- The clock: when does GetTime() move while the interface loads, in the first frames and within one frame?
local _, probe = ...
local ask = probe.ask

-- Per moment: GetTime() and GetTimePreciseSec() since this file was loaded, for an update also what OnUpdate gets.
local start, precise = GetTime(), GetTimePreciseSec()
local login, frame, updates = {}, CreateFrame("Frame"), 0
local function note(what, elapsed)
	if #login < 80 then login[#login + 1] = ("%s %.3f %.3f%s"):format(what, GetTime() - start, GetTimePreciseSec() - precise, elapsed and (" %.9g"):format(elapsed) or "") end
end
note("file")
C_Timer.After(0, function() note("timer") end)
for _, event in ipairs({ "ADDON_LOADED", "VARIABLES_LOADED", "SPELLS_CHANGED", "PLAYER_LOGIN", "PLAYER_ENTERING_WORLD", "EDIT_MODE_LAYOUTS_UPDATED", "UI_SCALE_CHANGED", "FIRST_FRAME_RENDERED",
	"LOADING_SCREEN_DISABLED" }) do frame:RegisterEvent(event) end
frame:SetScript("OnEvent", function(_, event) note(event) end)
frame:SetScript("OnUpdate", function(self, elapsed)
	updates = updates + 1
	note("update", elapsed)
	if updates == 12 then self:SetScript("OnUpdate", nil); self:UnregisterAllEvents() end
end)

local function clock()
	ask("clock.login", function() return table.concat(login, "; ") end)
	-- Busy for 30 ms: the same time as before? Then the fractions: of a millisecond, and of the server's second.
	ask("clock.within-a-frame", function()
		local now, exact, begin = GetTime(), GetTimePreciseSec(), debugprofilestop()
		for _ = 1, 5e6 do if debugprofilestop() - begin > 30 then break end end
		return GetTime() == now, ("%.4f"):format(GetTimePreciseSec() - exact), ("%.4f"):format(GetTimePreciseSec() - GetTime()), ("%.3f"):format(now * 1000 % 1), GetServerTime() % 1, GetServerTime() - time()
	end)
	-- Ten frames: what OnUpdate gets, and how far GetTime() moved.
	local resume, updater, last, list = probe.remember(), CreateFrame("Frame"), GetTime(), {}
	updater:SetScript("OnUpdate", function(self, elapsed)
		list[#list + 1] = ("%.9g %.9g"):format(elapsed, GetTime() - last)
		last = GetTime()
		if #list < 10 then return end
		self:SetScript("OnUpdate", nil)
		resume()
		ask("clock.elapsed", function() return table.concat(list, "; ") end)
	end)
end
probe.once.clock = clock
