-- The test card of tests/run-render.mjs and tools/render-card.mjs. Every case draws into its own cell. Those scripts write
-- the textures and Layout.lua (sizes and positions in pixels), and know what each pixel has to be.
local addonName = ...
local TEXTURES = [[Interface\AddOns\]] .. addonName .. [[\Textures\]]
local BACKGROUND = CreateColor(24 / 255, 40 / 255, 64 / 255)
local layout = RenderConformanceLayout

-- One unit of the card is one pixel of the screen, whatever the resolution is. The card hangs on the bottom left of the
-- screen, because a notch at the top may cost UIParent a part of a pixel.
local _, physicalHeight = GetPhysicalScreenSize()
local PIXEL = 768 / physicalHeight
local root = CreateFrame("Frame", layout.name, UIParent)
root:SetIgnoreParentScale(true)
root:SetIgnoreParentAlpha(true)
root:SetFrameStrata("TOOLTIP")
root:SetScale(PIXEL)
root:SetSize(layout.width, layout.height)
root:SetPoint("BOTTOMLEFT", UIParent, "BOTTOMLEFT", layout.left - (UIParent:GetLeft() or 0) * UIParent:GetEffectiveScale() / PIXEL,
	layout.bottom - (UIParent:GetBottom() or 0) * UIParent:GetEffectiveScale() / PIXEL)

local backdrop = root:CreateTexture(nil, "BACKGROUND")
backdrop:SetAllPoints()
backdrop:SetColorTexture(BACKGROUND:GetRGB())

local cases = {}

local function texture(parent, file, x, y, w, h, layer, ...)
	local t = parent:CreateTexture(nil, layer or "ARTWORK")
	if file then t:SetTexture(TEXTURES .. file, ...) end
	t:SetSize(w, h)
	t:SetPoint("TOPLEFT", x, -y)
	return t
end

local function solid(parent, x, y, w, h, r, g, b, a, layer)
	local t = texture(parent, nil, x, y, w, h, layer)
	t:SetColorTexture(r, g, b, a)
	return t
end

-- A child whose unit is `scale` pixels, as every unit is when the UI scale is not pixel perfect.
local function scaled(parent, scale)
	local f = CreateFrame("Frame", nil, parent)
	f:SetScale(scale)
	f:SetAllPoints(parent)
	return f
end

cases["solid-ramp"] = function(f)
	for i = 0, 15 do solid(f, i * 4, 0, 4, 8, i / 15, i / 15, i / 15, 1) end
end

cases["alpha-ramp"] = function(f)
	solid(f, 0, 0, 72, 8, 26 / 255, 26 / 255, 26 / 255, 1, "BACKGROUND")
	for i = 1, 9 do solid(f, (i - 1) * 8, 0, 8, 8, 1, 1, 1, i / 10) end
end

for _, file in ipairs({ "tga32.tga", "tga32-bottom.tga", "tga32-rle.tga", "tga24.tga", "rgba.png", "rgb.png", "raw.blp", "palette.blp", "dxt1.blp", "dxt3.blp", "dxt5.blp" }) do
	cases["decode-" .. file] = function(f) texture(f, file, 0, 0, 32, 32) end
end

cases["decode-without-extension"] = function(f) texture(f, "tga32", 0, 0, 32, 32) end
cases["large-texture"] = function(f)
	local t = texture(f, "large.tga", 0, 0, 64, 32)
	t:SetTexCoord(0.5, 0.5 + 64 / 1024, 0.25, 0.25 + 32 / 512)
end

cases["crop"] = function(f) texture(f, "noise.tga", 0, 0, 16, 16):SetTexCoord(0.25, 0.75, 0.125, 0.625) end
cases["crop-mirrored"] = function(f) texture(f, "noise.tga", 0, 0, 32, 32):SetTexCoord(1, 0, 0, 1) end
cases["crop-rotated"] = function(f) texture(f, "noise.tga", 0, 0, 32, 32):SetTexCoord(0, 1, 1, 1, 0, 0, 1, 0) end
cases["crop-magnified"] = function(f) texture(f, "smooth.tga", 0, 0, 64, 64):SetTexCoord(0.25, 0.75, 0.25, 0.75) end
cases["set-rotation"] = function(f) texture(f, "noise.tga", 0, 0, 32, 32):SetRotation(math.pi / 2) end

