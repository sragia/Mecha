import assert from 'node:assert/strict';
import path from 'node:path';
import { test } from 'node:test';
import { copyFixture, folder } from '../helpers.mjs';
import { isolated, needsEngine } from './engine.mjs';

test('the menu under the gear: the engine takes it, and its choices change the game', needsEngine, async (t) => {
  Object.assign(process.env, await isolated(t));
  const { Backend } = await import('../../src/backend.mjs');
  const { Recents } = await import('../../src/recents.mjs');
  const { sendRequest } = await import('../../src/control.mjs');
  const dir = folder(t);
  const backend = new Backend({ recents: new Recents(path.join(dir, 'recents.json')), settingsFile: path.join(dir, 'settings.json') });
  t.after(() => backend.quit());
  await backend.open(backend.optionsFor([copyFixture(t, 'MechaFixture')]));

  const { window } = backend.session;
  const send = (menu) => sendRequest(window.endpoint, { SetMenu: { menu } });
  const lua = async (code) => (await backend.session.runLua(code)).values[0];
  backend.flush();
  assert.equal(await send(JSON.parse(window.menu)), 'ok');
  await assert.rejects(send({ groups: [{ title: 'Place' }] }), /missing field/);

  await backend.menuChanged({ id: 'players', value: 20 });
  assert.equal(await lua('return GetNumGroupMembers()'), '20');
  await backend.menuChanged({ id: 'place', value: 'combat' });
  assert.equal(await lua('return InCombatLockdown()'), 'true');
  await backend.menuChanged({ id: 'combat', value: false });
  assert.equal(await lua('return InCombatLockdown()'), 'false');
  assert.equal(backend.menuProblem, null);
});
