#!/usr/bin/env node
// Draws the test card tests/render/RenderConformance and compares it with pixels computed here.
//
//   MECHA_ENGINE=/path/to/wow-sim node tests/run-render.mjs [--json] [--failures] [--image out.png] [name...]
//
// A name is part of a case id. Exit code: 0 all cases passed, 1 some failed, 2 the card could not run.
import { spawn } from "node:child_process";
import { copyFile, mkdtemp, readFile, readdir, rm } from "node:fs/promises";
import { existsSync } from "node:fs";
import { tmpdir } from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { decodePng } from "../cli/src/png.mjs";
import { UI_DIR } from "../cli/src/paths.mjs";
import { writeCard } from "./render/lib/card.mjs";
import { cases } from "./render/lib/cases.mjs";
import { compareCell } from "./render/lib/compare.mjs";

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const ADDON = "RenderConformance";
const SIZE = { width: 1600, height: 1200 };
const TIMEOUT_MS = 60_000;
/** Without a graphics card, colours are rounded a little differently. */
const SLACK = process.env.WOW_SIM_SOFTWARE_RENDER === "1" ? 1 : 0;

function fail(message) {
	console.error(message);
	process.exit(2);
}

const flags = { json: false, failures: false, image: undefined };
const names = [];
for (let args = process.argv.slice(2), i = 0; i < args.length; i++) {
	if (args[i] === "--json") flags.json = true;
	else if (args[i] === "--failures") flags.failures = true;
	else if (args[i] === "--image") flags.image = args[++i] ?? fail("--image needs a file");
	else if (args[i].startsWith("--")) fail(`unknown option ${args[i]}`);
	else names.push(args[i]);
}
const engine = process.env.MECHA_ENGINE && path.resolve(process.env.MECHA_ENGINE);
if (!engine || !existsSync(engine)) fail("set MECHA_ENGINE to the wow-sim binary");
const selected = names.length ? cases.filter((c) => names.some((n) => c.id.includes(n))) : cases;
if (!selected.length) fail("no case matches");

async function draw(work) {
	const addon = path.join(work, "addons", ADDON);
	if ((await writeCard(addon, { size: SIZE })) > 1) throw new Error("the cases do not fit on the card");

	const env = { ...process.env, WOW_SIM_NO_SOUND: "1", WOW_SIM_NO_ERROR_DIALOG: "1",
		WOW_SIM_ADDONS_PATH: path.join(work, "addons"), WOW_SIM_ADDONS_PATH_EXCLUSIVE: "1" };
	if (existsSync(UI_DIR)) env.WOW_SIM_BLIZZARD_UI_PATH = UI_DIR;
	const manifests = (await readdir(path.join(ROOT, "api")).catch(() => [])).filter((f) => /^12\.2\..*\.json$/.test(f)).sort();
	if (manifests.length) env.WOW_SIM_API_MANIFEST ??= path.join(ROOT, "api", manifests.at(-1));

	const file = path.join(work, "card.png");
	const child = spawn(engine, ["--session-wtf-path", path.join(work, "wtf"),
		"--exec-lua", "for _, line in ipairs(RenderConformanceReport or {}) do io.stdout:write(line, string.char(10)) end", "screenshot", "--output", file, "--png",
		"--width", String(SIZE.width), "--height", String(SIZE.height)], { cwd: work, env, stdio: ["ignore", "pipe", "pipe"] });
	let [output, report] = ["", ""];
	child.stdout.setEncoding("utf8").on("data", (d) => {
		output += d;
		report += d;
	});
	child.stderr.setEncoding("utf8").on("data", (d) => (output += d));
	const timer = setTimeout(() => child.kill("SIGKILL"), TIMEOUT_MS);
	const exit = await new Promise((resolve) => {
		child.on("error", (e) => resolve(String(e)));
		child.on("close", (code, signal) => resolve(signal ?? code));
	});
	clearTimeout(timer);
	const tail = () => {
		const lines = output.trimEnd().split(/\r?\n/).filter((l) => !/\] \[(Startup|Workarounds)\]/.test(l));
		const own = lines.filter((l) => l.includes(ADDON) || /error/i.test(l));
		return [...own.slice(0, 10), "...", ...lines.slice(-5)].map((l) => l.slice(0, 300)).join("\n");
	};
	if (exit !== 0 || !existsSync(file)) throw new Error(`the engine wrote no image (exit ${exit})\n${tail()}`);
	if (!report.includes("##DONE")) throw new Error(`the test card did not load\n${tail()}`);
	const drawn = new Map();
	for (const line of report.split(/\r?\n/)) {
		const match = /##CASE\s+(\S+)\s+(.*)/.exec(line);
		if (match) drawn.set(match[1], match[2]);
	}
	return { file, drawn };
}

const pixelsOf = (image, c) => (x, y) => {
	const i = ((c.y + y) * image.width + c.x + x) * 4;
	return [image.pixels[i], image.pixels[i + 1], image.pixels[i + 2]];
};

const started = Date.now();
const work = await mkdtemp(path.join(tmpdir(), "mecha-render-"));
const results = [];
try {
	const { file, drawn } = await draw(work);
	if (flags.image) await copyFile(file, flags.image);
	const image = decodePng(await readFile(file));
	for (const [id, state] of drawn) if (!cases.some((c) => c.id === id)) throw new Error(`${id}: ${state}`);
	for (const c of selected) {
		const state = drawn.get(c.id);
		const message = state === "drawn" ? compareCell(c, pixelsOf(image, c), { scale: 768 / SIZE.height, slack: SLACK }) : `the card says: ${state}`;
		results.push({ id: c.id, status: message ? "fail" : "pass", basis: c.basis, evidence: c.evidence, message: message ?? "" });
	}
} catch (error) {
	fail(error.stack);
} finally {
	await rm(work, { recursive: true, force: true });
}

const passed = results.filter((r) => r.status === "pass").length;
const summary = { total: results.length, passed, failed: results.length - passed, seconds: (Date.now() - started) / 1000 };
if (flags.json) console.log(JSON.stringify({ engine, summary, cases: results }, null, 2));
else {
	for (const r of results) {
		if (flags.failures && r.status === "pass") continue;
		console.log(`${r.status.toUpperCase().padEnd(5)} ${r.basis.padEnd(10)} ${r.id}`);
		if (r.status !== "pass") console.log(`      ${r.message}\n      evidence: ${r.evidence}`);
	}
	console.log(`\n${passed}/${results.length} passed in ${summary.seconds.toFixed(1)} s`);
}
process.exitCode = summary.failed ? 1 : 0;
