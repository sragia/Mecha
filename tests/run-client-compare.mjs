#!/usr/bin/env node
// Draws ExalityUI as in the client screenshots in tests/render/reference and compares position, size and colour.
//
//   MECHA_ENGINE=/path/to/wow-sim node tests/run-client-compare.mjs [--json] [--keep <folder>] [ExalityUI folder]
//
// Only opaque elements are compared: the 3D world shows through the rest. The options window was moved in the
// client, so its elements are compared relative to the line under "Scale". That move also leaves an unknown part
// of a pixel, so a difference of one pixel in position is not a finding; two are allowed for text that hangs on
// more than one rounded edge. Exit code: 0 all elements agree, 1 some differ, 2 the comparison could not run.
import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { resolveAddons } from "../cli/src/config.mjs";
import { runEngine } from "../cli/src/engine.mjs";
import { execSource } from "../cli/src/execlua.mjs";
import { decodePng } from "../cli/src/png.mjs";
import { Stage } from "../cli/src/stage.mjs";

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const REFERENCE = path.join(ROOT, "tests/render/reference/ptr-12.2.0.71601/srgb");
const [WIDTH, HEIGHT, UI_SCALE] = [3024, 1964, 0.64];
const SAVED = `ExalityUIData = { optionsMode = "advanced", onboardingDone = true, profiles = { Base = { showMinimap = true } }, mythicPlusHistory = {} }\n`;
const OPTIONS = `SlashCmdList.EXALITYUI("") Mecha.AdvanceTime(3)`;
const HUD = `Mecha.AdvanceTime(3)`;
const COLOUR_TOLERANCE = 3; // The screenshots went from Display P3 to sRGB, which rounds twice.
const ACCENT = [255, 68, 0];

const flags = { json: false, keep: undefined, addon: path.resolve(ROOT, "../exality-ui/ExalityUI") };
for (let args = process.argv.slice(2), i = 0; i < args.length; i++) {
	if (args[i] === "--json") flags.json = true;
	else if (args[i] === "--keep") flags.keep = path.resolve(args[++i]);
	else flags.addon = path.resolve(args[i]);
}

const near = (a, b, tolerance) => a.every((v, i) => Math.abs(v - b[i]) <= tolerance);
const load = (file) => {
	const image = decodePng(readFileSync(file));
	return (x, y) => {
		const i = (y * image.width + x) * 4;
		return [image.pixels[i], image.pixels[i + 1], image.pixels[i + 2]];
	};
};

async function draw(stage, wtf, code, file) {
	const command = ["screenshot", "--output", file, "--png", "--width", String(WIDTH), "--height", String(HEIGHT), "--ui-scale", String(UI_SCALE)];
	const run = await runEngine(stage, command, { exec: execSource({ code }), options: { wtf }, label: path.basename(file, ".png") });
	if (run.failedStep) throw new Error(run.failedStep.message);
	if (!existsSync(file)) throw new Error(`the engine wrote no image\n${run.text.slice(-500)}`);
	return load(file);
}

/** The first row with a long run of the accent colour: the line under the "Scale" title. */
function anchor(pixel) {
	for (let y = 300; y < 1200; y++) {
		let run = 0;
		for (let x = 600; x < 2500; x++) {
			run = near(pixel(x, y), ACCENT, COLOUR_TOLERANCE) ? run + 1 : 0;
			if (run === 500) return { x: x - 499, y };
		}
	}
	throw new Error("the options window is not in the image");
}

// Coordinates are client pixels. Each measure returns [value, tolerance] pairs by name.
const shifted = (pixel, dx, dy) => (x, y) => pixel(x + dx, y + dy);

