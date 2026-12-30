// What every case of RenderConformance/Card.lua has to look like, and how we know.
//
// `documented` cases follow a specification or Blizzard's own documentation. `inferred` cases follow
// from observations of the client that are not written down by Blizzard. `measured` cases follow from this
// very card in the client, 12.2.0.71601 (tests/render/reference). For `open` cases nobody has
// told us the rule: Mecha has to draw something, and tools/render-card.mjs compares it with the client.
import { images } from "./textures.mjs";
import { BACKGROUND, blend, desaturated, linear, mix, nearest, sample, sliceCoordinate } from "./reference.mjs";

const EVIDENCE = {
	bytes: "Colours are 0 to 1 of a display byte: SetColorTexture(0.5, 0.5, 0.5) is the 808080 of the colour picker and of |cff808080",
	blend: "The author's measurement in game: white at 10 to 90% over 26,26,26 is 48,71,94,117,140,163,186,209,232, so stored bytes are blended",
	decode: "The runner encodes the file, the pixels are known. A texture drawn at its own size gives its own texels",
	s3tc: "S3 texture compression as specified by EXT_texture_compression_s3tc",
	texcoord: "warcraft.wiki.gg TextureBase:SetTexCoord: 0,0 is the top left and 1,1 the bottom right of the file",
	filter: "warcraft.wiki.gg TextureBase:SetTexture: LINEAR is bilinear, TRILINEAR also samples mipmaps, NEAREST does not filter",
	modulate: "warcraft.wiki.gg TextureBase:SetVertexColor multiplies the texture. Region alpha times frame alpha",
	gradient: "warcraft.wiki.gg TextureBase:SetGradient: from minColor at the left or bottom to maxColor at the right or top",
	mode: "warcraft.wiki.gg TextureBase:SetBlendMode: BLEND, DISABLE, ADD and MOD formulas",
	mask: "warcraft.wiki.gg MaskTexture: the mask's alpha multiplies the texture's. CLAMPTOBLACKADDITIVE is transparent outside",
	desaturate: "Measured: the grey is 0.299 red + 0.587 green + 0.114 blue, SetDesaturation mixes it in, and the vertex colour multiplies the result",
	opaque: "Measured: ALPHAKEY ignores the file's alpha, and DISABLE with a vertex alpha below 1 blends. Assumed: both do both",
	fillstart: "Measured: a fill shows the file from its left end, wherever the fill lies",
	fill: "Measured: the fill is a whole number of units long, and shows that part of the file from its left end",
	bias: "Measured: a sample moves 0.3 of the way to the middle of its texel. Only TRILINEAR uses mipmaps, at the logarithm of the scale",
	crop: "Measured: the margins lie inside the part that SetTexCoord chose",
	maskwhite: "Measured: with CLAMPTOWHITE and CLAMPTOBLACK, the texture is whole outside the mask",
	maskclamp: "Measured: without a wrap mode and with CLAMP, the mask's edge texels go on outside it",
	statusbar: "Blizzard's health bar art shows its right end only on a full bar: the fill is cut, not squeezed",
	margins: "SimpleTextureBaseAPIDocumentation.lua, SetTextureSliceMargins, and UITextureSliceMode in UITextureConstantsDocumentation.lua",
	shrink: "SimpleTextureBaseAPIDocumentation.lua, SetTextureSliceShrinkMode: Scale shrinks the whole texture uniformly, Slice keeps the corners at full size until they no longer fit. Defaults to Scale",
	shrinkScaled: "As SetTextureSliceShrinkMode. A margin texel is a unit of the region's scale (EllesmereUI_RoundedCorners.lua, observed in game)",
	tile: "warcraft.wiki.gg TextureBase:SetHorizTile and SetTexture wrap modes: the file repeats at its own size",
	backdrop: "The texture coordinates in Blizzard_SharedXML/Backdrop.lua",
	snap: "A Blizzard developer on warcraft.wiki.gg, SetSnapToPixelGrid: vertices are rounded to the nearest pixel. On by default (UI.xsd)",
	text: "Glyphs are drawn on the pixel grid, so moving text by part of a pixel does not blur it",
};

