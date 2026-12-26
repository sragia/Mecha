-- What widgets consist of: their regions, the fields of their Lua objects, what they show in which state, and what a scroll frame
-- does with its content. Asked once, by /mechaprobe.
local _, probe = ...
local ask, remember = probe.ask, probe.remember
local ICON, OTHER = 136235, 136012

-- Shown, but without a picture: scroll frames and edit boxes only work while they are shown.
local stage = CreateFrame("Frame", nil, UIParent)
stage:SetSize(10, 10)
stage:SetPoint("BOTTOMLEFT")
stage:SetAlpha(0)
local function new(kind, parent)
	local frame = CreateFrame(kind, nil, parent or stage)
	frame:SetSize(100, 50)
	frame:SetPoint("BOTTOMLEFT")
	return frame
end

local function fields(object)
	local names = {}
	for key in pairs(object) do
		if key ~= 0 then names[#names + 1] = tostring(key) end
	end
	table.sort(names)
	return table.concat(names, " ")
end
local function region(it)
	local layer, sub = it:GetDrawLayer()
	local point, _, toPoint, x, y = it:GetPoint(1)
	return strjoin(" ", tostringall(it:GetObjectType(), layer, sub, it:IsShown() and "shown" or "hidden", it:GetNumPoints(), point, toPoint, x and Round(x), y and Round(y), it:GetName(), it:GetParentKey()))
end
local function regions(frame)
	local list = {}
	for index, it in ipairs({ frame:GetRegions() }) do list[index] = region(it) end
	return table.concat(list, "\n")
end
local function shown(...)
	local all = {}
	for i = 1, select("#", ...) do all[i] = select(i, ...):IsShown() and "1" or "0" end
	return table.concat(all)
end

local TEXTURES = { "Normal", "Pushed", "Disabled", "Highlight", "Checked", "DisabledChecked" }
local function dressed(b)
	for _, place in ipairs(TEXTURES) do
		if b["Set" .. place .. "Texture"] then b["Set" .. place .. "Texture"](b, ICON) end
	end
	return b
end

local function buttons()
	ask("widget.button.regions", function() local b = dressed(new("CheckButton")); b:SetText("Moo"); return fields(b), regions(b) end)
	ask("widget.button.empty-text", function() local b = new("Button"); b:SetText(""); local before = b:GetFontString(); b:SetText("a"); b:SetText(""); return before, b:GetText(), b:GetFontString():GetText() end)
	ask("widget.button.font-only", function() local b = new("Button"); b:SetNormalFontObject("GameFontNormal"); return b:GetFontString(), b:GetNumRegions() end)
	for _, side in ipairs({ "LEFT", "RIGHT" }) do
		ask("widget.button.side." .. side, function()
			local font = CreateFont("MechaProbeFont" .. side)
			font:CopyFontObject(GameFontNormal)
			font:SetJustifyH(side)
			local b = new("Button")
			b:SetNormalFontObject(font)
			b:SetText("Moo")
			return region(b:GetFontString())
		end)
	end
	ask("widget.button.own-text", function()
		local b = new("Button")
		local text = b:CreateFontString(nil, "OVERLAY", "GameFontNormal", 3)
		text:Hide()
		b:SetFontString(text)
		return region(text)
	end)
	ask("widget.button.own-textures", function()
		local b, all = new("CheckButton"), {}
		for index, place in ipairs(TEXTURES) do
			local t = b:CreateTexture(nil, "BACKGROUND", nil, 2)
			b["Set" .. place .. "Texture"](b, t)
			all[index] = place .. " " .. region(t) .. " " .. t:GetBlendMode()
		end
		return table.concat(all, "\n")
	end)
	ask("widget.button.state-without-texture", function()
		local b, all = new("Button"), {}
		b:SetNormalTexture(ICON)
		local normal = b:GetNormalTexture()
		b:SetButtonState("PUSHED"); all[1] = shown(normal)
		b:Disable(); all[2] = shown(normal)
		b:Enable(); b:SetPushedTexture(OTHER); b:SetButtonState("PUSHED"); b:Disable(); all[3] = shown(normal, b:GetPushedTexture())
		return unpack(all)
	end)
	ask("widget.button.hidden-texture", function()
		local b, all = new("Button"), {}
		b:SetNormalTexture(ICON); b:SetPushedTexture(OTHER)
		local normal = b:GetNormalTexture()
		normal:Hide(); b:SetNormalTexture(OTHER); all[1] = shown(normal)
		b:SetNormalTexture(normal); all[2] = shown(normal)
		b:SetButtonState("NORMAL"); all[3] = shown(normal)
		b:SetButtonState("PUSHED"); b:SetButtonState("NORMAL"); all[4] = shown(normal)
		return unpack(all)
	end)
	ask("widget.button.replaced-texture", function()
		local b = new("Button")
		b:SetNormalTexture(ICON)
		local first, second = b:GetNormalTexture(), b:CreateTexture()
		b:SetNormalTexture(second)
		return shown(first, second)
	end)
	ask("widget.button.one-texture-for-two", function()
		local b = new("Button")
		b:SetNormalTexture(ICON)
		local t = b:GetNormalTexture()
		b:SetPushedTexture(t)
		local normal = shown(t)
		b:SetButtonState("PUSHED")
		return normal, shown(t)
	end)
	ask("widget.button.checked", function()
		local b, all = new("CheckButton"), {}
		b:SetCheckedTexture(ICON)
		local usual = b:GetCheckedTexture()
		all[1] = shown(usual)
		b:SetChecked(true); all[2] = shown(usual)
		b:Disable(); all[3] = shown(usual)
		b:SetDisabledCheckedTexture(OTHER); all[4] = shown(usual, b:GetDisabledCheckedTexture())
		b:Enable(); all[5] = shown(usual, b:GetDisabledCheckedTexture())
		return unpack(all)
	end)
	ask("widget.button.highlight", function()
		local b = new("Button")
		b:SetHighlightTexture(ICON)
		local highlight = b:GetHighlightTexture()
		local modes = { highlight:GetBlendMode() }
		b:SetHighlightTexture(ICON, "BLEND"); modes[2] = highlight:GetBlendMode()
		b:SetHighlightAtlas("UI-HUD-MicroMenu-Shop-Mouseover"); modes[3] = highlight:GetBlendMode()
		b:LockHighlight(); b:UnlockHighlight(); modes[4] = shown(highlight)
		return unpack(modes)
	end)
	ask("widget.button.xml", function() local b = CreateFrame("Button", nil, stage, "UIPanelButtonTemplate"); return fields(b), regions(b) end)
	ask("widget.button.xml-check", function() local b = CreateFrame("CheckButton", nil, stage, "UICheckButtonTemplate"); return fields(b), regions(b), b:GetFontString() end)
end

local function others()
	ask("widget.names", function()
		local nameless = CreateFrame("Frame", nil, UIParent)
		return CreateFrame("Frame", "$parentMechaProbeA", UIParent):GetName(), CreateFrame("Frame", "$parentMechaProbeB", nameless):GetName(), nameless:CreateTexture("$parentMechaProbeC"):GetName(), CreateFrame("Frame", "$parentMechaProbeD"):GetName()
	end)
	for _, kind in ipairs({ "Slider", "StatusBar", "EditBox", "ScrollFrame", "Cooldown", "ColorSelect", "SimpleHTML", "MessageFrame", "GameTooltip" }) do
		ask("widget.new." .. kind, function() local f = new(kind); return fields(f), regions(f) end)
	end
	ask("widget.slider.thumb", function() local s = new("Slider"); s:SetThumbTexture(ICON); return fields(s), regions(s) end)
	ask("widget.statusbar.texture", function() local s = new("StatusBar"); s:SetStatusBarTexture(ICON); return fields(s), regions(s) end)
	local later = remember()
	local html = new("SimpleHTML")
	html:SetFontObject("P", "GameFontNormal")
	html:SetFontObject("H1", "GameFontNormalLarge")
	html:SetText('<html><body><h1 align="center">Title</h1><p>One <a href="item:6948">link</a> two</p><br/><img src="Interface\\Icons\\INV_Misc_QuestionMark" align="right" width="20" height="10"/><p>Three</p></body></html>')
	local box = new("EditBox")
	box:SetFontObject("ChatFontNormal")
	box:SetAutoFocus(false)
	box:SetMultiLine(true)
	local moves = {}
	box:SetScript("OnCursorChanged", function(_, x, y, w, h) moves[#moves + 1] = strjoin(" ", Round(x), Round(y), Round(w), Round(h)) end)
	box:SetText("one\ntwo\nthree")
	C_Timer.After(0.2, function()
		later()
		ask("widget.html.regions", function()
			local list = { regions(html) }
			for _, it in ipairs({ html:GetRegions() }) do list[#list + 1] = it.GetText and tostring(it:GetText()) or tostring(it:GetTexture()) end
			return table.concat(list, "\n"), html:GetContentHeight()
		end)
		ask("widget.editbox.lines", function() return regions(box), Round(box:GetHeight()), box:GetNumLines(), table.concat(moves, ", ") end)
	end)
end

local function pages()
	local LONG = "<p>" .. ("some words "):rep(12) .. "</p>"
	local PICTURE = '<img src="Interface\\Icons\\INV_Misc_QuestionMark" width="20" height="10" align="%s"/>'
	local function body(content) return "<html><body>" .. content .. "</body></html>" end
	local function page(content)
		local html = new("SimpleHTML")
		html:SetFontObject("P", "GameFontNormal")
		html:SetText(body(content or ""))
		return html
	end
	local function size(it) return Round(it:GetWidth()) .. "x" .. Round(it:GetHeight()) end
	local function look(html)
		local list = {}
		for index, it in ipairs({ html:GetRegions() }) do list[index] = strjoin(" ", region(it), size(it), it.GetText and tostring(it:GetText()) or tostring(it:GetTexture())) end
		return table.concat(list, "\n") .. "\n" .. size(html) .. " " .. Round(html:GetContentHeight())
	end
	ask("widget.html.width", function()
		local html = page(LONG)
		local before = look(html)
		html:SetWidth(200)
		local after = look(html)
		html:SetText(body(LONG))
		return before, after, look(html)
	end)
	ask("widget.html.width-of-points", function()
		local html = page()
		html:SetWidth(0)
		html:SetPoint("BOTTOMRIGHT", stage, "BOTTOMLEFT", 150, 0)
		html:SetText(body(LONG))
		return look(html)
	end)
	ask("widget.html.pictures", function()
		return look(page(PICTURE:format("left") .. "<p>One</p>" .. PICTURE:format("center") .. "<p>Two</p>" .. PICTURE:format("right") .. "<p>Three</p>" .. PICTURE:format("") .. "<br/><p>Four</p>" .. PICTURE:format("top") .. "<p>Five</p>"))
	end)
	ask("widget.html.justify", function()
		local html = page('<p>One</p><p align="left">Two</p>')
		local one, two = html:GetRegions()
		local before = one:GetJustifyH() .. " " .. two:GetJustifyH()
		html:SetJustifyH("P", "RIGHT")
		return before, one:GetJustifyH() .. " " .. two:GetJustifyH()
	end)
	ask("widget.html.fonts", function()
		local html = page("<h1>Title</h1><p>One</p>")
		local title, one = html:GetRegions()
		html:SetTextColor("P", 1, 0, 0)
		local font = html:GetFontObject("P")
		return strjoin(" ", tostringall(font == GameFontNormal, font:GetName(), one:GetFontObject() == font, one:GetTextColor())), strjoin(" ", tostringall(title:GetFont())), strjoin(" ", tostringall(html:GetFont("H1")))
	end)
	ask("widget.html.no-font", function()
		local html = new("SimpleHTML")
		html:SetText(body("<p>One</p>"))
		local before = look(html)
		html:SetFontObject("P", "GameFontNormal")
		return before, look(html)
	end)
	ask("widget.html.data", function()
		local list = {}
		for index, node in ipairs(page('<h1>One</h1><p> Two <b>x</b><br/> three&#160;</p><br/>' .. PICTURE:format("left") .. "text<div>x</div>"):GetTextData()) do list[index] = strjoin("/", node.type, node.align, node.text) end
		return table.concat(list, "\n")
	end)
	for index, source in ipairs({ "", "One  <b>two</b>", "<p>One</p>", body("<p>One & two</p>"), body("<p>One"), body("") }) do
		ask("widget.html.source." .. index, function() local html = page(); html:SetText(source); return look(html) end)
	end
end

local function scrolling()
	local function scroll(parent)
		local s, content = new("ScrollFrame", parent), CreateFrame("Frame", nil, stage)
		content:SetSize(100, 300)
		content:SetPoint("CENTER")
		s:SetScrollChild(content)
		return s, content
	end
	local function range(s) return Round(s:GetHorizontalScrollRange()) .. " " .. Round(s:GetVerticalScrollRange()) end
	local function place(frame) local point, _, toPoint, x, y = frame:GetPoint(1); return strjoin(" ", tostringall(frame:GetNumPoints(), point, toPoint, x, y)) end
	ask("widget.scroll.place", function()
		local s, content = scroll()
		local tip = CreateFrame("Frame", nil, stage)
		tip:SetSize(5, 5)
		tip:SetPoint("TOPLEFT", content)
		local before, top, tipTop = place(content), content:GetTop(), tip:GetTop()
		s:SetVerticalScroll(40)
		s:SetHorizontalScroll(7)
		return before, place(content), content:GetTop() - top, tip:GetTop() - tipTop, fields(s)
	end)
	ask("widget.scroll.scaled", function()
		local s, content = scroll()
		content:SetScale(2)
		s:SetVerticalScroll(10)
		return place(content), content:GetTop() * 2 - s:GetTop()
	end)
	ask("widget.scroll.own-point", function()
		local s, content = scroll()
		content:ClearAllPoints()
		content:SetPoint("BOTTOM", stage, "BOTTOM", 3, 4)
		local own = place(content)
		s:SetVerticalScroll(10)
		return own, place(content)
	end)
	ask("widget.scroll.range-at-once", function()
		local s, content = scroll()
		local before = range(s)
		s:UpdateScrollChildRect()
		local after = range(s)
		content:SetHeight(400)
		local resized = range(s)
		s:UpdateScrollChildRect()
		return before, after, resized, range(s)
	end)
	ask("widget.scroll.no-child", function() local s = scroll(); return pcall(s.SetScrollChild, s, nil) end)
	local later = remember()
	local s, content = scroll()
	local events = {}
	s:SetScript("OnScrollRangeChanged", function(_, x, y) events[#events + 1] = "range " .. Round(x) .. " " .. Round(y) end)
	content:SetScript("OnUpdate", function(self) self:SetScript("OnUpdate", nil); self:SetHeight(400); events[#events + 1] = "update " .. range(s) end)
	local hidden, hiddenContent = scroll()
	hidden:Hide()
	hiddenContent:SetHeight(500)
	local outer, outerContent = scroll()
	outerContent:SetHeight(10)
	local inner = scroll(outerContent)
	local moving, movingContent = scroll()
	local picture = movingContent:CreateTexture()
	picture:SetSize(10, 10)
	picture:SetPoint("TOP", movingContent, "BOTTOM", 0, -30)
	C_Timer.After(0.2, function()
		later()
		ask("widget.scroll.order", function() return table.concat(events, ", ") end)
		ask("widget.scroll.hidden", function() return range(hidden) end)
		ask("widget.scroll.nested", function() return range(outer), range(inner) end)
		ask("widget.scroll.region", function() return range(moving) end)
		picture:Hide()
		hidden:Show()
		C_Timer.After(0.2, function()
			later()
			ask("widget.scroll.hidden-region", function() return range(moving) end)
			ask("widget.scroll.shown-again", function() return range(hidden) end)
			stage:Hide()
		end)
	end)
end

function probe.once.widgets()
	buttons()
	others()
	pages()
	scrolling()
end