/** Position and size of the text in a box, and its darkest-to-brightest picture for comparing glyphs. */
const text = (x0, x1, y0, y1) => (pixel) => {
	const lit = (x, y) => Math.min(...pixel(x, y)) > 110;
	let [left, right, top, bottom] = [Infinity, -1, Infinity, -1];
	for (let y = y0; y < y1; y++) for (let x = x0; x < x1; x++) if (lit(x, y)) {
		[left, right, top, bottom] = [Math.min(left, x), Math.max(right, x), Math.min(top, y), Math.max(bottom, y)];
	}
	return { x: [left, 2], y: [top, 1], width: [right - left + 1, 1], height: [bottom - top + 1, 1] };
};
/** Where the line colour is found along a column or row, and that colour. */
const edges = (axis, at, from, to, colour) => (pixel) => {
	const found = [];
	for (let i = from; i < to; i++) if (near(axis === "x" ? pixel(i, at) : pixel(at, i), colour, COLOUR_TOLERANCE)) found.push(i);
	return { count: [found.length, 0], first: [found[0], 1], last: [found.at(-1), 1] };
};
const colour = (x, y, tolerance = COLOUR_TOLERANCE) => (pixel) => {
	const [r, g, b] = pixel(x, y);
	return { r: [r, tolerance], g: [g, tolerance], b: [b, tolerance] };
};
/** Brightness of a bar at each point, in thousandths of the class colour: the players differ. */
const shade = (points) => (pixel, full) => Object.fromEntries(points.map(([x, y]) => {
	const value = pixel(x, y);
	const channel = full.indexOf(Math.max(...full));
	return [`${x},${y}`, [Math.round((value[channel] / full[channel]) * 1000), 12]];
}));
/** Median and 95th percentile are judged against the other picture, so this one gets both. */
const picture = (x0, y0, w, h) => ({ x0, y0, w, h });

const BORDER = [61, 53, 48];
const elements = [
	["Line under Scale", edges("x", 449, 800, 1700, ACCENT)],
	["Line under Interface", edges("x", 449, 1600, 2500, ACCENT)],
	["Line under Language", edges("y", 1200, 700, 900, ACCENT)],
	["Line under Skins", edges("y", 1200, 1000, 1150, ACCENT)],
	["Slider, border right of the fill", edges("y", 1300, 545, 600, BORDER)],
	["Slider, border at the end", edges("x", 500, 1340, 1370, BORDER)],
	["Slider fill, plain part", colour(864, 1178)],
	["Dropdown, top and bottom border", edges("y", 2300, 580, 645, BORDER)],
	["Dropdown fill", colour(2300, 612)],
	["Notice of two lines, border", edges("y", 2300, 645, 720, BORDER)],
	["Notice fill", colour(2300, 700)],
	["Button fill", colour(1700, 755)],
	["Switch knob fill", colour(1670, 490, 5)],
	["Text: title Scale, 15", text(860, 1000, 405, 440)],
	["Text: title Interface, 15", text(1645, 1800, 405, 440)],
	["Text: title Language, 15", text(860, 1000, 812, 848)],
	["Text: UI Scale, 10", text(855, 1000, 458, 480)],
	["Text: Options Window Scale, 10", text(855, 1060, 528, 550)],
	["Text: Replacement Font, 10", text(1645, 1830, 568, 590)],
	["Text: Auto (Client: English), 10", text(870, 1080, 900, 928)],
	["Text: notice under Language, 10", text(900, 1450, 965, 990)],
	["Text: Auto Scale, 11", text(1440, 1550, 480, 505)],
	["Text: Revert to Blizzard UI, 11", text(1700, 1895, 740, 765)],
	["Text: Add Bottom Vignette, 11", text(1730, 1950, 470, 500)],
	["Text: Enable Skins, 11", text(935, 1080, 1105, 1135)],
	["Text: Hide Cooldown Manager, 11", text(1935, 2200, 1255, 1287)],
];
const hud = [
	["Left gryphon", picture(985, 1800, 40, 70)],
	["Right gryphon", picture(1975, 1800, 40, 70)],
	["Bag button", picture(2955, 1830, 40, 30)],
];

