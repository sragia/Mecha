-- Cooldowns, circles and duration objects. Asked once, by /mechaprobe.
-- Some answers come up to three seconds later. What must be shown sits in the corner, too faint to notice.
local _, probe = ...
local ask, holder = probe.ask, probe.holder

local function cooldowns()
	local resume, corner = probe.remember(), CreateFrame("Frame", nil, UIParent)
	corner:SetSize(1, 1); corner:SetPoint("BOTTOMLEFT"); corner:SetAlpha(0.01)
	-- A list that keeps its holes: nil is an answer too.
	local function list() return { n = 0, add = function(self, ...) for i = 1, select("#", ...) do self.n = self.n + 1; self[self.n] = (select(i, ...)) end end } end
	local function all(l) return unpack(l, 1, l.n) end
	local function cooldown(template, size, parent)
		local cd = CreateFrame("Cooldown", nil, parent or corner, template)
		cd:SetSize(size or 36, size or 36); cd:SetPoint("CENTER", UIParent)
		return cd
	end
	local TEMPLATE = "CooldownFrameTemplate"
	local function numbers(cd)
		for i = 1, cd:GetNumRegions() do local region = select(i, cd:GetRegions()); if region:GetObjectType() == "FontString" then return region end end
	end

	-- What the numbers say for a time that is left. Read a moment later, with the time that is left by then.
	local LEFT = { 0.6, 1.7, 8.4, 8.9, 10.3, 59.3, 59.9, 60.4, 61.4, 89.4, 90.4, 91.4, 119.4, 119.9, 120.4, 121.4, 150.4, 1799.4, 3599.4, 3600.4, 3601.4, 5400.4, 5401.4, 86399.4, 86401.4, 129601.4 }
	local modes = {
		plain = function() end,
		aura = function(cd) cd:SetUseAuraDisplayTime(true) end,
		["decimals-20"] = function(cd) cd:SetCountdownMillisecondsThreshold(20) end,
		["decimals-100"] = function(cd) cd:SetCountdownMillisecondsThreshold(100) end,
		["aura-decimals"] = function(cd) cd:SetUseAuraDisplayTime(true); cd:SetCountdownMillisecondsThreshold(20) end,
		["short-0"] = function(cd) cd:SetCountdownAbbrevThreshold(0) end,
		["short-59"] = function(cd) cd:SetCountdownAbbrevThreshold(59) end,
		["short-60"] = function(cd) cd:SetCountdownAbbrevThreshold(60) end,
		["short-3600"] = function(cd) cd:SetCountdownAbbrevThreshold(3600) end,
		["short-3601"] = function(cd) cd:SetCountdownAbbrevThreshold(3601) end,
	}
	local counting = {}
	for mode, setup in pairs(modes) do
		counting[mode] = {}
		for i, left in ipairs(LEFT) do
			local cd = cooldown(TEMPLATE); setup(cd)
			-- Long enough for numbers, and not at its end when it is read.
			cd:SetCooldown(GetTime() + left - 200000, 200000); counting[mode][i] = cd
		end
	end

	-- Whether a cooldown is shown, and what it says about itself, in each state: at once, in the next frame and a second later.
	-- Shown, start (ms, from the moment of the question), three durations, paused, regions, and the numbers: shown and text.
	local now, looks = GetTime(), {}
	local states = {
		["new-plain"] = function() return cooldown() end,
		["new-template"] = function() return cooldown(TEMPLATE) end,
		running = function() local cd = cooldown(); cd:SetCooldown(now - 2, 10); return cd end,
		["no-numbers"] = function() local cd = cooldown(); cd:SetHideCountdownNumbers(true); cd:SetCooldown(now - 2, 10); return cd end,
		["too-short"] = function() local cd = cooldown(); cd:SetCooldown(now, 1.9); return cd end,
		over = function() local cd = cooldown(); cd:SetCooldown(now - 20, 10); return cd end,
		zero = function() local cd = cooldown(); cd:SetCooldown(now, 10); cd:SetCooldown(0, 0); return cd end,
		cleared = function() local cd = cooldown(); cd:SetCooldown(now, 10); cd:Clear(); return cd end,
		future = function() local cd = cooldown(); cd:SetCooldown(now + 100, 10); return cd end,
		rate = function() local cd = cooldown(); cd:SetCooldown(now - 2, 10, 2); return cd end,
		duration = function() local cd = cooldown(); cd:SetCooldownDuration(8); return cd end,
		["duration-rate"] = function() local cd = cooldown(); cd:SetCooldownDuration(8, 2); return cd end,
		expiration = function() local cd = cooldown(); cd:SetCooldownFromExpirationTime(now + 8, 10); return cd end,
		unix = function() local cd = cooldown(); cd:SetCooldownUNIX(GetServerTime() - 2, 10); return cd end,
		paused = function() local cd = cooldown(); cd:SetCooldown(now - 2, 10); cd:Pause(); return cd end,
		["paused-first"] = function() local cd = cooldown(); cd:Pause(); cd:SetCooldown(now - 2, 10); return cd end,
		resumed = function() local cd = cooldown(); cd:SetCooldown(now - 2, 10); cd:Pause(); C_Timer.After(0.5, function() cd:Resume() end); return cd end,
		percent = function() local cd = cooldown(TEMPLATE); CooldownFrame_SetDisplayAsPercentage(cd, 0.6); return cd end,
		["percent-full"] = function() local cd = cooldown(TEMPLATE); CooldownFrame_SetDisplayAsPercentage(cd, 1); return cd end,
		["numbers-hidden-by-addon"] = function() local cd = cooldown(); cd:SetCooldown(now - 2, 10); local n = cd:GetCountdownFontString(); if n then n:Hide() end; return cd end,
	}
	local function look(cd)
		local start, length = cd:GetCooldownTimes()
		local n = numbers(cd)
		return cd:IsShown(), start == 0 and "zero" or start - now * 1000, length, cd:GetCooldownDuration(), cd:GetCooldownDisplayDuration(), cd:IsPaused(), cd:GetNumRegions(), n and n:IsShown(), n and n:GetText()
	end
	for name, make in pairs(states) do
		ask("cooldown.state." .. name, function() looks[name] = make(); return look(looks[name]) end)
	end

	-- The numbers themselves: a region of the frame like any other? Its place and font for frames of several sizes.
	ask("cooldown.numbers.new", function()
		local cd = cooldown()
		local before, n, after = cd:GetNumRegions(), cd:GetCountdownFontString(), cd:GetNumRegions()
		return before, n and n:GetObjectType(), after, n and n:GetParent() == cd, n and n:IsShown(), n and n:GetText(), n and n:GetDebugName() ~= nil, n == numbers(cd)
	end)
	for _, size in ipairs({ 16, 24, 36, 45, 64, 100 }) do
		local cd = cooldown(TEMPLATE, size); cd:SetCooldown(now - 2, 10); looks["size-" .. size] = cd
	end
	local function lookAtNumbers(cd)
		local n, l = cd:GetCountdownFontString(), list()
		if not n then return "no FontString" end
		l:add(n:GetFont()); l:add(n:GetFontObject() and n:GetFontObject():GetName(), n:GetTextScale(), n:GetDrawLayer()); l:add(n:GetNumPoints())
		if n:GetNumPoints() > 0 then local point, to, relative, x, y = n:GetPoint(1); l:add(point, to == cd, relative, x, y) end
		l:add(n:GetWidth(), n:GetHeight(), n:GetJustifyH(), n:GetJustifyV()); l:add(n:GetTextColor()); l:add(n:GetShadowColor()); l:add(n:GetShadowOffset())
		return all(l)
	end

	-- The end: when OnCooldownDone runs, whether the frame is shown in it, in the next frame and a second later.
	local ends = {}
	local function ending(name, setup, parent)
		local cd, seen = cooldown(TEMPLATE, 36, parent), list()
		ends[name] = seen
		cd:SetScript("OnCooldownDone", function(self)
			local since = GetTime() - now
			seen:add("done", ("%.2f"):format(since), self:IsShown())
			C_Timer.After(0, function() seen:add("next", self:IsShown()) end)
			C_Timer.After(1, function() seen:add("later", self:IsShown()) end)
		end)
		cd:HookScript("OnHide", function() seen:add("hide", ("%.2f"):format(GetTime() - now)) end)
		setup(cd)
		seen:add("set", cd:IsShown())
	end
	ending("visible", function(cd) cd:SetCooldown(now, 1) end)
	ending("rate-2", function(cd) cd:SetCooldown(now, 1, 2) end)
	ending("rate-half", function(cd) cd:SetCooldown(now, 1, 0.5) end)
	ending("no-bling", function(cd) cd:SetDrawBling(false); cd:SetCooldown(now, 1) end)
	ending("reversed", function(cd) cd:SetReverse(true); cd:SetCooldown(now, 1) end)
	ending("hidden-parent", function(cd) cd:SetCooldown(now, 1) end, holder)
	ending("hidden-itself", function(cd) cd:SetCooldown(now, 1); cd:Hide() end)
	ending("over", function(cd) cd:SetCooldown(now - 5, 1) end)
	ending("cleared", function(cd) cd:SetCooldown(now, 1); cd:Clear() end)
	ending("zero", function(cd) cd:SetCooldown(now, 1); cd:SetCooldown(0, 0) end)
	ending("percent-full", function(cd) CooldownFrame_SetDisplayAsPercentage(cd, 1) end)
	ending("paused", function(cd) cd:SetCooldown(now, 1); cd:Pause() end)
	ending("again", function(cd) cd:HookScript("OnCooldownDone", function(self) if not self.again then self.again = true; self:SetCooldown(GetTime(), 100) end end); cd:SetCooldown(now, 1) end)

	-- Duration objects with a rate: which total is the one that was given?
	for name, make in pairs({
		start = function(d) d:SetTimeFromStart(now - 2, 10, 2) end,
		["end"] = function(d) d:SetTimeFromEnd(now + 8, 10, 2) end,
		span = function(d) d:SetTimeSpan(now - 2, now + 8) end,
		backwards = function(d) d:SetTimeSpan(now, now - 5) end,
	}) do
		ask("duration.rate." .. name, function()
			local d, l = C_DurationUtil.CreateDuration(), list(); make(d)
			for _, modifier in ipairs({ Enum.DurationTimeModifier.RealTime, Enum.DurationTimeModifier.BaseTime }) do
				l:add(d:GetTotalDuration(modifier), d:GetStartTime(modifier) - now, d:GetEndTime(modifier) - now, d:GetElapsedDuration(modifier), d:GetRemainingDuration(modifier), d:GetElapsedPercent(modifier))
			end
			l:add(d:GetModRate(), d:IsZero(), d:IsActive(), d:HasExpired())
			return all(l)
		end)
	end
	ask("duration.rate.cooldown", function()
		local d, cd = C_DurationUtil.CreateDuration(), cooldown(); d:SetTimeFromStart(now - 2, 10, 2)
		cd:SetCooldownFromDurationObject(d)
		return look(cd)
	end)
	ask("duration.modifiers", function() return Enum.DurationTimeModifier.RealTime, Enum.DurationTimeModifier.BaseTime end)

	-- A texture that shows a part of a circle: its numbers after an animation, and those that a bar of its own drives.
	local circle, group = corner:CreateTexture(), corner:CreateAnimationGroup()
	circle:SetColorTexture(1, 1, 1); circle:SetSize(20, 20); circle:SetPoint("CENTER", UIParent); circle:SetRadialProgressBarPercent(0.5)
	local sweep = group:CreateAnimation("RadialProgress"); sweep:SetTarget(circle); sweep:SetDuration(0.5); sweep:SetFromPercent(0); sweep:SetToPercent(0.8)
	group:Play()
	local during; C_Timer.After(0.25, function() during = circle:GetRadialProgressBarPercent() end)
	ask("radial.defaults", function() local t = corner:CreateTexture(); return t:GetRadialProgressBarPercent(), t:GetRadialProgressBarStartOffset(), t:GetRadialProgressBarEndOffset(), t:GetRadialProgressBarFeather(), t:GetRadialProgressBarReverse() end)
	ask("radial.limits", function()
		local t, l = corner:CreateTexture(), list()
		for _, value in ipairs({ -0.5, 1.5 }) do
			t:SetRadialProgressBarPercent(value); t:SetRadialProgressBarStartOffset(value); t:SetRadialProgressBarEndOffset(value)
			l:add(t:GetRadialProgressBarPercent(), t:GetRadialProgressBarStartOffset(), t:GetRadialProgressBarEndOffset())
		end
		return all(l)
	end)
	ask("radial.bar-own-percent", function()
		local b = CreateFrame("StatusBar", nil, holder); b:SetSize(40, 40); b:SetPoint("CENTER", UIParent)
		b:SetStatusBarTexture("Interface\\Icons\\INV_Misc_QuestionMark"); b:SetMinMaxValues(0, 100); b:SetValue(25); b:SetRenderMode(Enum.StatusBarRenderMode.Radial)
		local t, l = b:GetStatusBarTexture(), list()
		l:add(t:GetRadialProgressBarPercent()); t:SetRadialProgressBarPercent(0.9); l:add(t:GetRadialProgressBarPercent()); b:SetValue(50); l:add(t:GetRadialProgressBarPercent())
		b:SetRenderMode(Enum.StatusBarRenderMode.Linear or 0); l:add(t:GetRadialProgressBarPercent(), t:GetWidth())
		return all(l)
	end)

	C_Timer.After(0, function() resume(); for name, cd in pairs(looks) do if states[name] then ask("cooldown.state." .. name .. ".next", look, cd) end end end)
	C_Timer.After(0.3, function()
		resume()
		for mode, cds in pairs(counting) do
			ask("cooldown.text." .. mode, function()
				local l = {}
				for i, cd in ipairs(cds) do
					local start, length = cd:GetCooldownTimes()
					local n = numbers(cd)
					l[i] = ("%.2f=%s"):format((start + length) / 1000 - GetTime(), n and n:IsShown() and n:GetText() or "none")
				end
				return table.concat(l, "; ")
			end)
		end
		for _, size in ipairs({ 16, 24, 36, 45, 64, 100 }) do ask("cooldown.numbers.size-" .. size, lookAtNumbers, looks["size-" .. size]) end
	end)
	C_Timer.After(1, function() resume(); for name, cd in pairs(looks) do if states[name] then ask("cooldown.state." .. name .. ".later", look, cd) end end end)
	C_Timer.After(2.6, function()
		resume()
		for name, seen in pairs(ends) do ask("cooldown.end." .. name, function() return all(seen) end) end
		ask("radial.animation", function() return during, circle:GetRadialProgressBarPercent(), group:IsPlaying() end)
		corner:Hide()
	end)
end
probe.once.cooldowns = cooldowns