const cases = [];
const add = (id, w, h, evidence, expect, { basis = "documented", tolerance = 1 } = {}) =>
	cases.push({ id, w, h, basis, evidence: EVIDENCE[evidence], tolerance, expect: (x, y, inside, scale) => (inside ? expect(x, y, scale) : BACKGROUND) });
const check = (id, w, h, evidence, message, { basis = "documented" } = {}) =>
	cases.push({ id, w, h, basis, evidence: EVIDENCE[evidence], check: message });

const grey = (value) => [value, value, value];
const inferred = { basis: "inferred" };
const measured = { basis: "measured" };
const inside = (x, y, w, h) => x >= 0 && y >= 0 && x < w && y < h;
/** The file drawn at its own size with its top left at (left, top). */
const drawn = (file, { left = 0, top = 0, ...options } = {}) => (x, y) => {
	const image = images[file];
	return inside(x - left, y - top, image.width, image.height)
		? blend(nearest(image, x - left, y - top), BACKGROUND, options) : BACKGROUND;
};
/** The part x0..x1, y0..y1 of the file in texels, stretched over w by h pixels. */
const stretched = (file, w, h, [x0, x1, y0, y1], options) => (x, y) => {
	const u = (x + 0.5) / w, v = (y + 0.5) / h;
	return blend(sample(images[file], x0 + (x1 - x0) * u, y0 + (y1 - y0) * v, options), options?.under, options);
};

// ---- colours and alpha ------------------------------------------------------------------------
add("solid-ramp", 64, 8, "bytes", (x) => grey((x >> 2) * 17));
add("alpha-ramp", 72, 8, "blend", (x) => blend([255, 255, 255, 255], grey(26), { alpha: ((x >> 3) + 1) / 10 }));

// ---- files ------------------------------------------------------------------------------------
for (const file of ["tga32.tga", "tga32-bottom.tga", "tga32-rle.tga", "tga24.tga", "rgba.png", "rgb.png", "raw.blp", "palette.blp"]) {
	add(`decode-${file}`, 32, 32, "decode", drawn(file));
}
// Decoders round the two mixed colours of a block differently.
for (const file of ["dxt1.blp", "dxt3.blp", "dxt5.blp"]) add(`decode-${file}`, 32, 32, "s3tc", drawn(file), { tolerance: 3 });
add("decode-without-extension", 32, 32, "decode", drawn("tga32.tga"));
add("large-texture", 64, 32, "decode", drawn("large.tga", { left: -512, top: -128 }));

// ---- texture coordinates and filtering --------------------------------------------------------
const noise = images["noise.tga"];
add("crop", 16, 16, "texcoord", (x, y) => nearest(noise, x + 8, y + 4));
add("crop-mirrored", 32, 32, "texcoord", (x, y) => nearest(noise, 31 - x, y));
add("crop-rotated", 32, 32, "texcoord", (x, y) => nearest(noise, y, 31 - x));
add("crop-magnified", 64, 64, "texcoord", stretched("smooth.tga", 64, 64, [8, 24, 8, 24]), { tolerance: 2 });
add("set-rotation", 32, 32, "texcoord", (x, y) => nearest(noise, 31 - y, x), { tolerance: 2 });
add("magnified", 96, 64, "filter", stretched("smooth.tga", 96, 64, [0, 32, 0, 32]), { tolerance: 2 });
add("filter-linear-minified", 8, 8, "filter", stretched("noise.tga", 8, 8, [0, 32, 0, 32]), { tolerance: 2 });
// Mipmaps are made of rounded bytes.
add("filter-trilinear-minified", 8, 8, "filter", stretched("noise.tga", 8, 8, [0, 32, 0, 32], { lod: 2 }), { tolerance: 4 });
add("filter-nearest", 64, 64, "filter", (x, y) => nearest(noise, x / 2, y / 2));

