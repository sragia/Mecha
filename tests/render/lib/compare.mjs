// Compares cells of the card with their expected pixels or with another picture, in display bytes (sRGB) or in the
// Display P3 bytes of a macOS screenshot.

const same = (colour) => colour;
const RIM = 2; // Pixels around a cell that must stay empty.

/** The pixels of a cell that are wrong, and the worst of them. `expected` may return null for pixels it does not know. */
function difference({ w, h }, pixel, expected, tolerance) {
	let [wrong, total, worst] = [0, 0, { by: 0 }];
	for (let y = -RIM; y < h + RIM; y++) for (let x = -RIM; x < w + RIM; x++) {
		const want = expected(x, y);
		if (!want) continue;
		const actual = pixel(x, y);
		const by = Math.max(...actual.map((v, i) => Math.abs(v - want[i])));
		total++;
		if (by > tolerance) wrong++;
		if (by > worst.by) worst = { by, x, y, actual, expected: want };
	}
	return { wrong, total, worst, tolerance };
}

/** Compares a cell with what is known about it. `scale` is the effective scale of the card, whose unit is one pixel.
 * Returns a message, or undefined when it is right. */
export function compareCell(c, pixel, { scale = 1, slack = 0, encode = same, decode = same } = {}) {
	if (c.check) return c.check((x, y) => decode(pixel(x, y)));
	const inside = (x, y) => x >= 0 && y >= 0 && x < c.w && y < c.h;
	const { wrong, total, worst, tolerance } = difference(c, pixel, (x, y) => {
		const colour = c.expect(x, y, inside(x, y), scale);
		return colour && encode(colour);
	}, c.tolerance + slack);
	if (!wrong) return undefined;
	const list = (colour) => decode(colour).map((v) => Math.round(v)).join(",");
	return `${wrong} of ${total} pixels are off by more than ${tolerance}. The worst is ${worst.x},${worst.y}: ` +
		`${list(worst.actual)} instead of ${list(worst.expected)}`;
}

/** Compares a cell with the same cell in another picture. */
export const comparePictures = (c, pixel, other, tolerance) => difference(c, pixel, other, tolerance);

const linear = Float64Array.from({ length: 256 }, (_, v) => toLinear(v / 255));
function toLinear(v) {
	return v <= 0.04045 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4;
}
const toByte = (v) => {
	const clamped = Math.min(1, Math.max(0, v));
	return 255 * (clamped <= 0.0031308 ? clamped * 12.92 : 1.055 * clamped ** (1 / 2.4) - 0.055);
};
const convert = (rows) => (colour) => {
	const [r, g, b] = colour.map((v) => (Number.isInteger(v) ? linear[v] : toLinear(v / 255)));
	return rows.map(([x, y, z]) => toByte(x * r + y * g + z * b));
};
/** Both spaces have the same white and transfer curve and differ in their primaries (SMPTE EG 432-1 and IEC 61966-2-1). */
export const srgbToP3 = convert([[0.8224619687, 0.1775380313, 0], [0.0331941989, 0.9668058011, 0], [0.0170826307, 0.0723974407, 0.9105199286]]);
export const p3ToSrgb = convert([[1.2249401763, -0.2249401763, 0], [-0.0420569547, 1.0420569547, 0], [-0.0196375546, -0.0786360456, 1.0982736002]]);
