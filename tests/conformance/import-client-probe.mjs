#!/usr/bin/env node
// Makes a client file for run-client-probe.mjs from what MechaProbe saved in the game.
//
//   node tests/conformance/import-client-probe.mjs [SavedVariables/MechaProbe.lua] [--out file.json]
//
// Without a file it takes the newest one of the installed clients. Names of characters, realms and accounts and the numbers of
// players are replaced, because client files are public. Look through the result before you commit it all the same.
import { existsSync, readFileSync, readdirSync, statSync, writeFileSync } from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { findWowInstall } from "../../cli/src/paths.mjs";

const CLIENT = path.join(path.dirname(fileURLToPath(import.meta.url)), "client");
const folders = (dir) => (existsSync(dir) ? readdirSync(dir, { withFileTypes: true }).filter((entry) => entry.isDirectory()).map(({ name }) => name) : []);

/** The variables of a SavedVariables file, which holds nothing but constants and tables. */
export function readSaved(source) {
	let at = 0;
	const fail = (what) => {
		throw new Error(`line ${source.slice(0, at).split("\n").length}: ${what}`);
	};
	const token = (pattern) => {
		for (const space = /\s+|--[^\n]*/y; (space.lastIndex = at), space.test(source); ) at = space.lastIndex;
		pattern.lastIndex = at;
		const found = pattern.exec(source);
		if (found) at = pattern.lastIndex;
		return found?.[0];
	};
	const expect = (pattern, what) => token(pattern) ?? fail(`${what} expected`);
	const ESCAPES = { a: 7, b: 8, f: 12, n: 10, r: 13, t: 9, v: 11 };
	// Bytes, because the client writes a character of UTF-8 as it is and Lua may name single bytes.
	const text = (quoted) => {
		const bytes = [];
		const inside = quoted.slice(1, -1);
		for (const [part, number, letter] of inside.matchAll(/\\(\d{1,3})|\\([\s\S])|[^\\]+/g)) {
			if (number) bytes.push(Number(number));
			else if (letter) bytes.push(...(ESCAPES[letter] ? [ESCAPES[letter]] : Buffer.from(letter)));
			else bytes.push(...Buffer.from(part));
		}
		return Buffer.from(bytes).toString("utf8");
	};
	const value = () => {
		const word = expect(/"(?:[^"\\]|\\[\s\S])*"|\{|-?(?:\d[\w.+-]*|\.\d+)|true|false|nil/y, "a value");
		if (word[0] === '"') return text(word);
		if (word !== "{") return word === "nil" ? null : word === "true" || word === "false" ? word === "true" : Number(word);
		const table = {};
		for (let index = 1; !token(/\}/y); token(/[,;]/y)) {
			if (token(/\[/y)) {
				const key = value();
				expect(/\]/y, "]");
				expect(/=/y, "=");
				table[key] = value();
			} else table[index++] = value();
		}
		return table;
	};
	const variables = {};
	for (let name; (name = token(/[A-Za-z_]\w*/y)); ) {
		expect(/=/y, "=");
		variables[name] = value();
	}
	token(/$/y);
	if (at < source.length) fail("a variable expected");
	return variables;
}

/** Names that belong to people: `own` from the folders of the game, and those of the players that the probe met. */
export function anonymize(data, own = []) {
	const names = new Map(own.filter(Boolean).map((name) => [name, "<character>"]));
	const add = (name, kind) => {
		if (!names.has(name)) names.set(name, `<${kind} ${[...names.values()].filter((other) => other.startsWith(`<${kind} `)).length + 1}>`);
	};
	for (const answers of Object.values(data.runs)) {
		for (const [question, answer] of Object.entries(answers)) {
			const unit = /^unit\.(\w+)\.UnitName$/.exec(question)?.[1];
			if (!unit || !answers[`unit.${unit}.UnitGUID`]?.startsWith('ok: "Player-')) continue;
			const [name, realm] = [...answer.matchAll(/"([^"]*)"/g)].map(([, found]) => found);
			if (name) add(name, "name");
			if (realm) add(realm, "realm");
		}
	}
	// Longest first, so that a name inside another one does not break it. Only whole words.
	const list = [...names.keys()].sort((a, b) => b.length - a.length).map((name) => name.replace(/[.*+?^${}()|[\]\\]/g, "\\$&"));
	const known = list.length ? new RegExp(`(?<![\\p{L}\\p{N}])(?:${list.join("|")})(?![\\p{L}\\p{N}])`, "gu") : null;
	const clean = (it) => {
		if (typeof it === "string") {
			const plain = it.replace(/Player-\d+-[0-9A-Fa-f]+/g, "Player-0-00000000").replace(/BNetAccount-\d+-[0-9A-Fa-f]+/g, "BNetAccount-0-000000000000");
			return known ? plain.replace(known, (name) => names.get(name)) : plain;
		}
		if (!it || typeof it !== "object") return it;
		return Object.fromEntries(Object.keys(it).sort().map((key) => [clean(key), clean(it[key])]));
	};
	return clean(data);
}

function newest() {
	const install = findWowInstall();
	const found = [];
	for (const client of install ? folders(install) : []) {
		const accounts = path.join(install, client, "WTF/Account");
		for (const account of folders(accounts)) {
			const file = path.join(accounts, account, "SavedVariables/MechaProbe.lua");
			if (existsSync(file)) found.push(file);
		}
	}
	return found.sort((a, b) => statSync(b).mtimeMs - statSync(a).mtimeMs)[0];
}

/** The account, realms and characters whose folders lie next to the file. */
function namesAround(file) {
	const account = path.resolve(file, "../..");
	if (path.basename(path.dirname(account)) !== "Account") return [];
	const realms = folders(account).filter((name) => name !== "SavedVariables");
	return [path.basename(account), ...realms, ...realms.flatMap((realm) => folders(path.join(account, realm)))];
}

function main(args) {
	const at = args.indexOf("--out");
	const out = at < 0 ? null : args.splice(at, 2)[1];
	const file = args[0] ?? newest();
	if (!file) throw new Error("No client has saved answers yet. Type /mechaprobe in the game, then /reload.");
	const { MechaProbeDB: saved } = readSaved(readFileSync(file, "utf8"));
	if (!saved?.runs) throw new Error(`${file} has no answers of MechaProbe`);
	const { client, runs, moments = {} } = anonymize({ client: saved.client, runs: saved.runs, moments: saved.moments }, namesAround(file));
	const version = /^[\d.]+/.exec(client)?.[0] ?? "unknown";
	const numbers = readdirSync(CLIENT).map((name) => Number(/-probe(\d+)/.exec(name)?.[1] ?? 0));
	const target = out ?? path.join(CLIENT, `${version}-probe${Math.max(0, ...numbers) + 1}.json`);
	writeFileSync(target, `${JSON.stringify({ client, moments, runs }, null, 1)}\n`);
	console.log(`${file}\n  -> ${target}`);
	for (const [key, answers] of Object.entries(runs)) console.log(`${String(Object.keys(answers).length).padStart(6)} answers  ${key}`);
	const failed = Object.values(runs).flatMap((answers) => Object.keys(answers).filter((question) => question.startsWith("FAILED.")));
	if (failed.length) console.log(`Parts of the probe that failed: ${[...new Set(failed)].join(", ")}`);
}

if (process.argv[1] && path.resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
	try {
		main(process.argv.slice(2));
	} catch (error) {
		console.error(error.message);
		process.exitCode = 1;
	}
}
