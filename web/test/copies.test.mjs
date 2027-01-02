import assert from 'node:assert/strict'
import { randomFillSync } from 'node:crypto'
import test from 'node:test'
import { database } from './database.mjs'
import { load } from './modules.mjs'
import { DiskFile, startPage } from './worker.mjs'

/** A saved document with a picture that is larger than what is kept whole. */
async function largeFile(link, size) {
  const noise = randomFillSync(Buffer.alloc(size))
  const png = Buffer.from(await link.ask('export', { args: { id: (await link.ask('create_node', { type: 'RECTANGLE', width: 20, height: 20, fills: '#3355EE' })).id, format: 'PNG' } }))
  const data = Buffer.concat([png, noise])
  const { image } = await link.ask('take_image', { data })
  const { id } = await link.ask('create_node', { type: 'RECTANGLE', width: 40, height: 40, fills: [{ type: 'IMAGE', image, scaleMode: 'FILL' }] })
  return { id, image, data, file: new DiskFile(await (await link.ask('save')).arrayBuffer()) }
}

test('copies made in the same millisecond keep both drawings', async t => {
  database()
  const link = await startPage(), { keepCopy, listCopies, openCopy } = await load('copies')
  const file = { id: 'same', name: '시안' }
  t.mock.method(Date, 'now', () => 5000)
  const { id } = await link.ask('create_node', { type: 'RECTANGLE', x: 10, width: 20, height: 20 })
  await keepCopy(file, 1)
  await link.ask('update_node', { id, set: { x: 20 } })
  await keepCopy(file, 2)
  const copies = await listCopies()
  assert.deepEqual(copies.map(c => c.version), [2, 1])
  assert.notEqual(copies[0].key, copies[1].key)
  for (const copy of copies) {
    await link.ask('open', { from: (await openCopy(copy)).blob })
    assert.equal((await link.ask('get_node', { id })).x, copy.version * 10)
  }
})

for (const many of [false, true]) test(`clock rollback keeps the last save among twelve ${many ? 'documents' : 'versions'}`, async t => {
  const { stores } = database()
  const link = await startPage(), { keepCopy, latestCopy, listCopies, openCopy } = await load('copies')
  // Old records have only the original wall clock date.
  for (let at = 5000; at < 5012; at++) {
    const id = many ? 'old' + at : 'current', key = id + ':' + at
    stores.copies.set(key, { id, key, at, version: 1 })
    stores.blobs.set(key, new Blob(['old']))
  }
  t.mock.method(Date, 'now', () => 1000)
  const { id } = await link.ask('create_node', { type: 'RECTANGLE', x: 33, width: 20, height: 20 })
  await keepCopy({ id: 'current', name: '최근 문서' }, 2)
  const newest = await latestCopy()
  assert.equal(newest.version, 2)
  assert.equal(newest.at, 1000, 'show the real time of the save')
  assert.equal((await listCopies()).length, 12)
  assert.equal(stores.blobs.size, 12)
  assert.equal((await listCopies()).at(-1).at, 5001)
  await link.ask('open', { from: (await openCopy(newest)).blob })
  assert.equal((await link.ask('get_node', { id })).x, 33)
})

test('a failed room reload leaves the old file available for lazy image reads', async () => {
  const link = await startPage()
  const { file, image, data } = await largeFile(link, 128 * 1024)
  await link.ask('open', { from: file })
  await link.ask('share', { name: 'start', data: { client: 19 } })
  await assert.rejects(link.ask('share_load', { from: new DiskFile(Buffer.from('damaged')), seq: 1 }))
  const restored = await link.ask('image', { hash: image })
  assert.ok(data.equals(Buffer.from(await restored.arrayBuffer())))
})

test('a large document stays whole when its file on disk is written over', async () => {
  const { stores } = database(), link = await startPage(), { LARGE, keepCopy, ownBase, openCopy, latestCopy } = await load('copies')
  const { id, file: disk } = await largeFile(link, LARGE)
  assert.ok(disk.size > LARGE)
  await link.ask('open', { from: disk })
  const file = { id: 'one', name: 'a', base: disk }

  // Without a copy of its own the engine could not even save again.
  disk.isGone = true
  await assert.rejects(link.ask('save'))
  disk.isGone = false

  await ownBase(file)
  disk.isGone = true
  assert.notEqual(file.base, disk)
  await link.ask('update_node', { id, set: { x: 7 } })
  const saved = await link.ask('save')
  assert.ok(saved.size > LARGE, 'the picture is still in the file')

  // The copy in the browser holds only what changed, beside the one of the file.
  await keepCopy(file, 3)
  const copy = await latestCopy()
  assert.ok(copy.size < LARGE / 10)
  assert.equal((await openCopy(copy)).base.size, disk.size)
  assert.equal([...stores.blobs.keys()].filter(key => key.startsWith('base:')).length, 1)
})

