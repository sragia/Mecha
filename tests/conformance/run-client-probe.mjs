#!/usr/bin/env node
// Runs tools/MechaProbe on the engine and compares its answers with those of the real client in tests/conformance/client/*.json.
//
//   MECHA_ENGINE=/path/to/wow-sim node tests/conformance/run-client-probe.mjs [--json] [--only secrets,font,...] [client.json ...]
//
// Without a file it uses all of them.
// To add a client file: run MechaProbe in the game, /reload or log out, and run import-client-probe.mjs.
// Answers that belong to the character (names, amounts, the aura that was active) are compared by kind: secret or not, type,
// error text. They are counted as agreeing. Exit code: 0 all answers agree, 1 some differ, 2 the comparison could not run.
import { spawn } from "node:child_process";
import { existsSync, mkdirSync, mkdtempSync, readFileSync, readdirSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { engineEnv } from "../../cli/src/engine.mjs";
import { luaString } from "../../cli/src/execlua.mjs";
import { CLI_LUA, MECHA_LUA } from "../../cli/src/paths.mjs";
import { Stage } from "../../cli/src/stage.mjs";
import { resolveAddons } from "../../cli/src/config.mjs";

const HERE = path.dirname(fileURLToPath(import.meta.url));
const PROBE = path.resolve(HERE, "../../tools/MechaProbe");
const MAX_JOBS = 4;
const TIMEOUT_MS = 120_000;
const TOLERANCE = 0.001; // of a public number, in interface units

/** Who asks what: the groups of --only and of the summary. */
const GROUPS = {
	secrets: ["wrap", "caps", "op", "lib", "secret-table", "accessor", "forbidden", "spell-flags"],
	consumers: ["use", "widget"],
	taint: ["taint"],
	font: ["font"],
	unit: ["unit", "aura", "cooldown", "secrets", "power", "restriction", "state"],
	screen: ["screen", "cvar"],
	nameplates: ["nameplate"],
	frames: ["layers", "levels", "portrait", "alpha", "format", "points", "ignored-alpha"],
	sizes: ["natural", "natural-loaded"],
	fontObjects: ["fonts"],
	strings: ["numeric-string"],
	slot: ["slot"],
	open: ["open"],
	text: ["text", "tooltip", "edit", "texture", "bar"],
	engine: ["order", "heal-prediction", "undocumented", "exists", "events", "cvars", "errors", "enumerate-frames", "edit-box"],
	talents: ["talents"],
	character: ["character"],
	group: ["group", "unit-secrets", "timeline", "event"],
	clock: ["clock"],
	moments: ["moment"],
	macros: ["macro"],
	remaining: ["span", "range", "default", "pace", "click"],
};
const groupOf = (question) => Object.keys(GROUPS).find((g) => GROUPS[g].includes(question.split(".")[0])) ?? "other";
/** The amounts and names of these depend on the character, the target and the settings of the player. Of the macro conditions, those about the
 * situation itself have to be right. */
const PERSONAL = /^(unit|aura|cooldown|power|cvar|moment|default|macro(?!\.(line\.(?!target$).*|(no)?combat|exists|group|group:party|@player,(?!raid$).*|@target,exists|@none,exists)$))\./;
/** Not comparable: another addon had moved the minimap, the client names its own render target, the time of a frame is not exact, only the client has a mouse, and how
 * fast power and speech go depends on the character and the computer. Only the PTR refuses to divide by zero. */
const NOT_COMPARABLE = /^(layers\.minimap|portrait\.texture|alpha\.during|points\.parent-without-points\.mouse|pace\..*|click\..*|error\.lua\.index\.nan-key)$/;
/** The first version of the probe asked these without a second unit. */
const CHANGED_SINCE_FIRST = /^unit\..*\.(UnitCanAttack|UnitReaction|UnitThreatSituation)$/;

function fail(message) {
	console.error(message);
	process.exit(2);
}

const flags = { json: false, only: undefined };
const files = [];
for (let args = process.argv.slice(2), i = 0; i < args.length; i++) {
	if (args[i] === "--json") flags.json = true;
	else if (args[i] === "--only") flags.only = args[++i]?.split(",");
	else if (args[i].startsWith("--")) fail(`unknown option ${args[i]}`);
	else files.push(path.resolve(args[i]));
}
for (const group of flags.only ?? []) if (!GROUPS[group]) fail(`unknown group ${group}, use ${Object.keys(GROUPS).join(", ")}`);
if (!files.length) {
	const folder = path.join(HERE, "client");
	const names = readdirSync(folder).filter((name) => name.endsWith(".json")).sort((a, b) => a.localeCompare(b, "en", { numeric: true }));
	files.push(...names.map((name) => path.join(folder, name)));
}
if (!files.length) fail("no client file");
const engine = process.env.MECHA_ENGINE && path.resolve(process.env.MECHA_ENGINE);
if (!engine || !existsSync(engine)) fail("set MECHA_ENGINE to the wow-sim binary");

/** "party-1-Normal+Combat+Map+target creature", or as the first probe wrote it, "party+combat+target". */
function situation(key) {
	const parts = key.split("+");
	const [, kind, difficulty] = /^([a-z]+)(?:-(\d+))?/.exec(parts[0]) ?? fail(`cannot read the situation "${key}"`);
	const has = (name) => parts.includes(name) || parts.includes(name.toLowerCase());
	const target = parts.find((p) => p.startsWith("target"));
	return {
		kind,
		difficulty: Number(difficulty ?? (kind === "party" ? 1 : 0)),
		// The first probe did not note the map restriction. Its answers show one in the dungeon and none in the scenario.
		map: has("Map") || (kind !== "none" && kind !== "scenario" && !difficulty),
		combat: has("Combat"),
		encounter: has("Encounter"),
		keystone: has("ChallengeMode"),
		pvp: has("PvPMatch"),
		target: target && (target === "target player" ? "player" : "creature"),
	};
}

/** The player's own nameplate settings, which the probe may note in one run of a file only. Its answers are `ok: "current", "default"`. */
function nameplateSettings(runs) {
	const settings = {};
	for (const [question, answer] of Object.values(runs).flatMap((client) => Object.entries(client))) {
		const name = /^nameplate\.cvar\.(.+)$/.exec(question)?.[1];
		const [, current, byDefault] = /^ok: "([^"]*)", "([^"]*)"$/.exec(answer) ?? [];
		if (name && current !== undefined && current !== byDefault) settings[name] = current;
	}
	return settings;
}

/** The creatures with a nameplate that the client listed, and the token of the one that was the target. */
function nameplatesOf(client) {
	// The list is a quoted text in the answer: its quotes have a backslash.
	const list = (client["nameplate.tokens"] ?? "").replace(/\\"/g, '"');
	const count = Number(/^ok: (\d+),/.exec(list)?.[1] ?? 0);
	const target = /(?:"|; )(\d+) "NamePlate\d+" target\(true\)/.exec(list)?.[1];
	// The list has the tokens in order, and Mecha gives the lowest free one: the target's place in the list.
	const place = [...list.matchAll(/(\d+) "NamePlate\d+"/g)].findIndex((entry) => entry[1] === target) + 1;
	return { count, target: place };
}

/** The Lua that brings the client into the situation and lets the probe ask everything once. */
function script(run) {
	const { kind, difficulty, map, combat, encounter, keystone, pvp, target } = situation(run.key);
	const scale = /^ok: .*, ([\d.]+), [\d.]+$/.exec(run.client["screen.uiparent"] ?? "")?.[1];
	const steps = [`A_Admin.SetPartySize(${"unit.party1.UnitName" in run.client ? 1 : 0})`]; // Mecha starts in a full group.
	if (scale) steps.push(`UIParent:SetScale(${scale})`);
	if (kind !== "none") {
		steps.push(`Mecha.EnterInstance({ name = "Client Probe", type = "${kind}", difficulty = ${difficulty}, maxPlayers = 5, restricted = ${map} })`);
	}
	if (pvp) steps.push("A_Admin.SetRestrictionContext(false, 0, 3, 0, 0, false)");
	if (keystone) steps.push("Mecha.StartKeystone()");
	const plates = nameplatesOf(run.client);
	const knownTarget = run.client["unit.target.UnitName"]?.startsWith('ok: "') && run.client["unit.target.UnitGUID"]?.startsWith('ok: "');
	if (run.client["unit.target.UnitIsUnit"] === "ok: true") steps.push(`TargetUnit("player")`);
	// On a restricted map only the names of the group are public.
	else if (target && map && knownTarget && "unit.party1.UnitName" in run.client) steps.push(`TargetUnit("party1")`);
	else if (target && !plates.target) steps.push(`A_Admin.SetTarget("Probe Target", 90, 1, ${target === "creature"})`);
	// The boss has the first nameplate. What else had one while the player did not fight was the target or shown by a setting.
	if ("unit.nameplate1.UnitName" in run.client && !encounter) {
		for (const [name, value] of Object.entries(run.settings)) steps.push(`SetCVar(${luaString(name)}, ${luaString(value)})`);
		steps.push(`SetCVar("nameplateShowAll", 1)`, `Mecha.SetEnemies(${plates.count || 1})`);
	}
	if (encounter) steps.push("Mecha.StartEncounter()");
	else if (combat) steps.push("Mecha.EnterCombat()");
	// Where the target had a nameplate, it is the creature of that plate.
	if (plates.target) steps.push("Mecha.AdvanceTime(0.1)", `A_Admin.TargetWorldUnit(UnitGUID("nameplate${plates.target}"))`);
	// These answers come some seconds later, and one from the chat that the player opens before the logout.
	const late = "slot.after-chat" in run.client || "alpha.after" in run.client
		? `Mecha.AdvanceTime(${"clock.elapsed" in run.client ? 5 : 1.5}) ChatFrameUtil.ActivateChat(ChatFrame1EditBox) A_Admin.FireEvent("PLAYER_LOGOUT")`
		: "";
	return `
assert(loadstring(${luaString(readFileSync(MECHA_LUA, "utf8"))}, "=mecha.lua"))()
${readFileSync(path.join(CLI_LUA, "emit.lua"), "utf8")}
-- What the probe noted at the moment of an event, on the way in and out.
local function moments()
	for key, answers in pairs(MechaProbeDB and MechaProbeDB.moments or {}) do
		for question, answer in pairs(answers) do emit({ t = "moment", key = key, question = question, answer = answer }) end
	end
end
local ok, message = pcall(function()
	${steps.join("\n\t")}
	-- One frame: chat and unit events have arrived. The probe's own check, five seconds after login, has not.
	Mecha.AdvanceTime(0.1)
	moments()
	MechaProbeDB = nil
	SlashCmdList.MECHAPROBE("short")
	${late}
end)
if not ok then emit({ t = "failed", message = message }) end
for key, answers in pairs(MechaProbeDB and MechaProbeDB.runs or {}) do
	for question, answer in pairs(answers) do emit({ t = "answer", key = key, question = question, answer = answer }) end
end
if MechaProbeDB then MechaProbeDB.moments = {} end
pcall(Mecha.Reset)
moments()
`;
}

const work = mkdtempSync(path.join(tmpdir(), "mecha-probe-"));
const { addons } = resolveAddons({ paths: [PROBE], dependencies: [] });
const stage = new Stage(addons);
const children = new Set();
process.on("exit", () => children.forEach((child) => child.kill("SIGKILL")));

/** Files repeat situations, and Mecha answers the same script the same way: run it once. */
const asked = new Map();
async function ask(run, index) {
	const id = script(run) + run.client["screen.physical"];
	if (!asked.has(id)) asked.set(id, simulate(run, index));
	const { mecha, moments, mechaKey } = await asked.get(id);
	Object.assign(run, { mecha, moments, mechaKey });
}

async function simulate({ key, client, settings }, index) {
	const run = { key, client, settings };
	const file = path.join(work, `${index}.lua`);
	const wtf = path.join(work, `wtf${index}`);
	mkdirSync(wtf);
	writeFileSync(file, script(run));
	const size = /^ok: (\d+), (\d+)$/.exec(run.client["screen.physical"] ?? "") ?? [0, 1600, 1200];
	const args = ["--session-wtf-path", wtf, "--exec-lua", `@${file}`, "dump-tree", "--filter", "__none__", "--width", size[1], "--height", size[2]];
	const child = spawn(engine, args.map(String), { env: engineEnv(stage), stdio: ["ignore", "pipe", "pipe"] });
	children.add(child);
	let output = "";
	for (const stream of [child.stdout, child.stderr]) stream.setEncoding("utf8").on("data", (text) => (output += text));
	const timer = setTimeout(() => child.kill("SIGKILL"), TIMEOUT_MS);
	const exit = await new Promise((resolve) => {
		child.on("error", (e) => resolve(String(e)));
		child.on("close", (code, signal) => resolve(signal ?? code));
	});
	clearTimeout(timer);
	children.delete(child);
	run.mecha = {};
	run.moments = {};
	for (const line of output.split("\n")) {
		if (!line.startsWith("@@MECHA ")) continue;
		const event = JSON.parse(line.slice(8));
		if (event.t === "failed") throw new Error(`"${run.key}": ${event.message}`);
		if (event.t === "moment") {
			run.moments[event.key] ??= {};
			run.moments[event.key][event.question] ??= event.answer;
		}
		if (event.t !== "answer") continue;
		run.mecha[event.question] = event.answer;
		run.mechaKey = event.key;
	}
	if (!Object.keys(run.mecha).length) throw new Error(`"${run.key}": no answers (exit ${exit})\n${output.trim().split("\n").slice(-10).join("\n")}`);
	return run;
}

/** The probe's own line numbers change with its version. */
const normal = (answer) =>
	answer
		.replace(/(MechaProbe\.lua):\d+:/g, "$1:N:")
		// The PTR names what was called. The released clients, and so Mecha, do not.
		.replace(/attempt to call \w+ '[^']*' \((a \w+ value)\)/g, "attempt to call $1");
/** The answer without its public amounts: ok: 5, "a" becomes ok: number, string. */
const kind = (answer) =>
	answer.startsWith("ERROR") ? answer : answer.replace(/"(?:[^"\\]|\\.)*"/g, "string").replace(/(^|[\s,])-?\d[\d.e+-]*/g, "$1number").replace(/\b(true|false)\b/g, "boolean");

function numbersAgree(a, b) {
	const number = /-?\d+(?:\.\d+)?(?:e[+-]?\d+)?/g;
	if (a.startsWith("ERROR") || a.replace(number, "#") !== b.replace(number, "#")) return false;
	const [x, y] = [a.match(number) ?? [], b.match(number) ?? []];
	return x.every((v, i) => Math.abs(v - y[i]) <= TOLERANCE);
}

function compare(run, first = !("secrets.HasSecretRestrictions" in run.client)) {
	for (const [question, raw] of Object.entries(run.client)) {
		if (first && CHANGED_SINCE_FIRST.test(question)) continue;
		if (NOT_COMPARABLE.test(question)) continue;
		const client = normal(raw);
		const mecha = question in run.mecha ? normal(run.mecha[question]) : undefined;
		let status = "differs";
		if (mecha === undefined) status = "missing";
		else if (client === mecha || numbersAgree(client, mecha)) status = "same";
		else if (PERSONAL.test(question) && kind(client) === kind(mecha)) status = "same kind";
		rows.push({ situation: run.key, question, group: groupOf(question), status, client, mecha });
	}
	// Fields and units that only exist in Mecha. Other questions are new in the probe and have no client answer yet.
	for (const [question, mecha] of Object.entries(run.mecha)) {
		if (question in run.client) continue;
		if (question.startsWith("FAILED.") || (/^(aura|unit)\./.test(question) && !(first && CHANGED_SINCE_FIRST.test(question)))) {
			rows.push({ situation: run.key, question, group: groupOf(question), status: "extra", client: undefined, mecha: normal(mecha) });
		} else unanswered.add(question);
	}
}

/** The events that both sides saw in the same situation. */
function compareMoments(client, runs) {
	const mecha = Object.assign({}, ...runs.map((run) => run.moments));
	for (const [key, answers] of Object.entries(client ?? {})) {
		if (!mecha[key]) {
			notReproduced.add(key);
			continue;
		}
		const named = (list) => Object.fromEntries(Object.entries(list).map(([question, answer]) => [`moment.${key.split(" in ")[0]}.${question}`, answer]));
		compare({ key: key.split(" in ")[1], client: named(answers), mecha: named(mecha[key]) }, false);
	}
}

const rows = [];
const notReproduced = new Set();
const unanswered = new Set();
const results = [];
const started = Date.now();
try {
	const clientMoments = {};
	const runs = files.flatMap((file) => {
		const data = JSON.parse(readFileSync(file, "utf8"));
		clientMoments[path.basename(file)] = data.moments;
		const settings = nameplateSettings(data.runs);
		return Object.entries(data.runs).map(([key, client]) => ({ file: path.basename(file), key, client, settings }));
	});
	const queue = runs.map((run, index) => () => ask(run, index));
	await Promise.all(Array.from({ length: Math.min(MAX_JOBS, queue.length) }, async () => {
		for (let next; (next = queue.shift()); ) await next();
	}));
	for (const file of files.map((f) => path.basename(f))) {
		rows.length = 0;
		const own = runs.filter((run) => run.file === file);
		for (const run of own) compare(run);
		compareMoments(clientMoments[file], runs);
		const chosen = rows.filter((row) => !flags.only || flags.only.includes(row.group));
		// The same question with the same two answers in several situations is one difference.
		const differences = new Map();
		for (const { situation, question, group, status, client, mecha } of chosen) {
			if (status.startsWith("same")) continue;
			const id = [question, status, client, mecha].join("\0");
			if (!differences.has(id)) differences.set(id, { question, group, status, client, mecha, situations: [] });
			differences.get(id).situations.push(situation);
		}
		const groups = {};
		for (const { group, status } of chosen) {
			groups[group] ??= { total: 0, same: 0, "same kind": 0, differs: 0, missing: 0, extra: 0 };
			groups[group].total++;
			groups[group][status]++;
		}
		results.push({ file, groups, differences: [...differences.values()].sort((a, b) => a.group.localeCompare(b.group) || a.question.localeCompare(b.question)) });
	}
} catch (error) {
	console.error(error.message);
	process.exitCode = 2;
} finally {
	stage.remove();
	rmSync(work, { recursive: true, force: true });
}

if (!process.exitCode) {
	const differ = results.some((r) => r.differences.length);
	if (flags.json) console.log(JSON.stringify({ engine, ok: !differ, results, eventsNotReproduced: [...notReproduced].sort(), withoutClientAnswer: [...unanswered].sort() }, null, 2));
	else {
		for (const { file, groups, differences } of results) {
			console.log(file);
			for (const { group, question, status, client, mecha, situations } of differences) {
				console.log(`${status.toUpperCase().padEnd(8)} ${group.padEnd(10)} ${question}  [${situations.join(" | ")}]`);
				if (client !== undefined) console.log(`         client ${client}`);
				if (mecha !== undefined) console.log(`         mecha  ${mecha}`);
			}
			console.log(`\n${"group".padEnd(12)}${["total", "same", "same kind", "differs", "missing", "extra"].map((c) => c.padStart(11)).join("")}`);
			for (const [group, c] of Object.entries(groups).sort()) {
				console.log(group.padEnd(12) + [c.total, c.same, c["same kind"], c.differs, c.missing, c.extra].map((n) => String(n).padStart(11)).join(""));
			}
			console.log(`${differences.length} different answers\n`);
		}
		if (notReproduced.size) console.log(`Events of the client that Mecha did not produce in the same situation:\n  ${[...notReproduced].sort().join("\n  ")}`);
		if (unanswered.size) console.log(`${unanswered.size} questions of the probe have no client answer yet.`);
		console.log(`${((Date.now() - started) / 1000).toFixed(1)} s`);
	}
	process.exitCode = differ ? 1 : 0;
}