cases["magnified"] = function(f) texture(f, "smooth.tga", 0, 0, 96, 64) end
cases["filter-linear-minified"] = function(f) texture(f, "noise.tga", 0, 0, 8, 8) end
cases["filter-trilinear-minified"] = function(f) texture(f, "noise.tga", 0, 0, 8, 8, nil, nil, nil, "TRILINEAR") end
cases["filter-nearest"] = function(f) texture(f, "noise.tga", 0, 0, 64, 64, nil, nil, nil, "NEAREST") end

cases["vertex-colour"] = function(f) texture(f, "noise.tga", 0, 0, 32, 32):SetVertexColor(0.2, 0.5, 0.9, 1) end
cases["alpha-product"] = function(f)
	f:SetAlpha(0.5)
	texture(f, "noise-alpha.tga", 0, 0, 32, 32):SetAlpha(0.8)
end
cases["gradient-horizontal"] = function(f)
	local t = solid(f, 0, 0, 64, 8, 1, 1, 1, 1)
	t:SetGradient("HORIZONTAL", CreateColor(1, 0, 0.2, 1), CreateColor(0, 1, 0.8, 0))
end
cases["gradient-vertical"] = function(f)
	local t = texture(f, "noise.tga", 0, 0, 32, 32)
	t:SetGradient("VERTICAL", CreateColor(0, 0, 0, 1), CreateColor(1, 1, 1, 1))
end
cases["desaturated"] = function(f) texture(f, "noise.tga", 0, 0, 32, 32):SetDesaturated(true) end

for _, mode in ipairs({ "DISABLE", "BLEND", "ADD", "MOD" }) do
	cases["blend-" .. mode] = function(f)
		local t = texture(f, "noise-alpha.tga", 0, 0, 32, 32)
		t:SetVertexColor(0.8, 0.9, 1, 0.5)
		t:SetBlendMode(mode)
	end
end

cases["mask"] = function(f)
	local t = texture(f, "noise.tga", 0, 0, 32, 32)
	local mask = f:CreateMaskTexture()
	mask:SetTexture(TEXTURES .. "ramp-alpha.tga", "CLAMPTOBLACKADDITIVE", "CLAMPTOBLACKADDITIVE")
	mask:SetPoint("TOPLEFT", 4, -4)
	mask:SetSize(24, 24)
	t:AddMaskTexture(mask)
end

local function bar(f, w, h, value, setup)
	local b = CreateFrame("StatusBar", nil, f)
	b:SetStatusBarTexture(TEXTURES .. "bar.tga")
	b:SetMinMaxValues(0, 100)
	b:SetPoint("TOPLEFT")
	b:SetSize(w, h)
	if setup then setup(b) end
	b:SetValue(value)
	return b
end
cases["statusbar"] = function(f) bar(f, 64, 16, 50) end
cases["statusbar-colour"] = function(f) bar(f, 64, 16, 75, function(b) b:SetStatusBarColor(0.2, 0.8, 0.4, 1) end) end
cases["statusbar-reverse"] = function(f) bar(f, 64, 16, 50, function(b) b:SetReverseFill(true) end) end
cases["statusbar-vertical"] = function(f) bar(f, 64, 16, 50, function(b) b:SetOrientation("VERTICAL") end) end

local function sliced(f, x, y, w, h, mode, shrink)
	local t = texture(f, "rounded.tga", x, y, w, h)
	t:SetTextureSliceMargins(12, 10, 8, 14)
	t:SetTextureSliceMode(mode)
	if shrink then t:SetTextureSliceShrinkMode(shrink) end
	return t
end
local Mode, Shrink = Enum.UITextureSliceMode, Enum.UITextureSliceShrinkMode
cases["slice-stretched"] = function(f) sliced(f, 0, 0, 150, 90, Mode.Stretched) end
cases["slice-tiled"] = function(f) sliced(f, 0, 0, 150, 90, Mode.Tiled) end
cases["slice-small-default"] = function(f) sliced(f, 0, 0, 150, 32, Mode.Stretched) end
cases["slice-small-tiled"] = function(f) sliced(f, 0, 0, 150, 32, Mode.Tiled) end
cases["slice-small-scale"] = function(f) sliced(f, 0, 0, 150, 32, Mode.Stretched, Shrink and Shrink.Scale) end
cases["slice-small-slice"] = function(f) sliced(f, 0, 0, 150, 32, Mode.Stretched, Shrink and Shrink.Slice) end
cases["slice-tiny-slice"] = function(f) sliced(f, 0, 0, 60, 12, Mode.Stretched, Shrink and Shrink.Slice) end
cases["slice-scaled"] = function(f) sliced(scaled(f, 1.5), 0, 0, 100, 60, Mode.Stretched) end
cases["slice-scaled-small"] = function(f) sliced(scaled(f, 1.5), 0, 0, 100, 22, Mode.Tiled) end

