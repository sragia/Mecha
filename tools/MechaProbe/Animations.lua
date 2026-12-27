-- Animations: which value a region has while it is animated, and what its scripts see. Asked once, by /mechaprobe.
-- Most groups last a thousand seconds and start in the middle, so that they stand still while they are read.
-- Some answers come up to two seconds later. What must be shown sits in the corner, too faint to notice.
local _, probe = ...
local ask = probe.ask

local function animations()
	local resume, corner = probe.remember(), CreateFrame("Frame", nil, UIParent)
	corner:SetSize(1, 1); corner:SetPoint("BOTTOMLEFT"); corner:SetAlpha(0.01)
	-- A list that keeps its holes: nil is an answer too.
	local function list() return { n = 0, add = function(self, ...) for i = 1, select("#", ...) do self.n = self.n + 1; self[self.n] = (select(i, ...)) end end } end
	local function all(l) return unpack(l, 1, l.n) end
	local function region(alpha)
		local t = corner:CreateTexture(); t:SetTexture("Interface\\Icons\\INV_Misc_QuestionMark"); t:SetSize(40, 20); t:SetPoint("CENTER", UIParent); t:SetAlpha(alpha or 1)
		return t
	end
	local function frame()
		local f = CreateFrame("Frame", nil, corner); f:SetSize(40, 20); f:SetPoint("CENTER", UIParent)
		return f
	end
	-- One animation: { kind, target, order, delay, duration, method = values }.
	local function add(group, kind, target, order, delay, duration, settings)
		local a = group:CreateAnimation(kind)
		if target then a:SetTarget(target) end
		a:SetOrder(order); a:SetStartDelay(delay); a:SetDuration(duration)
		-- The client makes some kinds without their methods, see anim.kinds.*. The others go on.
		for method, values in pairs(settings or {}) do if a[method] then a[method](a, unpack(values)) end end
		return a
	end
	local function alpha(from, to) return { SetFromAlpha = { from }, SetToAlpha = { to } } end
	local later = { {}, {}, {} }
	-- Asks now, in the next frame and a second later.
	local function thrice(name, look)
		ask("anim." .. name, look)
		later[1]["anim." .. name .. ".next"] = look
		later[3]["anim." .. name .. ".later"] = look
	end

	-- Which kinds the client makes by name, and which methods they have.
	for _, kind in ipairs({ "Animation", "Alpha", "Scale", "Translation", "Rotation", "Path", "FlipBook", "VertexColor", "LineScale", "LineTranslation", "RadialProgress",
		"TextureCoordTranslation", "TexCoordTranslation", "NoSuchKind" }) do
		ask("anim.kinds." .. kind, function()
			local a, has = corner:CreateAnimationGroup():CreateAnimation(kind), {}
			for _, method in ipairs({ "SetFromAlpha", "SetScaleFrom", "SetScale", "SetOffset", "SetDegrees", "SetOrigin", "SetCurveType", "CreateControlPoint", "SetFlipBookRows", "SetStartColor", "SetFromPercent" }) do
				if a[method] then has[#has + 1] = method end
			end
			return a:GetObjectType(), table.concat(has, " ")
		end)
	end

	-- How far an animation is, with each smoothing.
	for _, smoothing in ipairs({ "NONE", "IN", "OUT", "IN_OUT", "OUT_IN" }) do
		local running = {}
		for i, at in ipairs({ 100, 250, 400, 500, 750, 900 }) do
			local group = corner:CreateAnimationGroup()
			running[i] = add(group, "Animation", nil, 1, 0, 1000); running[i]:SetSmoothing(smoothing)
			group:Play(false, at)
		end
		later[1]["anim.smoothing." .. smoothing] = function()
			local l = {}
			for i, a in ipairs(running) do l[i] = ("%.4f=%.4f"):format(a:GetProgress(), a:GetSmoothProgress()) end
			return table.concat(l, "; ")
		end
	end

	-- The alpha of a region whose own alpha is 0.6: { moment, { from, to, order, delay, duration }, ... }. "other" is on another region.
	local cases = {
		delay = { 250, { 0.2, 0.8, 1, 500, 1000 } },
		start = { 0, { 0.2, 0.8, 1, 0, 1000 } },
		half = { 500, { 0.2, 0.8, 1, 0, 1000 } },
		["end-delay"] = { 750, { 0.2, 0.8, 1, 0, 500, endDelay = 500 } },
		["order-before"] = { 1000, { 0.2, 0.8, 1, 0, 500 }, { 0, 1, 2, 0, 1000, other = true } },
		["order-after"] = { 250, { 0, 1, 1, 0, 1000, other = true }, { 0.2, 0.8, 2, 0, 500 } },
		["shorter-than-order"] = { 750, { 0, 1, 1, 0, 1000, other = true }, { 0.2, 0.8, 1, 0, 500 } },
		["both-run"] = { 500, { 0.2, 0.2, 1, 0, 1000 }, { 0.8, 0.8, 1, 0, 1000 } },
		["both-run-reversed"] = { 500, { 0.8, 0.8, 1, 0, 1000 }, { 0.2, 0.2, 1, 0, 1000 } },
		["first-in-delay"] = { 250, { 0.2, 0.2, 1, 500, 500 }, { 0.8, 0.8, 1, 0, 1000 } },
		["second-in-delay"] = { 250, { 0.8, 0.8, 1, 0, 1000 }, { 0.2, 0.2, 1, 500, 500 } },
		["over-then-delay"] = { 375, { 0.8, 0.8, 1, 0, 250 }, { 0.2, 0.2, 1, 500, 500 } },
		["over-then-run"] = { 750, { 0.8, 0.8, 1, 0, 250 }, { 0.2, 0.2, 1, 500, 500 } },
		["over-then-run-reversed"] = { 750, { 0.2, 0.2, 1, 500, 500 }, { 0.8, 0.8, 1, 0, 250 } },
		["longer-is-first"] = { 500, { 0.2, 0.2, 1, 0, 1000 }, { 0.8, 0.8, 1, 0, 250 } },
		["longer-is-last"] = { 500, { 0.8, 0.8, 1, 0, 250 }, { 0.2, 0.2, 1, 0, 1000 } },
		["next-order-runs"] = { 1000, { 0.2, 0.2, 1, 0, 500 }, { 0.8, 0.8, 2, 0, 1000 } },
		["next-order-delay"] = { 750, { 0.2, 0.2, 1, 0, 500 }, { 0.8, 0.8, 2, 500, 1000 } },
		smooth = { 250, { 0, 1, 1, 0, 1000, smoothing = "IN" } },
		repeating = { 500, { 0.2, 0.8, 1, 0, 1000 }, looping = "REPEAT" },
	}
	local function start(case, target)
		local group, other = corner:CreateAnimationGroup(), region()
		if case.looping then group:SetLooping(case.looping) end
		for i = 2, #case do
			local from, to, order, delay, duration = unpack(case[i])
			local a = add(group, "Alpha", case[i].other and other or target, order, delay, duration, alpha(from, to))
			if case[i].endDelay then a:SetEndDelay(case[i].endDelay) end
			if case[i].smoothing then a:SetSmoothing(case[i].smoothing) end
		end
		group:Play(false, case[1])
		return group
	end
	for name, case in pairs(cases) do
		local target = region(0.6)
		local group = start(case, target)
		thrice("alpha." .. name, function() return target:GetAlpha(), group:GetElapsed(), group:GetProgress() end)
	end
	local function alphaAfter(name, change)
		local target, l = region(0.6), list()
		local group = start(cases.half, target)
		later[1]["anim.alpha." .. name] = function() l:add(target:GetAlpha()); change(target, group); l:add(target:GetAlpha(), group:IsPlaying(), group:IsPaused(), group:IsDone()); return all(l) end
		later[2]["anim.alpha." .. name .. ".next"] = function() return target:GetAlpha(), group:IsPlaying(), group:GetElapsed() end
	end
	alphaAfter("stopped", function(_, group) group:Stop() end)
	alphaAfter("paused", function(_, group) group:Pause() end)
	alphaAfter("set", function(target) target:SetAlpha(0.9) end)
	alphaAfter("set-stopped", function(target, group) target:SetAlpha(0.9); group:Stop() end)
	alphaAfter("hidden", function(target) target:Hide() end)
	alphaAfter("played-again", function(_, group) group:Play() end)
	alphaAfter("restarted", function(_, group) group:Restart() end)
	do
		local target = region(0.6)
		start(cases["both-run"], target); start({ 500, { 0.4, 0.4, 1, 0, 1000 } }, target)
		later[1]["anim.alpha.two-groups"] = function() return target:GetAlpha() end
	end

	-- Where a frame is said to be while it is moved, scaled and turned; its texture, a child frame, and one that is anchored to it.
	local function shapes(name, kind, settings)
		local f = frame(); local t, child, beside = f:CreateTexture(), CreateFrame("Frame", nil, f), frame()
		t:SetColorTexture(1, 1, 1); t:SetAllPoints(); child:SetSize(10, 10); child:SetPoint("LEFT"); beside:ClearAllPoints(); beside:SetPoint("LEFT", f, "RIGHT")
		local x, y = f:GetCenter()
		local function look(...)
			local l = list()
			for i = 1, select("#", ...) do
				local r = select(i, ...); local cx, cy = r:GetCenter()
				l:add(("%.1f %.1f %.1fx%.1f"):format(cx - x, cy - y, r:GetWidth(), r:GetHeight()))
			end
			l:add(f:GetScale(), f:GetEffectiveScale() / corner:GetEffectiveScale(), (f:GetNumPoints()), (select(4, f:GetPoint(1))))
			return all(l)
		end
		local group = f:CreateAnimationGroup(); add(group, kind, nil, 1, 0, 1000, settings); group:Play(false, 500)
		later[1]["anim.place." .. name] = function() return look(f, t, child, beside) end
	end
	shapes("none", "Animation")
	shapes("translation", "Translation", { SetOffset = { 100, 50 } })
	shapes("scale", "Scale", { SetScaleFrom = { 1, 1 }, SetScaleTo = { 3, 3 } })
	shapes("rotation", "Rotation", { SetDegrees = { 90 } })

	-- What a texture says about itself.
	local function texture(name, kind, settings, delay)
		local t = region(); local group = corner:CreateAnimationGroup()
		add(group, kind, t, 1, delay or 0, 1000, settings); group:Play(false, 300)
		later[1]["anim.texture." .. name] = function()
			local l = list(); l:add(t:GetTexCoord()); l:add(t:GetRotation(), t:GetWidth(), t:GetHeight()); l:add(t:GetVertexColor())
			group:Stop(); l:add("stopped", t:GetTexCoord()); l:add(t:GetRotation()); l:add(t:GetVertexColor())
			return all(l)
		end
	end
	local flip = { SetFlipBookRows = { 2 }, SetFlipBookColumns = { 4 }, SetFlipBookFrames = { 7 } }
	texture("rotation", "Rotation", { SetDegrees = { 90 } })
	texture("flipbook", "FlipBook", flip)
	texture("flipbook-delay", "FlipBook", flip, 500)
	texture("coordinates", "TextureCoordTranslation", { SetOffset = { 0.5, 0.25 } })
	texture("colour", "VertexColor", { SetStartColor = { CreateColor(1, 0, 0, 1) }, SetEndColor = { CreateColor(0, 0, 1, 0.5) } })

	-- What the scripts see at the start, at the end and at a loop, and when the region is hidden.
	local seen = {}
	local function lifecycle(name, setup, act)
		local owner, l = frame(), list(); owner:SetAlpha(0.6)
		local group = owner:CreateAnimationGroup()
		local a = add(group, "Alpha", nil, 1, 0, 0.3, alpha(0.2, 0.8))
		seen[name] = l
		local function note(what) return function(self) l:add(what, ("%.2f"):format(owner:GetAlpha()), group:IsPlaying(), group:IsDone(), ("%.2f"):format(group:GetProgress())) end end
		for _, script in ipairs({ "OnPlay", "OnStop", "OnPause", "OnFinished", "OnLoop" }) do group:SetScript(script, note(script)) end
		a:SetScript("OnFinished", note("animation OnFinished"))
		if setup then setup(group, owner, a) end
		group:Play()
		l:add("after Play", ("%.2f"):format(owner:GetAlpha()), group:IsPlaying())
		C_Timer.After(0.15, function() if act then act(group, owner, a); l:add("after act", ("%.2f"):format(owner:GetAlpha()), group:IsPlaying(), group:IsPaused()) end end)
		C_Timer.After(1.2, function() l:add("at last", ("%.2f"):format(owner:GetAlpha()), group:IsPlaying(), group:IsDone(), ("%.2f"):format(group:GetProgress())); group:Stop() end)
	end
	lifecycle("plain")
	lifecycle("final-alpha", function(group) group:SetToFinalAlpha(true) end)
	lifecycle("repeat", function(group) group:SetLooping("REPEAT") end)
	lifecycle("bounce", function(group) group:SetLooping("BOUNCE") end)
	lifecycle("finish-repeat", function(group) group:SetLooping("REPEAT") end, function(group) group:Finish() end)
	lifecycle("stop", nil, function(group) group:Stop() end)
	lifecycle("pause", nil, function(group) group:Pause() end)
	lifecycle("hide", nil, function(_, owner) owner:Hide() end)
	lifecycle("hide-show", nil, function(_, owner) owner:Hide(); owner:Show() end)
	lifecycle("played-hidden", function(_, owner) owner:Hide() end)
	lifecycle("played-hidden-shown", function(_, owner) owner:Hide() end, function(_, owner) owner:Show() end)
	lifecycle("backwards", function(group) group:HookScript("OnPlay", function() end); group:Play(true) end)

	local function answer(questions) resume(); for name, look in pairs(questions) do ask(name, look) end end
	C_Timer.After(0, function()
		answer(later[1])
		C_Timer.After(0, function() answer(later[2]) end)
	end)
	C_Timer.After(1, function() answer(later[3]) end)
	C_Timer.After(1.6, function()
		resume()
		for name, l in pairs(seen) do ask("anim.life." .. name, function() return all(l) end) end
		corner:Hide()
	end)
end
probe.once.animations = animations
