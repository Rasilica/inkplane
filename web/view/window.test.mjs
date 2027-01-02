import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { test } from 'node:test'
import { Element, FakeEvent, openPage } from '../test/dom.mjs'
import { command, raster } from './controls.mjs'

test('a failed replacement keeps the old page usable and a pan queues just one new frame', async () => {
  const doc = openPage(readFileSync(new URL('index.html', import.meta.url), 'utf8'))
  const $ = selector => doc.querySelector(selector)
  const queue = [], frames = [], messages = []
  let worker
  class Viewer {
    constructor() { worker = this }
    postMessage(data) { messages.push(data) }
    answer(data) { this.onmessage({ data }) }
  }
  doc.createDocumentFragment = () => new Element('fragment')
  Object.defineProperty($('#pages'), 'selectedIndex', { value: 0, writable: true })
  Object.defineProperty($('#pages'), 'length', { get() { return this.options.length } })
  $('canvas').getContext = () => ({ putImageData: pixels => frames.push(pixels) })
  Object.assign(globalThis, {
    window: globalThis, parent: globalThis, origin: 'https://example.com', command, raster, Worker: Viewer,
    Option: class extends Element { constructor(text) { super('option'); this.textContent = text } },
    ResizeObserver: class { observe() {} }, requestAnimationFrame: f => queue.push(f),
  })
  await import('./view.js')
  const file = new Blob(['example'])
  $('#file').files = [file]
  $('#file').onchange()
  assert.equal(messages.at(-1).type, 'open')
  assert.ok($('#open').disabled)
  worker.answer({ type: 'opened', pages: ['Start', 'End'], index: 0, box: [0, 0, 810, 500] })
  const frame = { type: 'frame', pixels: new ArrayBuffer(4), width: 1, height: 1, colorSpace: 'srgb' }
  queue.shift()()
  const first = messages.at(-1)
  assert.equal(first.type, 'draw')
  const key = key => $('main').onkeydown({ key, target: $('canvas'), preventDefault() {} })
  for (let i = 0; i < 20; i++) key('ArrowRight')
  assert.equal(queue.length, 0)
  worker.answer(frame)
  assert.equal(queue.length, 1)
  queue.shift()()
  assert.equal(messages.at(-1).x, first.x + 20 * 48)
  worker.answer(frame)
  assert.equal(frames.length, 2)
  $('#pages').selectedIndex = 1
  $('#pages').onchange()
  assert.deepEqual(messages.at(-1), { type: 'page', index: 1 })
  worker.answer({ type: 'page', index: 1, box: [0, 0, 810, 500] })
  queue.shift()()
  window.ondrop({ preventDefault() {}, dataTransfer: { files: [file] } })
  worker.answer(frame)
  assert.equal(frames.length, 2)
  worker.answer({ type: 'error', code: 'file' })
  assert.equal($('#pages').selectedIndex, 1)
  assert.ok($('#status').textContent)
  $('#more').onclick()
  assert.equal($('#scale').textContent, '125%')
  $('#fit').onclick()
  assert.equal($('#scale').textContent, '100%')
  assert.equal($('#status').textContent, '')
  assert.equal(queue.length, 1)
  queue.shift()()
  worker.answer(frame)
  const canvas = $('canvas')
  canvas.setPointerCapture = pointer => assert.equal(pointer, 42)
  canvas.dispatchEvent(new FakeEvent('pointerdown', { pointerId: 42, clientX: 30, clientY: 20 }))
  canvas.dispatchEvent(new FakeEvent('pointermove', { pointerId: 42, clientX: 28, clientY: 8 }))
  canvas.dispatchEvent(new FakeEvent('lostpointercapture', { pointerId: 42 }))
  canvas.dispatchEvent(new FakeEvent('pointermove', { pointerId: 42, clientX: 55, clientY: 90 }))
  queue.shift()()
  assert.equal(messages.at(-1).x, first.x + 2)
  assert.equal(messages.at(-1).y, first.y + 12)
  worker.answer(frame)
  assert.equal(canvas.dispatchEvent(new FakeEvent('wheel', { deltaY: -20, offsetX: 90, offsetY: 140 })), false)
  assert.equal($('#scale').textContent, '116%')
  key('0')
  key('-')
  assert.equal($('#scale').textContent, '80%')
  key('+')
  assert.equal($('#scale').textContent, '100%')
  $('#less').onclick()
  assert.equal($('#scale').textContent, '80%')
  // A page on disk reads the file itself, because WebKit does not let its worker do so.
  globalThis.origin = 'null'
  $('#file').files = [file]
  $('#file').onchange()
  await new Promise(resolve => setTimeout(resolve, 10))
  assert.equal(new TextDecoder().decode(messages.at(-1).file), 'example')
  worker.answer({ type: 'error', code: 'file' })
  $('#about').onclick()
  assert.ok($('dialog').open)
  $('#close').onclick()
  assert.ok(!$('dialog').open)
})
