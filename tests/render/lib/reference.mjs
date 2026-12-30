// A small software renderer: what the GPU has to produce, in display bytes.

export const BACKGROUND = [24, 40, 64];

const mod = (value, size) => ((value % size) + size) % size;
const clamp = (value, low, high) => Math.min(high, Math.max(low, value));

/** Texel at whole coordinates. Beyond the edge lies the edge texel, the other side with `repeat`, nothing with `black`, or `opaque` black. */
function texel({ width, height, pixels }, x, y, edge) {
	const outside = { black: [0, 0, 0, 0], opaque: [0, 0, 0, 255] }[edge];
	if (outside && (x < 0 || y < 0 || x >= width || y >= height)) return outside;
	const at = edge === "repeat" ? [mod(x, width), mod(y, height)] : [clamp(x, 0, width - 1), clamp(y, 0, height - 1)];
	const i = (at[1] * width + at[0]) * 4;
	return [pixels[i], pixels[i + 1], pixels[i + 2], pixels[i + 3]];
}

/** Bilinear sample at texel coordinates (x, y), where texel n covers n to n + 1. */
export function linear(image, x, y, edge = "clamp") {
	const [left, top] = [Math.floor(x - 0.5), Math.floor(y - 0.5)];
	const [fx, fy] = [x - 0.5 - left, y - 0.5 - top];
	const corners = [[0, 0, (1 - fx) * (1 - fy)], [1, 0, fx * (1 - fy)], [0, 1, (1 - fx) * fy], [1, 1, fx * fy]];
	const out = [0, 0, 0, 0];
	for (const [dx, dy, weight] of corners) {
		if (weight) texel(image, left + dx, top + dy, edge).forEach((v, i) => (out[i] += v * weight));
	}
	return out;
}

/** What the client samples instead of (x, y): the point moves towards the middle of its texel. */
const towardsMiddle = (at, bias) => at + bias * (Math.floor(at) + 0.5 - at);

/**
 * Bilinear sample as the client takes it, with its default texel snapping bias. With a `lod` above 0,
 * the two nearest mipmaps are mixed.
 */
export function sample(image, x, y, { edge, bias = 0.3, lod = 0 } = {}) {
	const at = [towardsMiddle(x, bias), towardsMiddle(y, bias)];
	const level = (n) => linear(mipmap(image, n), at[0] / 2 ** n, at[1] / 2 ** n, edge);
	const low = Math.floor(Math.max(0, lod));
	const part = Math.max(0, lod) - low;
	return part ? mix(level(low), level(low + 1), part) : level(low);
}

export const mix = (a, b, part) => a.map((v, i) => v + (b[i] - v) * part);

export const nearest = (image, x, y) => texel(image, Math.floor(x), Math.floor(y));

const mipmaps = new Map();
/** The image at half its size, `levels` times: what a mipmap holds. */
function mipmap(image, levels) {
	const made = mipmaps.get(image) ?? mipmaps.set(image, []).get(image);
	return (made[levels] ??= halved(image, levels));
}
function halved(image, levels) {
	for (; levels > 0; levels--) {
		const [width, height] = [image.width / 2, image.height / 2];
		const pixels = new Float64Array(width * height * 4);
		for (let y = 0; y < height; y++) for (let x = 0; x < width; x++) pixels.set(linear(image, x * 2 + 1, y * 2 + 1), (y * width + x) * 4);
		image = { width, height, pixels };
	}
	return image;
}

/** Grey by `amount`, 0 to 1. The alpha stays. */
export const desaturated = ([r, g, b, a], amount = 1) =>
	[...mix([r, g, b], Array(3).fill(0.299 * r + 0.587 * g + 0.114 * b), amount), a];

/** Draw a colour over what is there. Alpha is 0 to 1 on top of the colour's own alpha. */
export function blend([r, g, b, a], under = BACKGROUND, { mode = "BLEND", tint = [1, 1, 1], alpha = 1 } = {}) {
	const source = [r, g, b].map((v, i) => v * tint[i]);
	const opacity = (a / 255) * alpha;
	return source.map((v, i) => {
		if (mode === "OPAQUE") return v;
		if (mode === "ADD") return Math.min(255, under[i] + v * opacity);
		if (mode === "MOD") return (under[i] * v) / 255;
		return v * opacity + under[i] * (1 - opacity);
	});
}

/**
 * Where a pixel of a nine slice region lies in its source, on one axis. `size` is the pixels of one
 * texel of the margins. A tile spans its whole size on screen, but shows its part of the source from
 * the middle of the first texel to the middle of the last.
 */
export function sliceCoordinate(pixel, length, source, near, far, size, tiled) {
	const at = pixel + 0.5;
	size = Math.min(size, length / (near + far));
	if (at < near * size) return at / size;
	if (at > length - far * size) return source - (length - at) / size;
	const [offset, inner] = [at - near * size, length - (near + far) * size];
	const texels = source - near - far;
	if (!tiled) return near + (offset * texels) / inner;
	const position = mod(offset / size, texels);
	return near + 0.5 + (position * (texels - 1)) / texels;
}
