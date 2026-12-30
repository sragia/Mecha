#!/usr/bin/env node
// The render test card for the real client, on any screen of at least 2200x1300 pixels.
//
//   node tools/render-card.mjs write [folder]             Writes the addon (default tools/RenderCard, generated: do not edit).
//   node tools/render-card.mjs compare <screenshot.png>   Compares a screenshot of the card with what is known and with Mecha.
//        [--json] [--all] [--images <folder>] [--no-mecha]
//   node tools/render-card.mjs draw <out.png> [page] [3840x2160]   Draws the card in Mecha, as a screenshot of the client would show it.
//
// In the game: copy the folder to Interface/AddOns, start the client, type /rendercard (or /rendercard 2 for a second page),
// wait two seconds and take a picture of the whole screen (Cmd+Shift+3, or Win+PrtScn on Windows). Escape closes the card.
//
// --images writes the client's and Mecha's picture of each differing case next to each other. `compare` accepts PNG files in
// Display P3, as macOS writes them, and in sRGB. Exit code: 0 every documented and inferred case is as expected and Mecha
// draws all cases like the client, 1 something differs, 2 the comparison could not run. compare and draw need MECHA_ENGINE.
import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { inflateSync } from "node:zlib";
import { resolveAddons } from "../cli/src/config.mjs";
import { runEngine } from "../cli/src/engine.mjs";
import { execSource } from "../cli/src/execlua.mjs";
import { decodePng, encodePng } from "../cli/src/png.mjs";
import { Stage } from "../cli/src/stage.mjs";
import { findCard, place, writeCard } from "../tests/render/lib/card.mjs";
import { cases } from "../tests/render/lib/cases.mjs";
import { compareCell, comparePictures, p3ToSrgb, srgbToP3 } from "../tests/render/lib/compare.mjs";

const ADDON = "RenderCard";
/** `compare` takes the size of the screenshot instead. */
const SCREEN = { width: 3024, height: 1964, uiScale: 0.64 };
// Far below the notch, which takes about 62 pixels at the top.
const CARD = { size: { width: 2000, height: 800 }, left: 200, bottom: 500, command: "/rendercard" };
const TOLERANCE = 3;
const USAGE = readFileSync(fileURLToPath(import.meta.url), "utf8").split("\n").slice(1, 15).map((line) => line.slice(3)).join("\n");

const flags = { json: false, all: false, mecha: true, images: undefined };
const words = [];
for (let args = process.argv.slice(2), i = 0; i < args.length; i++) {
	if (args[i] === "--json") flags.json = true;
	else if (args[i] === "--all") flags.all = true;
	else if (args[i] === "--no-mecha") flags.mecha = false;
	else if (args[i] === "--images" && args[i + 1]) flags.images = path.resolve(args[++i]);
	else if (args[i].startsWith("--")) usage(`unknown option ${args[i]}`);
	else words.push(args[i]);
}

function usage(message) {
	console.error(`${message}\n\n${USAGE}`);
	process.exit(2);
}

async function draw(file, page, { width, height } = SCREEN) {
	const work = mkdtempSync(path.join(tmpdir(), "mecha-card-"));
	let stage;
	try {
		const addon = path.join(work, ADDON);
		await writeCard(addon, CARD);
		const { addons, dependencies } = resolveAddons({ paths: [addon], dependencies: [] });
		stage = new Stage([...addons, ...dependencies]);
		const command = ["screenshot", "--output", file, "--png", "--width", String(width), "--height", String(height), "--ui-scale", String(SCREEN.uiScale)];
		const run = await runEngine(stage, command, { exec: execSource({ library: false, code: `SlashCmdList.${ADDON.toUpperCase()}("${page}")` }) });
		if (run.failedStep) throw new Error(run.failedStep.message);
		if (!existsSync(file)) throw new Error(`the engine wrote no image\n${run.text.slice(-500)}`);
		return { errors: run.errors, prints: run.prints };
	} finally {
		stage?.remove();
		rmSync(work, { recursive: true, force: true });
	}
}

