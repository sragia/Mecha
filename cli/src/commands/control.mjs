import { Backend } from '../backend.mjs';
import { EXIT } from '../errors.mjs';
import { frontByMessage, wrapEngine } from '../panel.mjs';

/** The backend of a control window that started it: the protocol on stdin and stdout, nothing else. */
export async function control(options) {
  // Text for a terminal must not get between the messages.
  const say = options.verbose ? (lines) => process.stderr.write(`${[lines].flat().join('\n')}\n`) : () => {};
  const backend = new Backend({ say, program: () => wrapEngine(), ...frontByMessage() });
  for (const signal of ['SIGINT', 'SIGTERM', 'SIGHUP']) process.once(signal, () => backend.quit());
  const gone = backend.attach(process.stdin, process.stdout);
  await Promise.race([gone, backend.ended]);
  await backend.quit(); // also when the window crashed
  process.stdin.destroy();
  return EXIT.ok;
}