cases["tile-both"] = function(f)
	local t = texture(f, "tile.tga", 0, 0, 40, 24, nil, "REPEAT", "REPEAT")
	t:SetHorizTile(true)
	t:SetVertTile(true)
end
cases["tile-scaled"] = function(f)
	local t = texture(scaled(f, 2), "tile.tga", 0, 0, 40, 24, nil, "REPEAT", "REPEAT")
	t:SetHorizTile(true)
	t:SetVertTile(true)
end
cases["repeat-texcoord"] = function(f)
	texture(f, "tile.tga", 0, 0, 40, 24, nil, "REPEAT", "REPEAT"):SetTexCoord(0, 2.5, 0, 1.5)
end

local function backdropFrame(f, w, h, info)
	local b = CreateFrame("Frame", nil, f, "BackdropTemplate")
	b:SetPoint("TOPLEFT")
	b:SetSize(w, h)
	info.bgFile = TEXTURES .. (info.bg or "white.tga")
	info.edgeFile = TEXTURES .. info.edge
	b:SetBackdrop(info)
	return b
end
cases["backdrop-pixel-border"] = function(f)
	local b = backdropFrame(f, 64, 32, { edge = "white.tga", edgeSize = 1 })
	b:SetBackdropColor(0.2, 0.2, 0.2, 0.5)
	b:SetBackdropBorderColor(1, 0.4, 0, 1)
end
cases["backdrop-edge-file"] = function(f)
	backdropFrame(f, 80, 48, { edge = "edge.tga", edgeSize = 16, insets = { left = 4, right = 4, top = 4, bottom = 4 } })
end
cases["backdrop-tiled-background"] = function(f)
	local b = backdropFrame(f, 40, 24, { bg = "tile.tga", tile = true, tileSize = 16, edge = "white.tga", edgeSize = 1 })
	b:SetBackdropBorderColor(0, 0, 0, 0)
end

-- UI scales of a 1080, 1152 and 1440 pixel high screen on the 768 unit canvas.
for height, scale in pairs({ [1080] = 1080 / 768, [1152] = 1.5, [1440] = 1.875 }) do
	cases["snap-line-" .. height] = function(f)
		local s = scaled(f, scale)
		for i = 0, 7 do solid(s, 0, (4 * i + i * 0.13) / scale, 16 / scale, 1 / scale, 1, 1, 1, 1) end
	end
	cases["snap-texture-" .. height] = function(f)
		texture(scaled(f, scale), "noise.tga", 2.3 / scale, 3.4 / scale, 32 / scale, 32 / scale)
	end
	cases["snap-border-" .. height] = function(f)
		local b = backdropFrame(scaled(f, scale), 50 / scale, 30 / scale, { edge = "white.tga", edgeSize = 1 / scale })
		b:SetPoint("TOPLEFT", 1.4 / scale, -2.3 / scale)
		b:SetBackdropColor(0, 0, 0, 1)
		b:SetBackdropBorderColor(1, 1, 1, 1)
	end
	cases["text-grid-" .. height] = function(f)
		local s = scaled(f, scale)
		for i, offset in ipairs({ 0, 0.3 }) do
			local text = s:CreateFontString(nil, "OVERLAY")
			text:SetFont(STANDARD_TEXT_FONT, 14, "")
			text:SetPoint("TOPLEFT", (4 + offset) / scale, -((i - 1) * 36 + 4 + offset) / scale)
			text:SetText("Illidan 1234")
		end
	end
end

cases["text-colour"] = function(f)
	local text = f:CreateFontString(nil, "OVERLAY")
	text:SetFont(STANDARD_TEXT_FONT, 40, "")
	text:SetPoint("TOPLEFT", 0, 0)
	text:SetTextColor(0.5, 0.75, 0.25)
	text:SetText("IHI")
