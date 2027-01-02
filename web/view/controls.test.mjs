import assert from 'node:assert/strict'
import { test } from 'node:test'
import { command, raster } from './controls.mjs'

test('only the enclosing same-origin page can send a bounded viewer command', () => {
  const origin = 'https://team.invalid', parent = {}
  const event = { source: parent, origin, data: { type: 'inkplane:open', file: new Blob(['data']) } }
  const send = (data, extra = {}) => command({ ...event, data, ...extra }, parent, origin)
  assert.deepEqual(send(event.data), { type: 'open', file: event.data.file })
  assert.equal(send(event.data, { source: {} }), null)
  assert.equal(send(event.data, { origin: origin + '.example' }), null)
  assert.equal(command({ ...event, origin: 'null' }, parent, 'null'), null)
  assert.equal(command(event, null, origin), null)
  assert.equal(send({ type: 'inkplane:open', file: new ArrayBuffer(4) }).file.size, 4)
  for (const file of [undefined, null, 'https://team.invalid/file', {}, new Blob(), new ArrayBuffer(0)]) {
    assert.equal(send({ type: 'inkplane:open', file }), null)
  }
  for (const type of ['edit', 'save', 'ask', 'import', 'share', 'download', 'view']) {
    assert.equal(send({ type: 'inkplane:' + type }), null)
  }
  for (const index of [-1, 0.3, 2 ** 32, '2', NaN, Infinity]) assert.equal(send({ type: 'inkplane:page', index }), null)
  for (const scale of [-1, 0, '1', NaN, Infinity, 129]) assert.equal(send({ type: 'inkplane:zoom', scale }), null)
  assert.deepEqual(send({ type: 'inkplane:page', index: 1, save: true }), { type: 'page', index: 1 })
  assert.deepEqual(send({ type: 'inkplane:zoom', scale: 1.25 }), { type: 'zoom', scale: 1.25 })
  assert.deepEqual(send({ type: 'inkplane:fit' }), { type: 'fit' })
})

test('a high density or very wide display stays inside the frame budget', () => {
  assert.deepEqual(raster(420, 280, 2), { width: 840, height: 560, ratio: 2 })
  for (const [w, h] of [[8192, 4000], [10000, 40], [90, 5000], [1, 1], [2000, 3000]]) {
    const { width, height, ratio } = raster(w, h, 3)
    assert.ok(width * height <= 4194304 && Math.max(width, height) <= 4096)
    assert.ok(width > 0 && height > 0 && ratio > 0)
    assert.ok(Math.abs(width - w * ratio) <= 1 && Math.abs(height - h * ratio) <= 1)
  }
})
