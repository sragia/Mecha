import { inspectAddon, tocOutdated } from '../addons.mjs';
import { apiReferences } from '../api.mjs';
import { resolveAddons } from '../config.mjs';
import { runEngine } from '../engine.mjs';
import { EXIT } from '../errors.mjs';
import { execSource } from '../execlua.mjs';
import { TARGET } from '../paths.mjs';
import { blockedLines, dim, errorLines, green, json, print, problemLine, red, seconds, unmodelledLines, yellow } from '../report.mjs';
import { Stage } from '../stage.mjs';

export async function check(options) {
  const { addons, dependencies } = resolveAddons(options);
  const inspections = addons.map((addon) => ({ addon, ...inspectAddon(addon) }));
  const loaded = new Set([...addons, ...dependencies].map(({ name }) => name.toLowerCase()));
  const missingDependencies = inspections.flatMap(({ addon, toc }) =>
    toc.dependencies.filter((name) => !loaded.has(name.toLowerCase()) && !/^Blizzard_/i.test(name)).map((name) => ({ addon: addon.name, name })),
  );
  const api = apiReferences(inspections);
  const stage = new Stage([...addons, ...dependencies]);
  try {
    const run = await runEngine(stage, null, {
      exec: execSource({ library: Boolean(options.scenario), scenario: options.scenario, probe: api.names }),
      options,
    });
    const { unmodelled, unknown } = api.classify(run);
    const report = {
      ok: true,
      client: `${TARGET.version}.${TARGET.build}`,
      addons: addons.map(({ name, dir }) => ({ name, dir })),
      scenario: options.scenario ?? null,
      durationMs: run.durationMs,
      toc: inspections.map(({ addon, toc }) => ({ addon: addon.name, interfaces: toc.interfaces, outdated: tocOutdated(toc) })),
      missingDependencies,
      problems: inspections.flatMap(({ problems }) => problems),
      errors: run.errors.filter(({ origin }) => origin === 'addon'),
      blocked: run.blocked.filter(({ origin }) => origin === 'addon'),
      unmodelledCalls: run.unmodelled,
      unmodelledApi: unmodelled,
      unknownApi: unknown,
      noise: { errors: run.errors.filter(({ origin }) => origin !== 'addon'), blocked: run.blocked.filter(({ origin }) => origin !== 'addon') },
      failedStep: run.failedStep,
    };
    report.ok = !report.failedStep && ['problems', 'errors', 'blocked', 'missingDependencies'].every((key) => !report[key].length);
    if (options.json) json(report);
    else print(render(report));
    if (report.failedStep) return EXIT.load;
    return report.ok ? EXIT.ok : EXIT.failed;
  } finally {
    stage.remove();
  }
}

const apiLine = ({ name, addon, file, line }) => `    ${name} ${dim(`${addon}, ${file.split(/[\\/]/).pop()}:${line}`)}`;
const listed = (title, items, limit) =>
  items.length ? [yellow(title), ...items.slice(0, limit).map(apiLine), ...(items.length > limit ? [dim(`    ... ${items.length - limit} more (--json lists all)`)] : [])] : [];

function render(report) {
  const lines = [
    ...report.problems.map(problemLine),
    ...report.errors.flatMap((error) => errorLines(error)),
    ...blockedLines(report.blocked),
    ...report.missingDependencies.map(({ addon, name }) => `${red('error')} ${addon} needs ${name}, which is not loaded; add --dep <path or name>`),
    ...report.toc.filter(({ outdated }) => outdated).map(({ addon, outdated }) => `${yellow('toc')} ${addon}: ${outdated}`),
    ...unmodelledLines(report.unmodelledCalls),
    ...listed('In 12.2, but not simulated. They give default answers, so results that depend on them prove nothing:', report.unmodelledApi, 10),
    ...listed('Not in the 12.2 API documentation and nil here:', report.unknownApi, 10),
  ];
  if (report.failedStep) lines.push(`${red('error')} ${report.failedStep.name}: ${report.failedStep.message}`);
  const noise = report.noise.errors.length + report.noise.blocked.length;
  if (noise) lines.push(dim(`${noise} problem(s) in Blizzard code or the engine, not caused by the addon (--json lists them)`));
  const names = report.addons.map(({ name }) => name).join(', ');
  const counts = `${report.problems.length + report.errors.length} error(s), ${report.blocked.length} blocked action(s)`;
  lines.push(`${report.ok ? green('ok') : red('failed')} ${names}: ${counts} in ${seconds(report.durationMs)}`);
  return lines;
}
