// The textures of the test card: their pixels are computed here, so the runner knows them without
// decoding anything, and encoded as the formats that addons and the client use.
import { deflateSync } from "node:zlib";

/** An image is { width, height, pixels }, pixels being RGBA bytes from the top left. */
function image(width, height, colour) {
	const pixels = new Uint8ClampedArray(width * height * 4);
	for (let y = 0; y < height; y++) for (let x = 0; x < width; x++) pixels.set(colour(x, y), (y * width + x) * 4);
	return { width, height, pixels };
}

function random(seed) {
	return () => {
		seed = (seed + 0x6d2b79f5) | 0;
		let t = Math.imul(seed ^ (seed >>> 15), 1 | seed);
		t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
		return ((t ^ (t >>> 14)) >>> 0) / 2 ** 32;
	};
}

const noise = (seed, alpha) => {
	const next = random(seed);
	const byte = () => Math.floor(next() * 256);
	return image(32, 32, () => [byte(), byte(), byte(), alpha ? byte() : 255]);
};

const smooth = (phase, width = 32, height = 32) => image(width, height, (x, y) => [
	128 + 100 * Math.sin((x + phase) / 4), 128 + 100 * Math.cos((y + phase) / 5), (x + y) * 4, 255]);

// ---- TGA --------------------------------------------------------------------------------------

function tga({ width, height, pixels }, { bits = 32, bottomUp = false, rle = false } = {}) {
	const header = Buffer.alloc(18);
	header[2] = rle ? 10 : 2;
	header.writeUInt16LE(width, 12);
	header.writeUInt16LE(height, 14);
	header[16] = bits;
	header[17] = (bits === 32 ? 8 : 0) | (bottomUp ? 0 : 0x20);
	const texels = [];
	for (let row = 0; row < height; row++) {
		const y = bottomUp ? height - 1 - row : row;
		for (let x = 0; x < width; x++) {
			const [r, g, b, a] = pixels.subarray((y * width + x) * 4);
			texels.push(Buffer.from(bits === 32 ? [b, g, r, a] : [b, g, r]));
		}
	}
	if (!rle) return Buffer.concat([header, ...texels]);
	// Alternate raw packets with runs wherever texels repeat, within a row.
	const out = [header];
	for (let start = 0; start < texels.length; start += width) {
		const row = texels.slice(start, start + width);
		for (let i = 0; i < row.length; ) {
			let run = 1;
			while (i + run < row.length && run < 128 && row[i + run].equals(row[i])) run++;
			if (run > 1) out.push(Buffer.from([0x80 | (run - 1)]), row[i]);
			else {
				while (i + run < row.length && run < 128 && !(row[i + run + 1]?.equals(row[i + run]))) run++;
				out.push(Buffer.from([run - 1]), ...row.slice(i, i + run));
			}
			i += run;
		}
	}
	return Buffer.concat(out);
}

// ---- PNG --------------------------------------------------------------------------------------

const CRC = Array.from({ length: 256 }, (_, n) => {
	for (let k = 0; k < 8; k++) n = n & 1 ? 0xedb88320 ^ (n >>> 1) : n >>> 1;
	return n >>> 0;
});

function chunk(type, data) {
	const body = Buffer.concat([Buffer.from(type, "latin1"), data]);
	const crc = body.reduce((c, byte) => CRC[(c ^ byte) & 255] ^ (c >>> 8), 0xffffffff) ^ 0xffffffff;
	const length = Buffer.alloc(4), end = Buffer.alloc(4);
	length.writeUInt32BE(data.length);
	end.writeUInt32BE(crc >>> 0);
	return Buffer.concat([length, body, end]);
}

function png({ width, height, pixels }, { alpha = true } = {}) {
	const header = Buffer.alloc(13);
	header.writeUInt32BE(width, 0);
	header.writeUInt32BE(height, 4);
	header[8] = 8;
	header[9] = alpha ? 6 : 2;
	const rows = [];
	for (let y = 0; y < height; y++) {
		rows.push(Buffer.from([0]));
		for (let x = 0; x < width; x++) rows.push(Buffer.from(pixels.subarray((y * width + x) * 4, (y * width + x) * 4 + (alpha ? 4 : 3))));
	}
	return Buffer.concat([Buffer.from([137, 80, 78, 71, 13, 10, 26, 10]), chunk("IHDR", header),
		chunk("IDAT", deflateSync(Buffer.concat(rows))), chunk("IEND", Buffer.alloc(0))]);
}