function screenOf(size) {
	if (!size) return SCREEN;
	const [, width, height] = size.match(/^(\d+)x(\d+)$/) ?? usage(`${size} is no size such as 3840x2160`);
	return { width: Number(width), height: Number(height) };
}

/** "p3" or "srgb", from the file's own colour information. */
function colourSpace(file) {
	for (let at = 8; at < file.length; at += file.readUInt32BE(at) + 12) {
		const body = file.subarray(at + 8, at + 8 + file.readUInt32BE(at));
		const type = file.toString("latin1", at + 4, at + 8);
		if (type === "cICP") {
			if (body[0] === 12 && body[1] === 13) return "p3";
			if (body[0] === 1 && body[1] === 13) return "srgb";
		}
		if (type === "iCCP") {
			const profile = inflateSync(body.subarray(body.indexOf(0) + 2)).toString("latin1").replaceAll("\0", "");
			if (profile.includes("Display P3")) return "p3";
			if (profile.includes("sRGB")) return "srgb";
			throw new Error('the screenshot has another colour profile: convert it with sips -m "/System/Library/ColorSync/Profiles/sRGB Profile.icc"');
		}
		if (type === "IDAT") break;
	}
	return "srgb";
}

const pixelOf = (image) => (x, y) => {
	const i = (y * image.width + x) * 4;
	return [image.pixels[i], image.pixels[i + 1], image.pixels[i + 2]];
};
const shifted = (pixel, dx, dy) => (x, y) => pixel(x + dx, y + dy);

/** Whether the picture is the same when it is moved by a pixel or two. */
function shift(c, client, mecha) {
	const inner = { w: c.w - 4, h: c.h - 4 };
	const moves = [-2, -1, 0, 1, 2].flatMap((x) => [-2, -1, 0, 1, 2].map((y) => [x, y])).sort((a, b) => Math.hypot(...a) - Math.hypot(...b));
	const move = moves.find(([x, y]) => !comparePictures(inner, shifted(client, x + 2, y + 2), shifted(mecha, 2, 2), TOLERANCE).wrong);
	return move && { x: move[0], y: move[1] };
}

function writePair(folder, c, client, mecha) {
	const [zoom, gap] = [Math.max(1, Math.min(8, Math.floor(1600 / (2 * c.w + 12)))), 4];
	const width = (2 * (c.w + 4) + gap) * zoom, height = (c.h + 4) * zoom;
	const pixels = Buffer.alloc(width * height * 4, 255);
	for (let y = 0; y < height; y++) for (let x = 0; x < width; x++) {
		const [px, py] = [Math.floor(x / zoom), Math.floor(y / zoom) - 2];
		const second = px >= c.w + 4 + gap;
		if (!second && px >= c.w + 4) continue;
		pixels.set((second ? mecha(px - c.w - 6 - gap, py) : client(px - 2, py)).map(Math.round), (y * width + x) * 4);
	}
	writeFileSync(path.join(folder, `${c.id.replaceAll(/[^\w.-]/g, "_")}.png`), encodePng({ width, height, pixels }));
}

