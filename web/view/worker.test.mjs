import assert from 'node:assert/strict'
import { randomFillSync } from 'node:crypto'
import { readFileSync } from 'node:fs'
import { test } from 'node:test'
import { engine } from '../test/engine.mjs'
import { DiskFile } from '../test/worker.mjs'

test('a rejected replacement preserves the original file for lazy image reads', async () => {
  const e = await engine()
  const { id } = e.ask('create_node', { type: 'RECTANGLE', width: 20, height: 20, fills: '#3355EE' })
  const png = e.call('export', JSON.stringify({ id, format: 'PNG' }))
  const big = Buffer.concat([png, randomFillSync(Buffer.alloc(128 * 1024))])
  const { image } = JSON.parse(new TextDecoder().decode(e.call('take_image', big)))
  e.ask('create_style', { type: 'FILL', name: 'Internal', fills: '#987123' })
  e.ask('create_node', { type: 'RECTANGLE', x: 50, y: 0, width: 40, height: 40, fills: [{ type: 'IMAGE', image, scaleMode: 'FILL' }] })
  const bytes = e.save(), file = new DiskFile(bytes)
  const page = readFileSync(new URL('../../engine/target/Inkplane-viewer.html', import.meta.url), 'utf8')
  const packed = page.match(/id="engine">([^<]+)</)[1]
  let answer, reads = 0
  globalThis.self = {}
  globalThis.postMessage = data => { answer = data }
  globalThis.FileReaderSync = class { readAsArrayBuffer(part) { reads++; return part.read() } }
  await import('./worker.js')
  const send = async data => {
    answer = null
    await self.onmessage({ data })
    return answer
  }
  assert.deepEqual(await send({ type: 'open', file, engine: 'bad' }), { type: 'error', code: 'engine' })
  const opened = await send({ type: 'open', file, engine: packed })
  assert.deepEqual(opened.pages, ['Page 1'])
  assert.equal((await send({ type: 'page', index: 0 })).index, 0)
  assert.deepEqual(await send({ type: 'page', index: 1 }), { type: 'error', code: 'page' })
  const gone = new DiskFile(bytes)
  gone.isGone = true
  for (const other of [gone, new DiskFile(Buffer.from('wrong file'))])
    assert.deepEqual(await send({ type: 'open', file: other }), { type: 'error', code: 'file' })
  const before = reads
  const draw = { type: 'draw', zoom: 1, x: 0, y: 0, width: 128, height: 48 }
  const frame = await send(draw)
  assert.ok(reads > before)
  assert.equal(frame.colorSpace, 'srgb')
  e.open(bytes)
  const pixels = new Uint8Array(frame.pixels)
  assert.deepEqual(pixels, e.call('draw', '', 1, 0, 0, 128, 48))
  assert.deepEqual(Array.from(pixels.slice(4 * (128 * 20 + 70), 4 * (128 * 20 + 70) + 4)), [51, 85, 238, 255])
  assert.deepEqual(await send({ ...draw, width: 9000 }), { type: 'error', code: 'draw' })
  assert.equal(await send({ type: 'save' }), null)
  e.ask('set_color_profile', { profile: 'DISPLAY_P3' })
  assert.equal((await send({ type: 'open', file: new DiskFile(e.save()) })).type, 'opened')
  assert.equal((await send(draw)).colorSpace, 'display-p3')
})