// ---- BLP2 -------------------------------------------------------------------------------------

function blp(width, height, { compression, alphaDepth, alphaType }, data, palette) {
	const header = Buffer.alloc(148 + 1024);
	header.write("BLP2", "latin1");
	header.writeUInt32LE(1, 4);
	header.set([compression, alphaDepth, alphaType, 0], 8);
	header.writeUInt32LE(width, 12);
	header.writeUInt32LE(height, 16);
	header.writeUInt32LE(header.length, 20);
	header.writeUInt32LE(data.length, 84);
	palette?.forEach(([r, g, b], i) => header.set([b, g, r, 0], 148 + i * 4));
	return Buffer.concat([header, data]);
}

const rawBlp = ({ width, height, pixels }) => {
	const data = Buffer.from(pixels);
	for (let i = 0; i < data.length; i += 4) [data[i], data[i + 2]] = [data[i + 2], data[i]];
	return blp(width, height, { compression: 3, alphaDepth: 8, alphaType: 8 }, data);
};

/** A palette image with 8 bit alpha, and the pixels it stands for. */
function paletteBlp() {
	const next = random(7);
	const palette = Array.from({ length: 256 }, () => [0, 0, 0].map(() => Math.floor(next() * 256)));
	const indices = Buffer.from(Array.from({ length: 1024 }, () => Math.floor(next() * 256)));
	const alpha = Buffer.from(Array.from({ length: 1024 }, () => Math.floor(next() * 256)));
	return {
		image: image(32, 32, (x, y) => [...palette[indices[y * 32 + x]], alpha[y * 32 + x]]),
		file: blp(32, 32, { compression: 1, alphaDepth: 8, alphaType: 8 }, Buffer.concat([indices, alpha]), palette),
	};
}

const expand565 = (c) => {
	const [r, g, b] = [c >> 11, (c >> 5) & 63, c & 31];
	return [(r << 3) | (r >> 2), (g << 2) | (g >> 4), (b << 3) | (b >> 2)];
};

/** Random DXT blocks, and the pixels they stand for by the S3TC specification. */
function dxtBlp(format) {
	const next = random(format);
	const int = (n) => Math.floor(next() * n);
	const blocks = [];
	const pixels = image(32, 32, () => [0, 0, 0, 255]);
	for (let by = 0; by < 8; by++) for (let bx = 0; bx < 8; bx++) {
		const alpha = Array(16).fill(255);
		if (format === 3) {
			const block = Buffer.alloc(8);
			for (let i = 0; i < 16; i++) {
				const value = int(16);
				block[i >> 1] |= value << ((i & 1) * 4);
				alpha[i] = value * 17;
			}
			blocks.push(block);
		} else if (format === 5) {
			const [a0, a1] = [int(256), int(256)];
			const table = [a0, a1];
			if (a0 > a1) for (let i = 1; i < 7; i++) table.push(((7 - i) * a0 + i * a1) / 7);
			else {
				for (let i = 1; i < 5; i++) table.push(((5 - i) * a0 + i * a1) / 5);
				table.push(0, 255);
			}
			let bits = 0n;
			for (let i = 0; i < 16; i++) {
				const index = int(8);
				bits |= BigInt(index) << BigInt(i * 3);
				alpha[i] = table[index];
			}
			const block = Buffer.alloc(8);
			block.writeBigUInt64LE((bits << 16n) | BigInt(a0) | (BigInt(a1) << 8n));
			blocks.push(block);
		}
		let [c0, c1] = [int(65536), int(65536)];
		// DXT1 has a transparent colour when c0 <= c1. Use both kinds of block there.
		if (format !== 1 && c0 < c1) [c0, c1] = [c1, c0];
		const [e0, e1] = [expand565(c0), expand565(c1)];
		const mix = (a, b) => e0.map((v, i) => (v * a + e1[i] * b) / (a + b));
		const table = c0 > c1 ? [e0, e1, mix(2, 1), mix(1, 2)] : [e0, e1, mix(1, 1), null];
		const block = Buffer.alloc(8);
		block.writeUInt16LE(c0, 0);
		block.writeUInt16LE(c1, 2);
		for (let i = 0; i < 16; i++) {
			const index = int(4);
			block[4 + (i >> 2)] |= index << ((i & 3) * 2);
			const colour = table[index];
			pixels.pixels.set(colour ? [...colour, alpha[i]] : [0, 0, 0, 0], ((by * 4 + (i >> 2)) * 32 + bx * 4 + (i & 3)) * 4);
		}
		blocks.push(block);
	}
	const alpha = { 1: [1, 0], 3: [8, 1], 5: [8, 7] }[format];
	return { image: pixels, file: blp(32, 32, { compression: 2, alphaDepth: alpha[0], alphaType: alpha[1] }, Buffer.concat(blocks)) };
}