test('an open document recovers its pictures after its previous copy was removed', async () => {
  const { stores, puts } = database(), link = await startPage()
  const { LARGE, keepCopy, latestCopy, removeCopy, openCopy } = await load('copies')
  const { id, file: disk, image, data } = await largeFile(link, LARGE)
  await link.ask('open', { from: disk })
  const file = { id: 'first', name: '작업 중', base: disk }
  const baseWrites = () => puts.filter(key => key === 'base:first').length
  await keepCopy(file, 1)
  disk.isGone = true
  await removeCopy((await latestCopy(file.id)).key)
  await link.ask('switch_tab', { from: 0, to: 1 })
  await link.ask('blank')
  await keepCopy({ id: 'second', name: '다른 문서', base: null }, 1)
  assert.equal(stores.blobs.has('base:first'), false)
  await link.ask('switch_tab', { from: 1, to: 0 })
  await link.ask('update_node', { id, set: { x: 33 } })
  await keepCopy(file, 2)
  const { base, blob } = await openCopy(await latestCopy(file.id))
  assert.equal(baseWrites(), 2)
  await keepCopy(file, 3)
  assert.equal(baseWrites(), 2, 'a present base is not rewritten')
  await link.ask('blank')
  await link.ask('open', { from: base, over: blob })
  assert.equal((await link.ask('get_node', { id })).x, 33)
  assert.ok(data.equals(Buffer.from(await (await link.ask('image', { hash: image })).arrayBuffer())))
})

test('a copy waiting for its base cannot write under the next document', async () => {
  const { stores } = database(), link = await startPage(), { LARGE, keepCopy } = await load('copies')
  const file = { id: 'old', name: '이전 문서', base: new DiskFile(Buffer.alloc(LARGE + 1)) }
  const pending = keepCopy(file, 7)
  Object.assign(file, { id: 'new', name: '새 문서', base: new DiskFile(Buffer.from('next')) })
  await link.ask('blank')
  await pending
  assert.equal(stores.copies.size, 0)
  assert.equal(stores.blobs.has('base:new'), false)
})

test('changes kept for a shared document survive copies of other documents', async () => {
  database()
  const link = await startPage(), { keepCopy, keepPending, kept } = await load('copies')
  await link.ask('create_node', { type: 'RECTANGLE', width: 20, height: 20 })
  await keepPending('room', { pending: [], file: new DiskFile(Buffer.from('changes')), base: new DiskFile(Buffer.from('pictures')) })
  await keepCopy({ id: 'other', name: 'b', base: null }, 1)
  assert.equal((await kept('room')).base?.size, 8)
})

test('a full shared copy replaces a previous light copy and its base', async () => {
  database()
  const { keepPending, kept } = await load('copies')
  const file = new Blob(['whole'])
  await keepPending('one', { file, pending: [1], base: new Blob(['old']) })
  await keepPending('one', { file, pending: [2], base: new Blob(['fresh']) })
  assert.equal(await (await kept('one')).base.text(), 'fresh')
  await keepPending('one', { file, pending: [3], base: null })
  assert.equal((await kept('one')).base, null)
})

test('a failed base write aborts the pending update', async () => {
  database()
  const { keepPending } = await load('copies')
  const denied = new DiskFile(Buffer.from('gone'))
  denied.isGone = true
  let aborted = false
  const request = indexedDB.open()
  await new Promise(done => { request.onsuccess = done })
  const transaction = request.result.transaction
  request.result.transaction = () => {
    const step = transaction()
    step.abort = () => { aborted = true; step.onabort() }
    return step
  }
  await assert.rejects(keepPending('one', { pending: [2], file: new Blob(['next']), base: denied }), /NotReadableError/)
  assert.equal(aborted, true)
})

test('two tabs cannot resume the same offline client', async () => {
  database()
  const { keepPending, kept, pendingSlot } = await load('copies')
  const held = new Set()
  const locks = {
    async request(key, options, take) {
      assert.equal(options.ifAvailable, true)
      if (held.has(key)) return take(null)
      held.add(key)
      try { await take({ name: key }) } finally { held.delete(key) }
    },
  }
  // A pending record saved by an earlier version still opens.
  await keepPending('room', { pending: [1], file: new Blob(['left']), base: null })
  const a = await pendingSlot('room', 100, locks)
  const b = await pendingSlot('room', 101, locks)
  assert.equal(a.key, 'room')
  assert.notEqual(b.key, a.key)
  await keepPending(b.key, { pending: [2], file: new Blob(['right']), base: null })
  await assert.rejects(pendingSlot('room', 101, locks), /no free recovery slot/)
  b.release()
  const c = await pendingSlot('room', 102, locks)
  assert.equal(c.key, b.key)
  assert.deepEqual((await kept(c.key)).pending, [2])
  assert.deepEqual((await kept(a.key)).pending, [1])
  a.release()
  c.release()
})

test('the engine keeps reading the document that is open now', async () => {
  database()
  const link = await startPage(), { LARGE } = await load('copies')
  const { file: first } = await largeFile(link, LARGE)
  await link.ask('blank')
  const { file: second } = await largeFile(link, LARGE + 1000)
  await link.ask('open', { from: second })
  // A copy of the document before arrives late.
  await link.ask('own', { from: first })
  assert.ok((await link.ask('save')).size > LARGE + 900)
})