end

-- ---- Cases for the real client: how it does these is not documented -------------------------------
-- UI scale 0.64 on a screen that is 1964 pixels high.
local UNIT = 1964 / 1200

cases["desaturate-weights"] = function(f)
	texture(f, "colours.tga", 0, 0, 64, 8):SetDesaturated(true)
	texture(f, "colours.tga", 0, 8, 64, 8):SetDesaturation(0.5)
	local t = texture(f, "colours.tga", 0, 16, 64, 8)
	t:SetDesaturated(true)
	t:SetVertexColor(1, 0.5, 0.25)
end
cases["blend-ALPHAKEY"] = function(f) texture(f, "noise-alpha.tga", 0, 0, 32, 32):SetBlendMode("ALPHAKEY") end
cases["alpha-vertex-and-region"] = function(f)
	local t = texture(f, "noise.tga", 0, 0, 32, 32)
	t:SetVertexColor(1, 1, 1, 0.5)
	t:SetAlpha(0.5)
end
cases["alpha-region-and-vertex"] = function(f)
	local t = texture(f, "noise.tga", 0, 0, 32, 32)
	t:SetAlpha(0.5)
	t:SetVertexColor(1, 1, 1, 0.5)
end
cases["gradient-then-vertex-colour"] = function(f)
	local t = solid(f, 0, 0, 64, 16, 1, 1, 1, 1)
	t:SetGradient("HORIZONTAL", CreateColor(1, 0, 0, 1), CreateColor(0, 0, 1, 1))
	t:SetVertexColor(1, 1, 0.5, 1)
end
cases["gradient-add"] = function(f)
	local t = solid(f, 0, 0, 64, 16, 1, 1, 1, 1)
	t:SetGradient("HORIZONTAL", CreateColor(1, 1, 1, 0), CreateColor(1, 1, 1, 0.5))
	t:SetBlendMode("ADD")
end
cases["missing-file"] = function(f) texture(f, "there-is-no-such-file", 0, 0, 32, 32) end

for name, size in pairs({ ["0.7"] = 22.4, ["0.4"] = 12.8, ["1.6"] = 52.4 }) do
	for _, filter in ipairs({ "LINEAR", "TRILINEAR", "NEAREST" }) do
		cases["filter-" .. filter .. "-" .. name] = function(f) texture(f, "smooth.tga", 0, 0, size, size, nil, nil, nil, filter) end
	end
	cases["filter-default-" .. name] = function(f) texture(f, "smooth.tga", 0, 0, size, size) end
end
cases["rotated-30"] = function(f) texture(f, "smooth.tga", 8, 8, 32, 32):SetRotation(math.rad(30)) end
cases["not-snapped"] = function(f)
	local t = texture(f, "noise.tga", 2.3, 3.4, 32, 32)
	t:SetSnapToPixelGrid(false)
	t:SetTexelSnappingBias(0)
end
cases["texel-bias"] = function(f)
	local t = texture(f, "noise.tga", 2.3, 3.4, 33, 33)
	t:SetTexelSnappingBias(1)
end

local WIDTHS = { 0.2, 0.5, 0.75, 1, 1.25, 1.5, 2 }
local function widths(f, setup)
	local s = scaled(f, UNIT)
	for i, size in ipairs(WIDTHS) do
		for copy = 0, 3 do
			setup(solid(s, copy * 8, (i - 1) * 6 + copy * 0.17, 6, size, 1, 1, 1, 1))
			setup(solid(s, 34 + (i - 1) * 6 + copy * 0.17, copy * 8, size, 6, 1, 1, 1, 1))
		end
	end
end
cases["widths-snapped"] = function(f) widths(f, function() end) end
cases["widths-not-snapped"] = function(f)
	widths(f, function(t)
		t:SetSnapToPixelGrid(false)
		t:SetTexelSnappingBias(0)
	end)
