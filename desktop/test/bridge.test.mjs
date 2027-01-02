import test from 'node:test'
import assert from 'node:assert/strict'
import { panels } from '../bridge.mjs'

function run(options = {}) {
  const sent = [], parts = []
  const file = new File(['hello'], '검토.fig', { lastModified: 1000 })
  let byteCount = 0
  const post = async message => {
    sent.push(message.op)
    assert.equal('path' in message, false)
    if (message.op === options.fail) throw Error('changed')
    if (message.op === 'picked') return { name: file.name, key: 'old' }
    if (message.op === 'save') return options.cancel ? null : { name: '시안.inkplane', key: 'new' }
    if (message.op === 'info') return { size: byteCount, lastModified: 123 }
    if (message.op === 'same') return message.key === message.other
    if (message.op === 'part') {
      const piece = Buffer.from(message.data, 'base64')
      assert.ok(piece.length > 0 && piece.length <= 256 * 1024)
      byteCount += piece.length
      parts.push(piece)
    }
    return true
  }
  const api = panels(post, async accept => {
    assert.equal(accept, '.inkplane,.fig')
    return options.cancel ? null : file
  })
  return {
    file, sent, parts, recent: api.recent,
    open: () => api.showOpenFilePicker({ types: [{ accept: { 'application/zip': ['.inkplane', '.fig'] } }] }),
    save: () => api.showSaveFilePicker({ suggestedName: '시안.inkplane' }),
  }
}

test('opening retains the real file and notes it only after the editor accepts it', async () => {
  const p = run(), [source] = await p.open()
  assert.equal(await source.getFile(), p.file)
  assert.deepEqual(p.sent, ['picked'])
  await p.recent({ original: source })
  await p.recent({ original: source })
  assert.deepEqual(p.sent, ['picked', 'recent'])
  assert.deepEqual(await source.getFile(), { size: 0, lastModified: 123 })
  assert.equal(await source.isSameEntry(source), true)
  const to = await p.save()
  assert.equal(await to.isSameEntry(source), false)
  assert.equal(await to.isSameEntry({ name: source.name }), false)
  await p.recent({ handle: to, original: source })
  assert.equal(p.sent.at(-1), 'recent')
})

test('a multi-part write is complete only after native confirmation', async () => {
  const p = run(), target = await p.save(), out = await target.createWritable()
  const bytes = Buffer.alloc(1024 * 1024 + 23)
  for (let i = 0; i < bytes.length; i++) bytes[i] = (i + 7) % 251
  await out.write(new Blob([bytes]))
  assert.ok(p.parts.length > 4)
  assert.deepEqual(Buffer.concat(p.parts), bytes)
  assert.equal(p.sent.includes('finish'), false)
  await out.close()
  assert.equal(p.sent.at(-1), 'finish')
  assert.equal((await target.getFile()).size, bytes.length)
})

test('picker cancellation, failed storage and abandonment never signal success', async () => {
  const cancel = run({ cancel: true })
  await assert.rejects(cancel.open(), { name: 'AbortError' })
  await assert.rejects(cancel.save(), { name: 'AbortError' })
  const broken = run({ fail: 'part' })
  const out = await (await broken.save()).createWritable()
  await assert.rejects(out.write(new Blob(['hello'])), /changed/)
  await out.abort()
  assert.deepEqual(broken.sent, ['save', 'begin', 'part', 'abort'])
  const stale = run({ fail: 'finish' })
  const late = await (await stale.save()).createWritable()
  await late.write(new Blob(['complete']))
  await assert.rejects(late.close(), /changed/)
  await late.abort()
  assert.equal(stale.sent.at(-1), 'abort')
})
