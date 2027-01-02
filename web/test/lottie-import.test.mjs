import assert from 'node:assert/strict'
import test from 'node:test'
import { load } from './modules.mjs'
import { openWindow } from './page.mjs'
import { MemoryFile } from './worker.mjs'

const { ask } = await openWindow({ confirm: () => true })
const files = await load('files'), formats = await load('imports')

test('the file picker offers Lottie archives and gives them a clean title', async () => {
  let types
  const original = globalThis.showOpenFilePicker
  globalThis.showOpenFilePicker = async options => { types = options.types; return [] }
  try { await files.openDocument() } finally { globalThis.showOpenFilePicker = original }
  assert.ok(types.flatMap(t => Object.values(t.accept).flat()).includes('.lottie'))
  assert.equal(files.bare('첫 시안.LOTTIE'), '첫 시안')
  assert.equal(files.bare('운동.lottie.json'), '운동.lottie')
})

test('only animation JSON becomes a timeline and invalid input preserves the open document', async () => {
  const json = data => new MemoryFile([JSON.stringify(data)], '장면.json')
  const sample = { fr: 30, ip: 0, op: 60, w: 160, h: 90, nm: '장면', layers: [
    { ty: 1, ind: 1, nm: '파랑', sw: 20, sh: 12, sc: '#3366ff', ks: { p: { k: [10, 20] } } },
  ] }
  assert.equal(await formats.isAnimation(json({ layers: [] })), false)
  await files.openFile(json(sample))
  const frame = (await ask('query_nodes', { type: 'FRAME' })).nodes.find(n => n.name === '장면')
  assert.ok(frame)
  assert.equal((await ask('get_motion', { id: frame.id })).duration, 2)
  const id = files.file.id
  await assert.rejects(files.openFile(json({ ...sample, w: 0 })))
  assert.equal(files.file.id, id)
  assert.equal((await ask('get_node', { id: frame.id })).name, '장면')
})