// ---- tint, alpha, gradient, blend modes, masks ------------------------------------------------
add("vertex-colour", 32, 32, "modulate", drawn("noise.tga", { tint: [0.2, 0.5, 0.9] }));
add("alpha-product", 32, 32, "modulate", drawn("noise-alpha.tga", { alpha: 0.5 * 0.8 }), { tolerance: 2 });
add("gradient-horizontal", 64, 8, "gradient", (x) => {
	const at = (x + 0.5) / 64;
	return blend([255 * (1 - at), 255 * at, 51 + 153 * at, 255 * (1 - at)]);
});
add("gradient-vertical", 32, 32, "gradient", (x, y) => nearest(noise, x, y).map((v) => v * (1 - (y + 0.5) / 32)));
for (const mode of ["DISABLE", "BLEND", "ADD", "MOD"]) {
	add(`blend-${mode}`, 32, 32, mode === "DISABLE" ? "opaque" : "mode", drawn("noise-alpha.tga", { mode, tint: [0.8, 0.9, 1], alpha: 0.5 }), { tolerance: 2 });
}
add("desaturated", 32, 32, "desaturate", (x, y) => desaturated(nearest(noise, x, y)), measured);
add("mask", 32, 32, "mask", (x, y) => {
	const over = inside(x - 4, y - 4, 24, 24);
	return blend(nearest(noise, x, y), BACKGROUND, { alpha: over ? nearest(images["ramp-alpha.tga"], x - 4, y - 4)[3] / 255 : 0 });
});

// ---- status bars ------------------------------------------------------------------------------
const bar = images["bar.tga"];
add("statusbar", 64, 16, "statusbar", (x, y) => (x < 32 ? nearest(bar, x, y) : BACKGROUND), inferred);
add("statusbar-colour", 64, 16, "statusbar", (x, y) => (x < 48 ? blend(nearest(bar, x, y), BACKGROUND, { tint: [0.2, 0.8, 0.4] }) : BACKGROUND), inferred);
add("statusbar-reverse", 64, 16, "fillstart", (x, y) => (x >= 32 ? nearest(bar, x - 32, y) : BACKGROUND), measured);
add("statusbar-vertical", 64, 16, "statusbar", (x, y) => (y >= 8 ? nearest(bar, x, y) : BACKGROUND), inferred);

// ---- slices: rounded.tga is 64x64 with margins left 12, top 10, right 8, bottom 14 --------------
const MARGINS = { left: 12, top: 10, right: 8, bottom: 14 };
function slice(id, w, h, evidence, { size, tiled = false }, options) {
	add(id, w, h, evidence, (x, y) => {
		const u = sliceCoordinate(x, w, 64, MARGINS.left, MARGINS.right, size, tiled);
		const v = sliceCoordinate(y, h, 64, MARGINS.top, MARGINS.bottom, size, tiled);
		return blend(linear(images["rounded.tga"], u, v));
	}, { tolerance: 3, ...options });
}
slice("slice-stretched", 150, 90, "margins", { size: 1 });
slice("slice-tiled", 150, 90, "margins", { size: 1, tiled: true });
slice("slice-small-default", 150, 32, "shrink", { size: 0.5 });
slice("slice-small-tiled", 150, 32, "shrink", { size: 0.5, tiled: true });
slice("slice-small-scale", 150, 32, "shrink", { size: 0.5 });
slice("slice-small-slice", 150, 32, "shrink", { size: 1 });
slice("slice-tiny-slice", 60, 12, "shrink", { size: 0.5 });
slice("slice-scaled", 150, 90, "shrinkScaled", { size: 90 / 64 }, inferred);
slice("slice-scaled-small", 150, 33, "shrinkScaled", { size: 33 / 64, tiled: true }, inferred);

// ---- tiles ------------------------------------------------------------------------------------
const tile = images["tile.tga"];
add("tile-both", 40, 24, "tile", (x, y) => nearest(tile, x % 16, y % 16));
add("repeat-texcoord", 40, 24, "tile", (x, y) => nearest(tile, x % 16, y % 16));
add("tile-scaled", 80, 48, "tile", (x, y) => sample(tile, (x + 0.5) / 2, (y + 0.5) / 2, { edge: "repeat" }), { tolerance: 2 });

