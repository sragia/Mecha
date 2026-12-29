#!/usr/bin/env node
// Runs tests/conformance/MechaConformance on the engine, each test file in a fresh client.
// The client loads once and is copied for each file. MECHA_COPIES=0 starts one for each file instead.
//
//   MECHA_ENGINE=/path/to/wow-sim node tests/run-conformance.mjs [--json] [--failures] [--no-art] [--jobs N] [--client forever] [name...]
//
// A name is part of a test file name ("taint") or of a case id. --no-art is for a computer without the game, whose pictures
// some cases need. Exit code: 0 all cases passed except the known gaps, 1 others failed, 2 the suite could not run.
// The cases describe Retail. With --client forever, a failure is a difference to look into, not always an error.
import { spawn } from "node:child_process";
import { cp, mkdir, mkdtemp, readdir, readFile, rm, writeFile } from "node:fs/promises";
import { existsSync } from "node:fs";
import { homedir, tmpdir } from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { CLIENTS, DEFAULT_CLIENT } from "../cli/src/clients.mjs";
import { CLIENTS_AT_A_TIME, COPIES_AT_A_TIME } from "../cli/src/engine.mjs";
import { cacheRoot } from "../cli/src/platform.mjs";
import { bundle } from "../lua/bundle.mjs";

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const ADDON = "MechaConformance";
const SOURCE = path.join(ROOT, "tests/conformance", ADDON);
const MECHA_LUA = path.join(ROOT, "lua/mecha.lua");
// The machines of GitHub are slow: a start of the client takes 20 seconds on their Windows.
const TIMEOUT_MS = 300_000;
/** What the simulated client is known to do differently from the game. */
const KNOWN_GAPS = {
	"taint.local-holding-tainted-value": "a local variable does not keep the taint of its value",
};
/** These read the size of a picture of the game. */
const TEXTURE_SIZES = ["center", "no-anchor", "left-right", "left-right-sliced", "width-only", "texcoord", "atlas"];
const NEEDS_ART = new Set([...TEXTURE_SIZES.map((name) => `texture-size.${name}`), "html.picture-size"]);

function fail(message) {
	console.error(message);
	process.exit(2);
}

const flags = { json: false, failures: false, art: true, jobs: undefined, client: DEFAULT_CLIENT };
const names = [];
for (let args = process.argv.slice(2), i = 0; i < args.length; i++) {
	if (args[i] === "--json") flags.json = true;
	else if (args[i] === "--failures") flags.failures = true;
	else if (args[i] === "--no-art") flags.art = false;
	else if (args[i] === "--client") flags.client = args[++i];
	else if (args[i] === "--jobs") flags.jobs = Number(args[++i]);
	else if (args[i].startsWith("--")) fail(`unknown option ${args[i]}`);
	else names.push(args[i]);
}
if (flags.jobs !== undefined && !(Number.isInteger(flags.jobs) && flags.jobs >= 1 && flags.jobs <= COPIES_AT_A_TIME)) fail(`--jobs must be 1 to ${COPIES_AT_A_TIME}`);
const client = CLIENTS[flags.client] ?? fail(`--client must be one of ${Object.keys(CLIENTS).join(", ")}`);

const engine = process.env.MECHA_ENGINE && path.resolve(process.env.MECHA_ENGINE);
if (!engine || !existsSync(engine)) fail("set MECHA_ENGINE to the wow-sim binary");
if ((await readFile(MECHA_LUA, "utf8").catch(() => "")) !== (await bundle())) {
	fail("lua/mecha.lua is out of date, run: node lua/bundle.mjs");
}

const allFiles = (await readdir(path.join(SOURCE, "tests"))).filter((f) => f.endsWith(".lua")).sort();
const files = names.length ? [] : allFiles;
for (const file of names.length ? allFiles : []) {
	const text = await readFile(path.join(SOURCE, "tests", file), "utf8");
	if (names.some((n) => file.includes(n) || text.includes(`"${n}`))) files.push(file);
}
if (!files.length) fail("no test file matches");

