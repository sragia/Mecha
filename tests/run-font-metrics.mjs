#!/usr/bin/env node
// Compares text sizes with those the 12.2 client reported in tests/conformance/client (rows font.<face>.<size>.<flags>).
//
//   MECHA_ENGINE=/path/to/wow-sim node tests/run-font-metrics.mjs [--json]
//
// Runs under the client's conditions: 1964 physical pixels high, UIParent scale 0.64. Sizes are compared in physical
// pixels, which is what the client rounds to. Exit code: 0 all rows agree or are a known difference, 1 some do not,
// 2 the comparison could not run.
import { readFileSync } from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { runEngine } from "../cli/src/engine.mjs";
import { execSource } from "../cli/src/execlua.mjs";
import { Stage } from "../cli/src/stage.mjs";

const PROBE = path.join(path.dirname(fileURLToPath(import.meta.url)), "conformance/client/12.2.0.71601-probe1.json");
const [WIDTH, HEIGHT, UI_SCALE] = [3024, 1964, 0.64];
const PIXELS_PER_UNIT = (HEIGHT / 768) * UI_SCALE;
const TEXT = "The quick brown fox 0123456789";
/** Mecha's difference in pixels where the client's rule is not fully known. */
const KNOWN = {};

const json = process.argv.includes("--json");
let stage;
try {
	const client = Object.entries(JSON.parse(readFileSync(PROBE, "utf8")).runs.none).filter(([name]) => name.startsWith("font."));
	if (client.length !== 24) throw new Error(`expected 24 font rows in ${PROBE}, found ${client.length}`);
	const code = `
		local text = UIParent:CreateFontString()
		for name in ([[${client.map(([name]) => name).join(" ")}]]):gmatch("%S+") do
			local face, size, flags = name:match("^font%.(.-)%.(%d+)%.(.*)$")
			assert(text:SetFont("Fonts\\\\" .. face .. ".TTF", tonumber(size), flags))
			text:SetText("${TEXT}")
			print(("%s=%.6f,%.6f,%.6f"):format(name, text:GetStringWidth(), text:GetStringHeight(), text:GetLineHeight()))
		end`;
	stage = new Stage([]);
	const image = path.join(stage.root, "unused.png");
	const command = ["screenshot", "--output", image, "--png", "--width", String(WIDTH), "--height", String(HEIGHT), "--ui-scale", String(UI_SCALE)];
	const run = await runEngine(stage, command, { exec: execSource({ library: false, code }) });
	if (run.failedStep) throw new Error(run.failedStep.message);
	const mecha = new Map(run.prints.flatMap((line) => line.split("\n")).filter((line) => line.startsWith("font.")).map((line) => line.split("=")));

	const pixels = (list) => list.split(",").map((value) => Math.round(Number(value) * PIXELS_PER_UNIT * 100) / 100);
	const rows = client.map(([name, value]) => {
		const expected = pixels(value.replace(/^ok: /, ""));
		const actual = pixels(mecha.get(name) ?? "");
		const known = KNOWN[name] ?? 0;
		const ok = expected.every((want, i) => Math.abs(actual[i] - want - (i === 0 ? known : 0)) < 0.02);
		return { name, client: expected, mecha: actual, known, ok };
	});
	const passed = rows.filter((row) => row.ok).length;
	if (json) console.log(JSON.stringify({ ok: passed === rows.length, passed, total: rows.length, rows }, null, 2));
	else {
		console.log("width, height and line height in physical pixels");
		for (const row of rows) {
			const note = row.known ? `  (known difference: ${row.known})` : "";
			console.log(`${row.ok ? "ok  " : "DIFF"}  ${row.name.padEnd(26)} client ${row.client.join(" ")} | mecha ${row.mecha.join(" ")}${note}`);
		}
		const known = rows.filter((row) => row.ok && row.known).length;
		console.log(`\n${passed - known}/${rows.length} rows agree with the client${known ? `, ${known} differ in a known way` : ""}`);
	}
	process.exitCode = passed === rows.length ? 0 : 1;
} catch (error) {
	console.error(error.message);
	process.exitCode = 2;
} finally {
	stage?.remove();
}