end
for _, thickness in ipairs({ 1, 2, 4 }) do
	cases["line-" .. thickness] = function(f)
		local s = scaled(f, UNIT)
		for _, ends in ipairs({ { 2, 4, 36, 4 }, { 4, 8, 4, 36 }, { 10, 10, 36, 36 }, { 10, 30, 36, 14 } }) do
			local line = s:CreateLine(nil, "ARTWORK")
			line:SetColorTexture(1, 1, 1, 1)
			line:SetThickness(thickness)
			line:SetStartPoint("TOPLEFT", s, ends[1], -ends[2])
			line:SetEndPoint("TOPLEFT", s, ends[3], -ends[4])
		end
	end
end
cases["clip-children"] = function(f)
	local clip = CreateFrame("Frame", nil, scaled(f, UNIT))
	clip:SetPoint("TOPLEFT", 3.3, -4.4)
	clip:SetSize(20.3, 15.6)
	clip:SetClipsChildren(true)
	texture(clip, "noise.tga", -4, -4, 40, 40)
end

for _, size in ipairs({ 0.5, 1, 2 }) do
	cases["backdrop-unit-edge-" .. size] = function(f)
		local s = scaled(f, UNIT)
		for i = 0, 3 do
			local b = backdropFrame(s, 40.3, 15.7, { edge = "white.tga", edgeSize = size })
			b:SetPoint("TOPLEFT", 2 + i * 45.21, -2 - i * 0.29)
			b:SetBackdropColor(0.1, 0.1, 0.1, 0.8)
			b:SetBackdropBorderColor(1, 0.4, 0, 1)
		end
	end
end
cases["backdrop-unit-edge-file"] = function(f)
	backdropFrame(scaled(f, UNIT), 80, 48, { edge = "edge.tga", edgeSize = 12, insets = { left = 3, right = 3, top = 3, bottom = 3 } })
end
cases["backdrop-unit-tiled"] = function(f)
	backdropFrame(scaled(f, UNIT), 60, 40, { bg = "tile.tga", tile = true, tileSize = 16, edge = "white.tga", edgeSize = 1 })
end

for _, value in ipairs({ 0.3, 1, 33.3, 50.5, 99.7 }) do
	cases["statusbar-unit-" .. value] = function(f) bar(scaled(f, UNIT), 61, 10, value) end
end
for _, style in ipairs({ "Standard", "StandardNoRangeFill", "Center", "Reverse" }) do
	cases["statusbar-style-" .. style] = function(f)
		bar(f, 64, 16, 40, function(b) b:SetFillStyle(Enum.StatusBarFillStyle[style]) end)
	end
end
cases["statusbar-rotated"] = function(f)
	bar(f, 16, 64, 60, function(b)
		b:SetOrientation("VERTICAL")
		b:SetRotatesTexture(true)
	end)
end
cases["statusbar-colour-file"] = function(f)
	bar(scaled(f, UNIT), 61, 10, 37, function(b)
		b:SetStatusBarTexture(TEXTURES .. "white.tga")
		b:SetStatusBarColor(0.2, 0.8, 0.4, 0.5)
	end)
end

cases["slice-unit-stretched"] = function(f) sliced(scaled(f, UNIT), 0, 0, 100, 60, Mode.Stretched) end
cases["slice-unit-tiled"] = function(f) sliced(scaled(f, UNIT), 0, 0, 100, 60, Mode.Tiled) end
cases["slice-unit-small-default"] = function(f) sliced(scaled(f, UNIT), 0, 0, 100, 18, Mode.Stretched) end
cases["slice-unit-small-slice"] = function(f) sliced(scaled(f, UNIT), 0, 0, 100, 18, Mode.Stretched, Shrink and Shrink.Slice) end
cases["slice-cropped"] = function(f) sliced(f, 0, 0, 100, 60, Mode.Stretched):SetTexCoord(0, 0.5, 0, 0.5) end

local function masked(f, w, h, wrap, place)
	local t = texture(f, "noise.tga", 0, 0, w, h)
	local mask = f:CreateMaskTexture()
	mask:SetTexture(TEXTURES .. "ramp-alpha.tga", wrap, wrap)
	place(mask)
	t:AddMaskTexture(mask)
	return t
end
local function cover(x, y, w, h)
	return function(mask)
		mask:SetPoint("TOPLEFT", x, -y)
		mask:SetSize(w, h)
	end