// ---- backdrops --------------------------------------------------------------------------------
add("backdrop-pixel-border", 64, 32, "backdrop", (x, y) => (inside(x - 1, y - 1, 62, 30) ? blend([51, 51, 51, 127.5]) : [255, 102, 0]));
// Backdrop.lua multiplies the number of tiles by the effective scale.
add("backdrop-tiled-background", 40, 24, "backdrop", (x, y, scale) =>
	sample(tile, (x + 0.5) * scale, (y + 0.5) * scale, { edge: "repeat" }), { tolerance: 2 });
{
	// Corners show texels 1 to 15 of their cell on 16 pixels. The left and right edge do across, and
	// down they repeat the cell. The top and bottom edges are the same, turned a quarter.
	const [W, H, E] = [80, 48, 16];
	const edge = images["edge.tga"];
	const cell = (index, across, down) => sample(edge, index * 16 + 1 + (across * 14) / E, down);
	const corner = (index, x, y) => cell(index, x + 0.5, 1 + ((y + 0.5) * 14) / E);
	const repeats = (length, scale) => Math.max(0, (length / E) * scale - 2 - 0.0625);
	const along = (at, length, scale) => 1 + ((at + 0.5) / (length - 2 * E)) * (repeats(length, scale) * 16 - 1);
	const nearSeam = (v) => v % 16 < 0.5 || v % 16 > 15.5;
	const strip = (index, across, v) => (nearSeam(v) ? null : cell(index, across + 0.5, v % 16));
	add("backdrop-edge-file", W, H, "backdrop", (x, y, scale) => {
		const [left, right, top, bottom] = [x < E, x >= W - E, y < E, y >= H - E];
		if ((top || bottom) && (left || right)) return corner(4 + (bottom ? 2 : 0) + (right ? 1 : 0), right ? x - W + E : x, bottom ? y - H + E : y);
		if (left) return strip(0, x, along(y - E, H, scale));
		if (right) return strip(1, x - W + E, along(y - E, H, scale));
		if (top || bottom) return strip(top ? 2 : 3, top ? y : y - H + E, along(W - E - 1 - x, W, scale));
		return [255, 255, 255];
	}, { tolerance: 3 });
}

// ---- the pixel grid at fractional UI scales -----------------------------------------------------
for (const height of [1080, 1152, 1440]) {
	add(`snap-line-${height}`, 16, 36, "snap", (x, y) =>
		(Array.from({ length: 8 }, (_, i) => Math.round(4 * i + i * 0.13)).includes(y) ? [255, 255, 255] : BACKGROUND));
	add(`snap-texture-${height}`, 40, 40, "snap", drawn("noise.tga", { left: 2, top: 3 }), { tolerance: 2 });
	add(`snap-border-${height}`, 56, 36, "snap", (x, y) => {
		if (!inside(x - 1, y - 2, 50, 30)) return BACKGROUND;
		return inside(x - 2, y - 3, 48, 28) ? [0, 0, 0] : [255, 255, 255];
	});
	// The two lines may round to neighbouring pixels, but must be the same picture.
	check(`text-grid-${height}`, 180, 72, "text", (pixel) => {
		let lit = 0;
		for (let y = 0; y < 36; y++) for (let x = 0; x < 180; x++) if (pixel(x, y)[0] !== BACKGROUND[0]) lit++;
		if (lit < 100) return `only ${lit} pixels of text`;
		const differing = (dx, dy) => {
			let count = 0;
			for (let y = 1; y < 34; y++) for (let x = 1; x < 178; x++) {
				const [a, b] = [pixel(x, y), pixel(x + dx, y + 36 + dy)];
				if (a.some((v, i) => v !== b[i])) count++;
			}
			return count;
		};
		const fewest = Math.min(differing(0, 0), differing(1, 0), differing(0, 1), differing(1, 1));
		return fewest ? `${fewest} pixels change when text moves by 0.3 pixels` : undefined;
	}, inferred);
}
check("text-colour", 90, 44, "bytes", (pixel) => {
	const expected = [127.5, 191.25, 63.75];
	let solid = 0;
	for (let y = 0; y < 44; y++) for (let x = 0; x < 90; x++) if (pixel(x, y).every((v, i) => Math.abs(v - expected[i]) <= 1)) solid++;
	return solid < 200 ? `only ${solid} pixels have the text colour ${expected.map(Math.round)}` : undefined;
});

