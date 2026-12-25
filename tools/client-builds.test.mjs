import assert from 'node:assert/strict';
import { test } from 'node:test';
import { isLater } from './client-builds.mjs';

test('a later patch or build is newer', () => {
  assert.ok(isLater('12.2.0.71700', '12.2.0.71601'));
  assert.ok(isLater('12.2.5.71000', '12.2.0.71601'), 'a later patch, although its build number is smaller');
  assert.ok(isLater('12.10.0.1', '12.9.0.2'), 'numbers, not text');
  assert.ok(!isLater('12.2.0.71601', '12.2.0.71601'));
  assert.ok(!isLater('12.1.7.71900', '12.2.0.71601'));
});