end
cases["mask-clamp"] = function(f) masked(f, 32, 32, "CLAMP", cover(8, 8, 16, 16)) end
cases["mask-default-wrap"] = function(f) masked(f, 32, 32, nil, cover(8, 8, 16, 16)) end
cases["mask-white"] = function(f) masked(f, 32, 32, "CLAMPTOWHITE", cover(4, 4, 24, 24)) end
cases["mask-black"] = function(f) masked(f, 32, 32, "CLAMPTOBLACK", cover(8, 8, 16, 16)) end
cases["mask-white-sliced"] = function(f)
	local t = texture(f, "noise.tga", 0, 0, 32, 32)
	local mask = f:CreateMaskTexture()
	mask:SetTexture(TEXTURES .. "hole.tga", "CLAMPTOWHITE", "CLAMPTOWHITE")
	mask:SetTextureSliceMargins(4, 4, 4, 4)
	cover(4, 6, 24, 20)(mask)
	t:AddMaskTexture(mask)
end
cases["mask-two"] = function(f)
	local t = masked(f, 32, 32, "CLAMPTOBLACKADDITIVE", cover(0, 0, 24, 32))
	local mask = f:CreateMaskTexture()
	mask:SetTexture(TEXTURES .. "white.tga", "CLAMPTOBLACKADDITIVE", "CLAMPTOBLACKADDITIVE")
	cover(8, 8, 24, 12)(mask)
	t:AddMaskTexture(mask)
end
cases["mask-unit"] = function(f) masked(scaled(f, UNIT), 32, 32, "CLAMPTOBLACKADDITIVE", cover(3.3, 4.4, 20, 20)) end

-- ---- Text ------------------------------------------------------------------------------------------
local FACES = { FRIZQT = [[Fonts\FRIZQT__.TTF]], ARIALN = [[Fonts\ARIALN.TTF]] }
local function write(f, face, size, flags, message, setup)
	local text = f:CreateFontString(nil, "OVERLAY")
	text:SetFont(FACES[face], size, flags)
	text:SetPoint("TOPLEFT", 4 / UNIT, -4 / UNIT)
	if setup then setup(text) end
	text:SetText(message)
	return text
end
local function outlineName(flags) return flags == "" and "plain" or flags:gsub(",", "-") end
for face in pairs(FACES) do
	for _, flags in ipairs({ "", "OUTLINE", "THICKOUTLINE" }) do
		for _, size in ipairs({ 9, 10, 12, 14, 18, 24 }) do
			cases[("text-%s-%s-%d"):format(face, outlineName(flags), size)] = function(f)
				write(scaled(f, UNIT), face, size, flags, "Quick Wave 012")
			end
		end
	end
	for _, flags in ipairs({ "MONOCHROME", "MONOCHROME,OUTLINE" }) do
		cases[("text-%s-%s-12"):format(face, outlineName(flags))] = function(f)
			write(scaled(f, UNIT), face, 12, flags, "Quick Wave 012")
		end
	end
end
for _, offset in ipairs({ 1, 2 }) do
	for _, alpha in ipairs({ 1, 0.5 }) do
		cases[("text-shadow-%d-%s"):format(offset, alpha)] = function(f)
			write(scaled(f, UNIT), "FRIZQT", 12, "", "Quick Wave 012", function(text)
				text:SetShadowOffset(offset, -offset)
				text:SetShadowColor(0, 0, 0, alpha)
				text:SetTextColor(1, 0.82, 0)
			end)
		end
	end
end
cases["text-shadow-outline"] = function(f)
	write(scaled(f, UNIT), "FRIZQT", 12, "OUTLINE", "Quick Wave 012", function(text)
		text:SetShadowOffset(2, -2)
		text:SetShadowColor(1, 0, 0, 1)
	end)
end
cases["text-alpha-outline"] = function(f) write(scaled(f, UNIT), "FRIZQT", 14, "OUTLINE", "Quick Wave 012"):SetAlpha(0.5) end
for _, justify in ipairs({ "LEFT", "CENTER", "RIGHT" }) do
	cases["text-justify-" .. justify] = function(f)
		local s = scaled(f, UNIT)
		for i, flags in ipairs({ "", "OUTLINE" }) do
			write(s, "FRIZQT", 12, flags, "Wave 01", function(text)
				text:ClearAllPoints()
				text:SetPoint("TOPLEFT", 2, -2 - (i - 1) * 32)
				text:SetSize(90, 30)
				text:SetJustifyH(justify)
				text:SetJustifyV(({ LEFT = "TOP", CENTER = "MIDDLE", RIGHT = "BOTTOM" })[justify])
			end)
		end
	end
