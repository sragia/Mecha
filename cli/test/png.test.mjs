import assert from 'node:assert/strict';
import { test } from 'node:test';
import { cropImage, decodePng, encodePng, pixelAt } from '../src/png.mjs';

test('crops and round-trips a png', () => {
  const image = { width: 4, height: 3, pixels: Buffer.from(Array.from({ length: 48 }, (_, i) => (i % 4 === 3 ? 255 : i * 5))) };
  const back = decodePng(encodePng(image));
  assert.deepEqual([back.width, back.height], [4, 3]);
  const cropped = cropImage(back, { x: 1, y: 1, width: 2, height: 2 });
  assert.deepEqual([cropped.width, cropped.height], [2, 2]);
  assert.deepEqual([...pixelAt(cropped, 0, 0)].slice(0, 3), [...pixelAt(image, 1, 1)].slice(0, 3));
});