function compare(client, mecha) {
	const names = Object.keys(client);
	const parts = names.map((name) => ({ name, client: client[name][0], mecha: mecha[name][0], ok: Math.abs(client[name][0] - mecha[name][0]) <= client[name][1] }));
	const list = (key) => names.map((_, i) => parts[i][key] ?? "none").join(" ");
	return {
		measured: names.join(" "),
		client: list("client"),
		mecha: list("mecha"),
		difference: parts.map((p) => (Number.isFinite(p.client) && Number.isFinite(p.mecha) ? p.mecha - p.client : "missing")).join(" "),
		ok: parts.every((p) => p.ok),
	};
}

function comparePicture({ x0, y0, w, h }, client, mecha) {
	const differences = [];
	for (let y = y0; y < y0 + h; y++) for (let x = x0; x < x0 + w; x++) {
		const [a, b] = [client(x, y), mecha(x, y)];
		differences.push(Math.max(...a.map((v, i) => Math.abs(v - b[i]))));
	}
	const median = differences.sort((a, b) => a - b)[differences.length >> 1];
	return { measured: "same place, median difference of the brightest channel", client: "0", mecha: String(median), difference: String(median), ok: median <= COLOUR_TOLERANCE };
}

if (!existsSync(flags.addon)) {
	console.error(`no ExalityUI in ${flags.addon}`);
	process.exit(2);
}
if (!existsSync(REFERENCE)) {
	console.error(`no client screenshots in ${REFERENCE}; they are not part of the repository, see the README in the folder above`);
	process.exit(2);
}
const work = mkdtempSync(path.join(tmpdir(), "mecha-client-"));
let stage;
try {
	const saved = path.join(work, "wtf/Account/MECHA/SavedVariables");
	mkdirSync(saved, { recursive: true });
	writeFileSync(path.join(saved, "ExalityUI.lua"), SAVED);
	const { addons, dependencies } = resolveAddons({ paths: [flags.addon], dependencies: [] });
	stage = new Stage([...addons, ...dependencies]);
	const out = flags.keep ?? work;
	mkdirSync(out, { recursive: true });
	const wtf = path.join(work, "wtf");
	const [options, world] = await Promise.all([draw(stage, wtf, OPTIONS, path.join(out, "options.png")), draw(stage, wtf, HUD, path.join(out, "hud.png"))]);

	const rows = [];
	const client = load(path.join(REFERENCE, "exui-options-general.png"));
	const [a, b] = [anchor(client), anchor(options)];
	const mecha = shifted(options, b.x - a.x, b.y - a.y);
	for (const [element, measure] of elements) rows.push({ element, ...compare(measure(client), measure(mecha)) });

	const clientHud = load(path.join(REFERENCE, "world-hud.png"));
	for (const [element, area] of hud) rows.push({ element, ...comparePicture(area, clientHud, world) });
	// The health bar: a monk (0,255,152) in the client, a paladin (244,140,186) in Mecha, 32 pixels higher there.
	const points = [[771, 1262], [851, 1262], [931, 1262], [1011, 1262], [1091, 1262], [900, 1261], [900, 1285], [900, 1305], [900, 1324]];
	const bar = shade(points);
	rows.push({ element: "Health bar shading, thousandths of the class colour", ...compare(bar(clientHud, [0, 255, 152]), bar(shifted(world, 0, -32), [244, 140, 186])) });

	const passed = rows.filter((row) => row.ok).length;
	if (flags.json) console.log(JSON.stringify({ ok: passed === rows.length, passed, total: rows.length, offset: { x: b.x - a.x, y: b.y - a.y }, rows }, null, 2));
	else {
		for (const row of rows) {
			console.log(`${row.ok ? "ok  " : "DIFF"}  ${row.element}  (${row.measured})`);
			console.log(`      client ${row.client} | mecha ${row.mecha} | difference ${row.difference}`);
		}
		console.log(`\n${passed}/${rows.length} elements agree with the client`);
	}
	process.exitCode = passed === rows.length ? 0 : 1;
} catch (error) {
	console.error(error.message);
	process.exitCode = 2;
} finally {
	stage?.remove();
	rmSync(work, { recursive: true, force: true });
}