end
cases["text-centred-on-point"] = function(f)
	local s = scaled(f, UNIT)
	for i, message in ipairs({ "12", "123", "Wave 01", "Quick" }) do
		write(s, "FRIZQT", 11, "OUTLINE", message, function(text)
			text:ClearAllPoints()
			text:SetPoint("CENTER", s, "TOPLEFT", 40, -i * 16)
		end)
	end
end
cases["text-too-long"] = function(f)
	local s = scaled(f, UNIT)
	for i, wrap in ipairs({ true, false }) do
		write(s, "FRIZQT", 12, "", "Quick Wave 0123456789", function(text)
			text:SetPoint("TOPLEFT", 2, -2 - (i - 1) * 18)
			text:SetSize(80, 12)
			text:SetWordWrap(wrap)
		end)
	end
end
cases["text-wrapped"] = function(f)
	write(scaled(f, UNIT), "FRIZQT", 12, "", "Quick Wave 0123456789 brown fox jumps over", function(text)
		text:SetWidth(100)
		text:SetSpacing(3)
		text:SetJustifyH("LEFT")
	end)
end
cases["text-subpixel"] = function(f)
	for i = 0, 7 do
		write(f, "FRIZQT", 20, "", "Wave", function(text) text:SetPoint("TOPLEFT", 4 + i * 72 + i / 8, -4 - i / 8) end)
	end
end
cases["text-scaled-frame"] = function(f)
	write(scaled(scaled(f, UNIT), 1.3), "FRIZQT", 12, "OUTLINE", "Quick Wave 012")
end
cases["text-markup"] = function(f)
	write(scaled(f, UNIT), "FRIZQT", 12, "", "|cffff4400Red|r W|TInterface\\AddOns\\" .. addonName .. "\\Textures\\tile.tga:12:12|t|cff00ff98Green|r")
end

-- ---- The page: markers in the corners tell tools/render-card.mjs where it is ----------------------
-- Read by the runner: the case, a tab, "drawn" or an error.
RenderConformanceReport = {}
local failures = 0
local function report(id, message)
	if message ~= "drawn" then failures = failures + 1 end
	table.insert(RenderConformanceReport, "##CASE\t" .. id .. "\t" .. message)
end

local pages = {}
for number, dots in ipairs(layout.pages) do
	local page = CreateFrame("Frame", nil, root)
	page:SetAllPoints()
	page:SetShown(number == 1)
	pages[number] = page
	for _, dot in ipairs(dots) do solid(page, dot[1], dot[2], 4, 4, dot[3], dot[3], dot[3], 1) end
end

local function build()
	for _, cell in ipairs(layout.cells) do
		local f = CreateFrame("Frame", nil, pages[cell.page])
		f:SetPoint("TOPLEFT", cell.x, -cell.y)
		f:SetSize(cell.w, cell.h)
		local ok, message = pcall(cases[cell.id] or error, f)
		report(cell.id, ok and "drawn" or tostring(message or "no such case"))
		cases[cell.id] = nil
	end
	for id in pairs(cases) do report(id, "the runner does not check this case") end
	table.insert(RenderConformanceReport, "##DONE")
end

if not layout.command then return build() end

root:Hide()
table.insert(UISpecialFrames, layout.name) -- closes on Escape
_G["SLASH_" .. layout.name:upper() .. "1"] = layout.command
SlashCmdList[layout.name:upper()] = function(message)
	local number = tonumber(message)
	if number and not pages[number] then return print(("%s has %d page(s)"):format(layout.command, #pages)) end
	if root:IsShown() and (not number or pages[number]:IsShown()) then return root:Hide() end
	if #RenderConformanceReport == 0 then
		build()
		if failures > 0 then
			print(("Render card: %d cases could not be drawn:"):format(failures))
			for _, line in ipairs(RenderConformanceReport) do
				if line:find("^##CASE") and not line:find("\tdrawn$") then print((line:gsub("^##CASE\t", ""))) end
			end
		end
	end
	for i, page in ipairs(pages) do page:SetShown(i == (number or 1)) end
	root:Show()
end