// ---- open questions for the real client ---------------------------------------------------------
const UNIT = 1964 / 1200; // Pixels per unit at UI scale 0.64 on a screen that is 1964 pixels high, as in Card.lua.
const open = (id, w, h, question) => cases.push({ id, w: Math.ceil(w), h: Math.ceil(h), basis: "open", evidence: question, check: (pixel) => {
	for (let y = 0; y < h; y++) for (let x = 0; x < w; x++) if (pixel(x, y).some((v, i) => Math.abs(v - BACKGROUND[i]) > 8)) return undefined;
	return "nothing is drawn";
} });

open("desaturate-weights", 64, 24, "Weights of red, green and blue, and whether the tint comes after");
open("blend-ALPHAKEY", 32, 32, "ALPHAKEY: threshold or blend");
open("alpha-vertex-and-region", 32, 32, "SetVertexColor alpha and SetAlpha: product or the last one");
open("alpha-region-and-vertex", 32, 32, "SetVertexColor alpha and SetAlpha: product or the last one");
open("gradient-then-vertex-colour", 64, 16, "SetVertexColor after SetGradient: replaces or multiplies");
open("gradient-add", 64, 16, "Gradient alpha with ADD");
open("missing-file", 32, 32, "What a missing file looks like");
cases.at(-1).check = () => undefined;
for (const [name, size] of [["0.4", 13], ["0.7", 23], ["1.6", 53]]) {
	for (const filter of ["LINEAR", "TRILINEAR", "NEAREST", "default"]) open(`filter-${filter}-${name}`, size, size, "Filter and mipmap choice at this size");
}
open("rotated-30", 48, 48, "Edges and filtering of a rotated texture");
open("not-snapped", 40, 40, "A texture off the pixel grid");
open("texel-bias", 40, 40, "Texel snapping bias 1");
open("widths-snapped", 78 * UNIT, 46 * UNIT, "Pixels of a texture that is a fraction of a pixel wide");
open("widths-not-snapped", 78 * UNIT, 46 * UNIT, "As widths-snapped, without snapping");
for (const thickness of [1, 2, 4]) open(`line-${thickness}`, 42 * UNIT, 42 * UNIT, "Line thickness and edges");
open("clip-children", 28 * UNIT, 24 * UNIT, "Rounding of the clip rectangle");
for (const size of [0.5, 1, 2]) open(`backdrop-unit-edge-${size}`, 184 * UNIT, 22 * UNIT, "Pixels of a border that is not a whole number of pixels");
open("backdrop-unit-edge-file", 80 * UNIT, 48 * UNIT, "Filtering of a scaled border file");
open("backdrop-unit-tiled", 60 * UNIT, 40 * UNIT, "Filtering of a scaled tile");
for (const value of [0.3, 1, 33.3, 50.5, 99.7]) open(`statusbar-unit-${value}`, 61 * UNIT, 10 * UNIT, "Rounding of the fill");
cases.find((c) => c.id === "statusbar-unit-0.3").check = () => undefined;
for (const style of ["Standard", "StandardNoRangeFill", "Center", "Reverse"]) open(`statusbar-style-${style}`, 64, 16, "The part of the file that a fill style shows");
open("statusbar-rotated", 16, 64, "SetRotatesTexture");
open("statusbar-colour-file", 61 * UNIT, 10 * UNIT, "Rounding of the fill");
for (const [name, height] of [["stretched", 60], ["tiled", 60], ["small-default", 18], ["small-slice", 18]]) {
	open(`slice-unit-${name}`, 100 * UNIT, height * UNIT, "Size of a margin texel at a fractional scale");
}
open("slice-cropped", 100, 60, "Slice margins together with SetTexCoord");
open("mask-clamp", 32, 32, "Mask outside its own rectangle");
open("mask-default-wrap", 32, 32, "Mask outside its own rectangle");
open("mask-two", 32, 32, "Two masks on one texture");
add("mask-white", 32, 32, "maskwhite", (x, y) => {
	const over = inside(x - 4, y - 4, 24, 24);
	return blend(nearest(noise, x, y), BACKGROUND, { alpha: over ? nearest(images["ramp-alpha.tga"], x - 4, y - 4)[3] / 255 : 1 });
}, measured);
add("mask-white-sliced", 32, 32, "maskwhite", (x, y) => (inside(x - 5, y - 7, 22, 18) ? BACKGROUND : nearest(noise, x, y)), measured);
open("mask-black", 32, 32, "Mask outside its own rectangle, CLAMPTOBLACK");
open("mask-unit", 32 * UNIT, 32 * UNIT, "Rounding of the mask rectangle");