async function compare(file) {
	const data = readFileSync(file);
	const image = decodePng(data);
	const p3 = colourSpace(data) === "p3";
	const [encode, decode] = p3 ? [srgbToP3, (colour) => p3ToSrgb(colour).map(Math.round)] : [(c) => c, (c) => c];
	const raw = pixelOf(image);
	place(CARD.size);
	const { left, top, page } = findCard(image, (x, y) => raw(x, y), CARD.size);

	let mecha;
	if (flags.mecha) {
		const work = mkdtempSync(path.join(tmpdir(), "mecha-card-"));
		try {
			const drawing = path.join(work, "mecha.png");
			await draw(drawing, page, image);
			const picture = decodePng(readFileSync(drawing));
			const at = findCard(picture, pixelOf(picture), CARD.size);
			mecha = shifted(pixelOf(picture), at.left, at.top);
		} finally {
			rmSync(work, { recursive: true, force: true });
		}
	}
	if (flags.images) mkdirSync(flags.images, { recursive: true });

	const card = shifted(raw, left, top);
	const rows = cases.filter((c) => c.page === page).map((c) => {
		const client = shifted(card, c.x, c.y);
		const wrong = compareCell(c, client, { scale: 768 / image.height, slack: p3 ? 1 : 0, encode, decode });
		const row = { id: c.id, basis: c.basis, evidence: c.evidence, clientAsExpected: !wrong, message: wrong ?? "" };
		if (!mecha) return row;
		const own = shifted(mecha, c.x, c.y);
		const { wrong: pixels, total, worst } = comparePictures(c, client, (x, y) => encode(own(x, y)), TOLERANCE);
		row.mechaLikeClient = pixels === 0;
		if (pixels) {
			const list = (colour) => decode(colour).map(Math.round);
			row.difference = { pixels, total, worst: { x: worst.x, y: worst.y, client: list(worst.actual), mecha: list(worst.expected) } };
			row.sameWhenMoved = shift(c, client, (x, y) => encode(own(x, y)));
			if (flags.images) writePair(flags.images, c, (x, y) => decode(client(x, y)), own);
		}
		return row;
	});
	return { screenshot: file, colours: p3 ? "Display P3" : "sRGB", card: { left, top, page }, rows };
}

const [command, target, page = "1", size] = words;
try {
	if (command === "write") {
		const folder = path.resolve(target ?? fileURLToPath(new URL(ADDON, import.meta.url)));
		if (path.basename(folder) !== ADDON) usage(`the folder must be called ${ADDON}`);
		const pages = await writeCard(folder, CARD);
		console.log(`${folder}: ${cases.length} cases on ${pages} page(s), ${CARD.command}`);
	} else if (command === "draw" && target) {
		const { errors, prints } = await draw(path.resolve(target), Number(page), screenOf(size));
		for (const line of prints) console.log(line);
		for (const error of errors) console.error(error);
		if (errors.length) process.exitCode = 1;
	} else if (command === "compare" && target) {
		const result = await compare(path.resolve(target));
		const failed = result.rows.filter((row) => !row.clientAsExpected || row.mechaLikeClient === false);
		if (flags.json) console.log(JSON.stringify({ ok: !failed.length, ...result }, null, 2));
		else {
			console.log(`card at ${result.card.left},${result.card.top}, page ${result.card.page}, ${result.colours}`);
			for (const row of flags.all ? result.rows : failed) {
				console.log(`${failed.includes(row) ? "DIFF" : "ok  "}  ${row.basis.padEnd(10)} ${row.id}  (${row.evidence})`);
				if (row.message) console.log(`      client against the expected picture: ${row.message}`);
				if (row.difference) {
					const { pixels, total, worst } = row.difference;
					const moved = row.sameWhenMoved ? `. The same picture, ${row.sameWhenMoved.x} right and ${row.sameWhenMoved.y} down in the client` : "";
					console.log(`      client against Mecha: ${pixels} of ${total} pixels, worst ${worst.x},${worst.y}: ${worst.client} in the client, ${worst.mecha} in Mecha${moved}`);
				}
			}
			const count = (test) => result.rows.filter(test).length;
			console.log(`\n${count((r) => r.clientAsExpected)}/${result.rows.length} cases are as expected in the client` +
				(flags.mecha ? `, ${count((r) => r.mechaLikeClient)}/${result.rows.length} look the same in Mecha` +
					` and ${count((r) => r.sameWhenMoved && Math.max(Math.abs(r.sameWhenMoved.x), Math.abs(r.sameWhenMoved.y)) <= 1)} more do one pixel aside` : ""));
		}
		process.exitCode = failed.length ? 1 : 0;
	} else usage("say what to do");
} catch (error) {
	console.error(error.message);
	process.exitCode = 2;
}