async function manifest() {
	if (process.env.WOW_SIM_API_MANIFEST) return process.env.WOW_SIM_API_MANIFEST;
	const found = (await readdir(path.join(ROOT, "api")).catch(() => [])).filter((f) => f.startsWith(`${client.version}.`) && f.endsWith(".json")).sort();
	return found.length ? path.join(ROOT, "api", found.at(-1)) : undefined;
}
const apiManifest = await manifest();
const work = await mkdtemp(path.join(tmpdir(), "mecha-conformance-"));

const COPIES = "copies";
/** Runs the engine once with these test files. `output` is what it wrote, and `exit` how it ended. */
async function runEngine(files, name, extra) {
	const dir = path.join(work, name);
	const addons = path.join(dir, "addons");
	const target = path.join(addons, ADDON);
	await mkdir(path.join(target, "tests"), { recursive: true });
	await mkdir(path.join(dir, COPIES));
	for (const entry of await readdir(SOURCE)) {
		if (entry !== "tests") await cp(path.join(SOURCE, entry), path.join(target, entry), { recursive: true });
	}
	for (const file of files) await cp(path.join(SOURCE, "tests", file), path.join(target, "tests", file));

	const env = { ...process.env, WOW_SIM_NO_SOUND: "1", WOW_SIM_NO_ERROR_DIALOG: "1",
		WOW_SIM_ADDONS_PATH: addons, WOW_SIM_ADDONS_PATH_EXCLUSIVE: "1" };
	if (flags.client !== DEFAULT_CLIENT) {
		env.WOW_SIM_BLIZZARD_UI_PATH ??= path.join(cacheRoot(process.platform, process.env, homedir()), "ui", `${client.version}.${client.build}`);
		env.WOW_SIM_LOAD_OUT_OF_DATE_ADDONS = "1"; // the suite's .toc is for Retail
	}
	if (apiManifest) env.WOW_SIM_API_MANIFEST = apiManifest;
	if (!flags.art) env.WOW_SIM_CASC = "0";
	const child = spawn(engine, ["--session-wtf-path", path.join(dir, "wtf"), "--exec-lua", `@${MECHA_LUA}`,
		"run-tests", ADDON, ...extra(dir)], { cwd: dir, env, stdio: ["ignore", "pipe", "pipe"] });
	let output = "";
	child.stdout.setEncoding("utf8").on("data", (d) => (output += d));
	child.stderr.setEncoding("utf8").on("data", (d) => (output += d));
	const timer = setTimeout(() => child.kill("SIGKILL"), TIMEOUT_MS);
	const exit = await new Promise((resolve) => {
		child.on("error", (e) => resolve(String(e)));
		child.on("close", (code, signal) => resolve(signal ?? code));
	});
	clearTimeout(timer);
	return { dir, output, exit };
}

/** What each file reported, or nothing when the system cannot copy a process. */
async function runInCopies() {
	const seconds = String(TIMEOUT_MS / 1000);
	const loaded = await runEngine(files, "all", (dir) => ["--copies", path.join(dir, COPIES), "--jobs", String(flags.jobs ?? COPIES_AT_A_TIME), "--copy-timeout", seconds]);
	if (/^The client could not be copied: /m.test(loaded.output)) return undefined;
	return Promise.all(files.map(async (file) => {
		const read = (extension) => readFile(path.join(loaded.dir, COPIES, path.basename(file, "lua") + extension), "utf8").catch(() => null);
		const [log, exit] = await Promise.all([read("log"), read("exit")]);
		return readResult(file, loaded.output + (log ?? ""), exit === null ? `${loaded.exit}, before this file ended` : exit === "timeout" ? exit : Number(exit));
	}));
}

async function runFile(file) {
	const { output, exit } = await runEngine([file], path.basename(file, ".lua"), () => []);
	return readResult(file, output, exit);
}