// ---- answers of the real client to open questions ----------------------------------------------
/** Gives an open case the rule that the client turned out to follow. The case keeps its place on the card. */
const answer = (id, evidence, expect, { tolerance = 2 } = {}) => {
	const c = cases.find((c) => c.id === id);
	delete c.check;
	Object.assign(c, { ...measured, evidence: EVIDENCE[evidence], tolerance, expect: (x, y) => { const colour = expect(x, y); return colour === undefined ? BACKGROUND : colour; } });
};
/** The part of the picture inside a box at the top left. */
const within = (w, h, expect) => (x, y) => (inside(x, y, w, h) ? expect(x, y) : undefined);

answer("desaturate-weights", "desaturate", within(64, 24, (x, y) => blend(desaturated(nearest(images["colours.tga"], x, y % 8), y >> 3 === 1 ? 0.5 : 1),
	BACKGROUND, { tint: y < 16 ? undefined : [1, 0.5, 0.25] })));
answer("blend-ALPHAKEY", "opaque", within(32, 32, drawn("noise-alpha.tga", { mode: "OPAQUE" })));
for (const [name, size] of [["0.4", 13], ["0.7", 22], ["1.6", 52]]) {
	const whole = [0, 32, 0, 32];
	const lod = Math.log2(32 / size);
	// Between two texels, rounding decides which of them the sample belongs to.
	const between = (at) => ((at + 0.5) * 32) % size === 0;
	const known = (expect) => within(size, size, (x, y) => (between(x) || between(y) ? null : expect(x, y)));
	for (const [filter, options] of Object.entries({ LINEAR: {}, default: {}, TRILINEAR: { lod } })) {
		answer(`filter-${filter}-${name}`, "bias", known(stretched("smooth.tga", size, size, whole, options)), { tolerance: 3 });
	}
	answer(`filter-NEAREST-${name}`, "filter", known((x, y) => nearest(images["smooth.tga"], ((x + 0.5) * 32) / size, ((y + 0.5) * 32) / size)));
}

const units = (length) => Math.round(length * UNIT);
for (const value of [0.3, 1, 33.3, 50.5, 99.7]) {
	const filled = Math.round((value / 100) * 61);
	answer(`statusbar-unit-${value}`, "fill", within(units(filled), units(10), stretched("bar.tga", units(filled), units(10), [0, (filled / 61) * 64, 0, 16])), { tolerance: 3 });
}
{
	// 40% of 64 units are 25.6.
	const [filled, from] = [26, { Standard: 0, Center: (64 - 26) / 2, Reverse: 64 - 26 }];
	for (const [style, left] of Object.entries(from)) {
		answer(`statusbar-style-${style}`, "fill", (x, y) => (inside(x - left, y, filled, 16) ? sample(bar, x - left + 0.5, y + 0.5) : undefined));
	}
	// 60% of 64 units are 38.4. The file is turned: its left end is at the bottom.
	answer("statusbar-rotated", "fill", (x, y) => (inside(x, y - 26, 16, 38) ? sample(bar, 64 - y - 0.5, x + 0.5) : undefined));
}

