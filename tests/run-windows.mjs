#!/usr/bin/env node
// Opens Blizzard's own windows, clicks everything in them, and lists the Lua errors: about a minute, one client a window.
//
//   MECHA_ENGINE=/path/to/wow-sim node tests/run-windows.mjs [--jobs N] [--class hunter] [name...]
//
// tests/windows/windows.txt has a line for each window: its name and the Lua code that opens it. Run this after a merge with
// wow-ui-sim and with a new build of the game. Exit code: 0 no errors, 1 errors or a window that did not open, 2 it could not run.
import { spawn } from "node:child_process";
import { mkdir, mkdtemp, readFile, rm, writeFile } from "node:fs/promises";
import { existsSync } from "node:fs";
import { tmpdir } from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const WINDOWS = path.join(ROOT, "tests/windows");
const TIMEOUT_MS = 180_000;

function fail(message) {
	console.error(message);
	process.exit(2);
}

const names = [];
let jobs = 4;
let playerClass;
for (let args = process.argv.slice(2), i = 0; i < args.length; i++) {
	if (args[i] === "--jobs") jobs = Number(args[++i]);
	else if (args[i] === "--class") playerClass = args[++i] ?? fail("--class needs a class");
	else if (args[i].startsWith("--")) fail(`unknown option ${args[i]}`);
	else names.push(args[i]);
}
if (!Number.isInteger(jobs) || jobs < 1 || jobs > 8) fail("--jobs must be 1 to 8");
const engine = process.env.MECHA_ENGINE && path.resolve(process.env.MECHA_ENGINE);
if (!engine || !existsSync(engine)) fail("set MECHA_ENGINE to the wow-sim binary");

const all = (await readFile(path.join(WINDOWS, "windows.txt"), "utf8"))
	.split(/\r?\n/)
	.filter((line) => line && !line.startsWith("#"))
	.map((line) => ({ name: line.slice(0, line.indexOf("|")), code: line.slice(line.indexOf("|") + 1) }));
const windows = names.length ? all.filter((w) => names.includes(w.name)) : all;
if (!windows.length) fail(`no such window; there are ${all.map((w) => w.name).join(" ")}`);

const crawl = await readFile(path.join(WINDOWS, "crawl.lua"), "utf8");
const work = await mkdtemp(path.join(tmpdir(), "mecha-windows-"));
const addon = path.join(work, "Empty");
await mkdir(addon);
await writeFile(path.join(addon, "Empty.toc"), "## Interface: 120200\n");

async function run({ name, code }) {
	const script = path.join(work, `${name}.lua`);
	await writeFile(script, `local OPEN = function() ${code} end\n${crawl}`);
	const args = [path.join(ROOT, "cli/mecha.mjs"), "lua", "--headless", `@${script}`, addon];
	if (playerClass) args.push("--class", playerClass);
	const child = spawn(process.execPath, args, { cwd: ROOT, stdio: ["ignore", "pipe", "pipe"], timeout: TIMEOUT_MS });
	let output = "";
	child.stdout.setEncoding("utf8").on("data", (d) => (output += d));
	child.stderr.setEncoding("utf8").on("data", (d) => (output += d));
	await new Promise((resolve) => child.on("close", resolve).on("error", resolve));

	const lines = output.split(/\r?\n/).map((line) => line.split("\t"));
	const errors = lines.filter((l) => l[0] === "ERROR").map(([, what, message]) => `${what}: ${message}`);
	const done = lines.find((l) => l[0] === "DONE");
	if (!done) errors.push(`it did not finish:\n${output.trimEnd().split("\n").slice(-8).join("\n")}`);
	else if (!done[3]) errors.push("nothing opened");
	return { name, clicks: Number(done?.[1] ?? 0), frames: done?.[3] ?? "", errors };
}

const results = [];
try {
	const queue = [...windows];
	const workers = Array.from({ length: Math.min(jobs, queue.length) }, async () => {
		for (let next; (next = queue.shift()); ) results.push(await run(next));
	});
	await Promise.all(workers);
} finally {
	await rm(work, { recursive: true, force: true });
}

results.sort((a, b) => all.findIndex((w) => w.name === a.name) - all.findIndex((w) => w.name === b.name));
for (const { name, clicks, frames, errors } of results) {
	console.log(`${name.padEnd(16)} ${String(clicks).padStart(4)} clicks  ${errors.length ? "FAILED" : "ok"}  ${frames.slice(0, 90)}`);
	for (const error of errors) console.log(`    ${error}`);
}
const failed = results.filter((r) => r.errors.length).length;
const total = results.reduce((sum, r) => sum + r.clicks, 0);
console.log(`${results.length} windows, ${total} clicks, ${failed} with errors`);
process.exit(failed ? 1 : 0);