async function readResult(file, output, exit) {
	const cases = new Map();
	for (const line of output.split(/\r?\n/)) {
		const at = line.indexOf("##");
		if (at < 0) continue;
		const [kind, id, a, b] = line.slice(at + 2).split("\t");
		if (kind === "PLAN") {
			if (cases.has(id)) cases.get(id).duplicate = true;
			else cases.set(id, { id, file, basis: a, evidence: b, status: "missing", message: "" });
		} else if (kind === "RESULT" && cases.has(id)) {
			Object.assign(cases.get(id), { status: a, message: b ?? "" });
		}
	}
	const problems = [];
	const tail = () => output.split(/\r?\n/).filter((l) => l && !l.includes("##")).slice(-15).map((l) => l.slice(0, 300)).join("\n");
	const text = await readFile(path.join(SOURCE, "tests", file), "utf8");
	if (!cases.size) problems.push(`no case was registered (exit ${exit})\n${tail()}`);
	if (![0, 1].includes(exit)) problems.push(`engine ended with ${exit}`);
	if (!text.trimEnd().endsWith("C.done()")) problems.push("the file must end with C.done()");
	else if (cases.size && !output.includes("##DONE")) problems.push(`the file did not load completely\n${tail()}`);
	for (const c of cases.values()) if (c.duplicate) problems.push(`duplicate case id ${c.id}`);
	if ([...cases.values()].some((c) => c.status === "missing")) problems.push(`some cases never finished\n${tail()}`);
	return { file, cases: [...cases.values()], problems };
}

const started = Date.now();
let results = process.env.MECHA_COPIES === "0" ? undefined : [];
try {
	results &&= await runInCopies();
	if (!results) {
		results = [];
		const queue = [...files];
		await Promise.all(Array.from({ length: Math.min(flags.jobs ?? CLIENTS_AT_A_TIME, queue.length) }, async () => {
			for (let file; (file = queue.shift()); ) results.push(await runFile(file));
		}));
	}
} finally {
	await rm(work, { recursive: true, force: true });
}
results.sort((a, b) => a.file.localeCompare(b.file));

if (!flags.art) for (const r of results) r.cases = r.cases.filter((c) => !NEEDS_ART.has(c.id));
const cases = results.flatMap((r) => r.cases);
const problems = results.flatMap((r) => r.problems.map((message) => ({ file: r.file, message })));
const count = (list) => {
	const passed = list.filter((c) => c.status === "pass").length;
	return { total: list.length, passed, failed: list.length - passed };
};
const byBasis = (list, basis) => count(list.filter((c) => c.basis === basis));
const summary = { all: count(cases), documented: byBasis(cases, "documented"), inferred: byBasis(cases, "inferred") };

if (flags.json) {
	console.log(JSON.stringify({ engine, summary, problems, cases }, null, 2));
} else {
	for (const c of cases) {
		if (flags.failures && c.status === "pass") continue;
		console.log(`${c.status.toUpperCase().padEnd(7)} ${c.basis.padEnd(10)} ${c.id}`);
		if (c.status !== "pass") console.log(`        ${c.message}\n        evidence: ${c.evidence}`);
		if (c.status !== "pass" && KNOWN_GAPS[c.id]) console.log(`        known gap: ${KNOWN_GAPS[c.id]}`);
	}
	for (const c of cases) if (c.status === "pass" && KNOWN_GAPS[c.id]) console.log(`${c.id} passes now: take it out of KNOWN_GAPS`);
	const cell = (s) => `${s.passed}/${s.total}`.padStart(12);
	console.log(`\n${"file".padEnd(24)}${"documented".padStart(12)}${"inferred".padStart(12)}${"all".padStart(12)}`);
	for (const r of results) {
		console.log(r.file.padEnd(24) + cell(byBasis(r.cases, "documented")) + cell(byBasis(r.cases, "inferred")) +
			cell(count(r.cases)));
	}
	console.log("passed".padEnd(24) + cell(summary.documented) + cell(summary.inferred) + cell(summary.all) +
		`${((Date.now() - started) / 1000).toFixed(1)} s`.padStart(9));
	for (const p of problems) console.log(`\nPROBLEM in ${p.file}: ${p.message}`);
}
process.exitCode = problems.length ? 2 : cases.some((c) => c.status !== "pass" && !KNOWN_GAPS[c.id]) ? 1 : 0;