for (const [name, height, fits, tiled] of [["stretched", 60, 64], ["tiled", 60, 64, true], ["small-default", 18, 64], ["small-slice", 18, 24]]) {
	const [w, h] = [units(100), units(height)];
	const size = (height * UNIT) / fits; // All of these are too low for their margins or for the whole file.
	answer(`slice-unit-${name}`, "margins", within(w, h, (x, y) => blend(linear(images["rounded.tga"],
		sliceCoordinate(x, w, 64, MARGINS.left, MARGINS.right, size, tiled), sliceCoordinate(y, h, 64, MARGINS.top, MARGINS.bottom, size, tiled)))), { tolerance: 6 });
}
answer("slice-cropped", "crop", within(100, 60, (x, y) => blend(linear(images["rounded.tga"],
	sliceCoordinate(x, 100, 32, MARGINS.left, MARGINS.right, 1), sliceCoordinate(y, 60, 32, MARGINS.top, MARGINS.bottom, 1)))), { tolerance: 3 });

/** The noise texture under masks. A mask is a file at left, top with a size. */
const maskedBy = (...masks) => within(32, 32, (x, y) => {
	const alpha = masks.map(([file, left, top, w, h, edge]) => {
		if (edge !== "clamp" && !inside(x - left, y - top, w, h)) return edge === "black" ? 0 : 1;
		const mask = images[file];
		return linear(mask, ((x + 0.5 - left) * mask.width) / w, ((y + 0.5 - top) * mask.height) / h, edge)[3] / 255;
	});
	return blend(nearest(noise, x, y), BACKGROUND, { alpha: alpha.reduce((a, b) => a * b) });
});
for (const wrap of ["clamp", "default-wrap"]) answer(`mask-${wrap}`, "maskclamp", maskedBy(["ramp-alpha.tga", 8, 8, 16, 16, "clamp"]));
answer("mask-black", "maskwhite", maskedBy(["ramp-alpha.tga", 8, 8, 16, 16, "opaque"]));
answer("mask-two", "mask", maskedBy(["ramp-alpha.tga", 0, 0, 24, 32, "black"], ["white.tga", 8, 8, 24, 12, "black"]));

// ---- text -------------------------------------------------------------------------------------
const line = (size, letters = 14) => [size * UNIT * 0.68 * letters + 12, size * UNIT * 1.2 + 10];
const TEXT = "Glyph shapes, advances and outline";
for (const face of ["FRIZQT", "ARIALN"]) {
	for (const flags of ["plain", "OUTLINE", "THICKOUTLINE"]) for (const size of [9, 10, 12, 14, 18, 24]) open(`text-${face}-${flags}-${size}`, ...line(size), TEXT);
	for (const flags of ["MONOCHROME", "MONOCHROME-OUTLINE"]) open(`text-${face}-${flags}-12`, ...line(12), TEXT);
}
for (const offset of [1, 2]) for (const alpha of [1, 0.5]) open(`text-shadow-${offset}-${alpha}`, ...line(12), "Rounding of the shadow offset");
open("text-shadow-outline", ...line(12), "Whether the shadow includes the outline");
open("text-alpha-outline", ...line(14), "Whether the outline shows through translucent text");
for (const justify of ["LEFT", "CENTER", "RIGHT"]) open(`text-justify-${justify}`, 96 * UNIT, 66 * UNIT, "Rounding of the text position, and the outline's room");
open("text-centred-on-point", 80 * UNIT, 74 * UNIT, "Rounding of the text position");
open("text-too-long", 90 * UNIT, 36 * UNIT, "Where the dots begin");
open("text-wrapped", 106 * UNIT, 66 * UNIT, "Line breaks and spacing");
open("text-subpixel", 590, 34, "Rounding of the text position");
open("text-scaled-frame", ...line(15.6), "Font size in a scaled frame");
open("text-markup", ...line(12, 12), "Inline textures");

export { cases };
