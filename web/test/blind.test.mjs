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
