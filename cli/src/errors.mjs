/** Exit codes. Agents rely on these; see README.md before changing one. */
export const EXIT = {
  ok: 0,
  failed: 1, // a test failed, or the addon has errors
  usage: 2,
  load: 3, // the engine, or the addon, did not load
  noTests: 4,
};

/** An expected failure: printed as one message, without a JS stack. */
export class CliError extends Error {
  constructor(message, exitCode = EXIT.usage) {
    super(message);
    this.exitCode = exitCode;
  }
}
