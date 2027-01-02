// The window on a page whose workers may not read files, as WebKit has it for a page on disk.
import assert from 'node:assert/strict'
import test from 'node:test'
import { load } from './modules.mjs'
import { openWindow } from './page.mjs'
import { disk, MemoryFile } from './worker.mjs'

disk.isBlind = true
const w = await openWindow(), { ask } = w
const files = await load('files')
const layers = async () => (await ask('get_document')).pages[0].layerCount

test('documents and drawings are opened from bytes that the page reads', async () => {
  await ask('create_node', { type: 'RECTANGLE', width: 10, height: 10 })
  const saved = new MemoryFile([await (await files.pack()).arrayBuffer()], '시안.inkplane')
  await files.newDocument()
  await files.openFile(new MemoryFile(['<p>web</p>'], 'page.html'))
  assert.equal((await ask('query_nodes', { type: 'TEXT' })).total, 1)
  // What is asked while a file is read comes after it.
  const [, , count] = await Promise.all([ask('open', { from: saved }), ask('create_node', { type: 'ELLIPSE', width: 5, height: 5 }), layers()])
  assert.equal(count, 2)
  assert.deepEqual(w.errors, [])
})

test('a file that cannot be read is told, and the next one opens', async () => {
  const gone = new MemoryFile(['x'], 'gone.inkplane')
  gone.arrayBuffer = () => Promise.reject(Error('NotReadableError'))
  await assert.rejects(ask('open', { from: gone }), /NotReadable/)
  assert.equal(await layers(), 2)
})

test('the worker receives ownership of file bytes without detaching the original file', async () => {
  const file = new MemoryFile([await (await files.pack()).arrayBuffer()], 'copy.inkplane')
  const expected = await layers()
  const thread = Worker.last
  const send = thread.postMessage
  let transferred = false
  thread.postMessage = function (message, transfer) {
    if (message.name !== 'open') return send.call(this, message, transfer)
    const copy = structuredClone(message, { transfer })
    transferred = message.args.from.data.byteLength === 0
    return send.call(this, copy)
  }
  try {
    await ask('open', { from: file })
    assert.equal(transferred, true)
    assert.equal((await file.arrayBuffer()).byteLength, file.size)
    assert.equal(await layers(), expected)
  } finally { thread.postMessage = send }
})

test('reading an image range borrows the transferred bytes', async () => {
  const { runInContext } = await import('node:vm')
  const inside = Worker.last.inside
  const data = new ArrayBuffer(8)
  const range = runInContext('cut', inside)({ data }, 1, 4)
  assert.equal(range.buffer, data)
  assert.equal(range.byteOffset, 1)
  assert.equal(range.byteLength, 3)
})

test('keeping an autosave does not read a second copy of an already transferred base', async () => {
  const base = new MemoryFile([await files.pack()], 'large.inkplane')
  await ask('open', { from: base })
  const before = await layers()
  let reads = 0
  const read = base.arrayBuffer.bind(base)
  base.arrayBuffer = () => { reads++; return read() }
  await ask('own', { from: base })
  assert.equal(reads, 0)
  await ask('open', { from: await files.pack() })
  assert.equal(await layers(), before)
})
