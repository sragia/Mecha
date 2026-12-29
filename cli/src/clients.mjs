/**
 * The clients that Mecha simulates. Each has an engine of its own, because the engine is built for one client.
 * `game` and `family` are the client's names in a .toc, `suffixes` what it looks for after an addon's name, best first
 * (engine/src/loader/mod.rs, `active_profile_toc_suffixes`). `spellData` is a file beside the engine that it does not start without, and
 * the command of `wow-cli`, also beside the engine, that downloads it from Blizzard.
 */
export const CLIENTS = {
  retail: {
    label: 'Retail', version: '12.2.0', build: '71601', interface: 120200, uiCommit: 'a8c7d2407d7189ef471eba5a8b6057f14c15d174',
    buildFlags: '--features tools,retail-12-2-0', game: 'Standard', family: 'Mainline',
    suffixes: ['-standard', '_standard', '-mainline', '_mainline', ''],
  },
  forever: {
    label: 'WoW Forever', version: '1.60.1', build: '71619', interface: 16001, uiCommit: '2b3f09328bec9bc7ccc08aa3a15090d0307d86ac',
    buildFlags: '--bin wow-cli --no-default-features --features sound,gui,casc,tools,client-wowforever --target-dir target/forever',
    spellData: { file: 'spells/wowforever/spells.json', command: ['casc', 'sync-forever-spells', '--source', 'cdn', '--output'] },
    game: 'Camelot', family: 'Mainline',
    suffixes: ['-camelot', '_camelot', '-forever', '_forever', '-mainline', '_mainline', ''],
  },
};
export const DEFAULT_CLIENT = 'retail';

/** The arguments without the choice of a client. */
export function withoutClient(argv) {
  const rest = [];
  for (let index = 0; index < argv.length; index++) {
    if (argv[index] === '--') return [...rest, ...argv.slice(index)];
    if (argv[index] === '--client') index++;
    else if (!argv[index].startsWith('--client=')) rest.push(argv[index]);
  }
  return rest;
}

/** The client that the command line (`--client forever`) or else MECHA_CLIENT asks for. It may be a name that does not exist. */
export function chosenClient(argv, env, usual = DEFAULT_CLIENT) {
  const end = argv.indexOf('--');
  const own = end < 0 ? argv : argv.slice(0, end);
  const at = own.findLastIndex((arg) => arg === '--client' || arg.startsWith('--client='));
  const asked = at < 0 ? env.MECHA_CLIENT : own[at] === '--client' ? own[at + 1] : own[at].slice('--client='.length);
  return asked || usual;
}