// ---- the card ---------------------------------------------------------------------------------

const runs = image(32, 32, (x, y) => [(x >> 2) * 30, y * 8, x < 16 ? 200 : x * 7, y < 16 ? 255 : 120]);
const opaque = noise(1, false);
const translucent = noise(2, true);

/** An 8 cell border file: every cell has its own hue and a gradient in both directions. */
const edge = image(128, 16, (x, y) => [((x >> 4) * 36) % 256, 20 + (x & 15) * 14, 20 + y * 14, 255]);
const rounded = image(64, 64, (x, y) => {
	const [dx, dy] = [Math.max(12 - x - 0.5, x + 0.5 - 52, 0), Math.max(12 - y - 0.5, y + 0.5 - 52, 0)];
	return [90 + 2 * x, 60 + 3 * y, 128 + 100 * Math.sin((x + y) / 6), 255 * Math.min(1, Math.max(0, 12.5 - Math.hypot(dx, dy)))];
});

const all = {
	"tga32.tga": [runs, tga(runs)],
	"tga32-bottom.tga": [translucent, tga(translucent, { bottomUp: true })],
	"tga32-rle.tga": [runs, tga(runs, { rle: true, bottomUp: true })],
	"tga24.tga": [opaque, tga(opaque, { bits: 24 })],
	"rgba.png": [translucent, png(translucent)],
	"rgb.png": [opaque, png(opaque, { alpha: false })],
	"raw.blp": [translucent, rawBlp(translucent)],
	"noise.tga": [opaque, tga(opaque)],
	"noise-alpha.tga": [translucent, tga(translucent)],
	"smooth.tga": [smooth(3)],
	"tile.tga": [image(16, 16, (x, y) => [x * 16, y * 16, (x ^ y) * 12, 255])],
	"bar.tga": [image(64, 16, (x, y) => [40 + x * 3, 230 - y * 12, 100 + ((x * 7) % 60), 255])],
	"colours.tga": [image(64, 8, (x) => [...[[255, 0, 0], [0, 255, 0], [0, 0, 255], [255, 255, 0], [0, 255, 255], [255, 0, 255], [128, 128, 128], [200, 100, 50]][x >> 3], 255])],
	"white.tga": [image(4, 4, () => [255, 255, 255, 255])],
	"ramp-alpha.tga": [image(24, 24, (x) => [255, 255, 255, x * 11])],
	"hole.tga": [image(16, 16, (x, y) => [255, 255, 255, x % 15 && y % 15 ? 0 : 255])],
	"large.tga": [image(1024, 512, (x, y) => [x * 7, y * 5, (x >> 3) + (y >> 2), 255].map((v) => v & 255).with(3, 255))],
	"rounded.tga": [rounded],
	"edge.tga": [edge],
};
for (const [name, made] of Object.entries({ "palette.blp": paletteBlp(), "dxt1.blp": dxtBlp(1), "dxt3.blp": dxtBlp(3), "dxt5.blp": dxtBlp(5) })) {
	all[name] = [made.image, made.file];
}

export const images = Object.fromEntries(Object.entries(all).map(([name, [pixels]]) => [name, pixels]));
export const files = Object.fromEntries(Object.entries(all).map(([name, [pixels, file]]) => [name, file ?? tga(pixels)]));
