// Copies of documents in IndexedDB: the last states of each, oldest first to go.
import { ask } from './link.js'

const MOST = 12, DOCUMENTS = 12

function database() {
  return new Promise((done, fail) => {
    const open = indexedDB.open('inkplane-documents', 1)
    open.onupgradeneeded = () => { open.result.createObjectStore('copies', { keyPath: 'key' }); open.result.createObjectStore('blobs') }
    open.onsuccess = () => done(open.result)
    open.onerror = () => fail(open.error)
    open.onblocked = () => fail(Error('blocked'))
  })
}

const result = request => new Promise((done, fail) => { request.onsuccess = () => done(request.result); request.onerror = () => fail(request.error) })

async function within(mode, work) {
  const db = await database()
  try {
    const step = db.transaction(['copies', 'blobs'], mode), ended = new Promise((done, fail) => { step.oncomplete = done; step.onabort = step.onerror = () => fail(step.error ?? Error('aborted')) })
    let value
    try { value = await work(step.objectStore('copies'), step.objectStore('blobs')) }
    catch (error) {
      // A synchronous put failure does not roll back earlier requests.
      try { step.abort() } catch { /* already aborted */ }
      await ended.catch(() => {})
      throw error
    }
    await ended
    return value
  } finally { db.close() }
}

/** Files above this size are kept once, and later copies hold only what changed. */
export const LARGE = 24 * 1024 * 1024

const isLarge = file => file.base?.size > LARGE

/**
 * The engine reads pictures of a large file only when they are needed. The file on disk can be
 * written over or removed before that, so it reads from the copy in the browser instead.
 */
export async function ownBase(file) {
  const { base, id } = file, key = 'base:' + id
  if (!isLarge(file) || file.owned === base) return
  const current = () => file.id === id && file.base === base
  const own = await within('readwrite', async (_, blobs) => {
    const saved = await result(blobs.get(key))
    if (saved || !current()) return saved
    blobs.put(base, key)
    return result(blobs.get(key))
  })
  if (!current()) return
  await ask('own', { from: own })
  if (current()) Object.assign(file, { base: own, owned: own })
}

// Existing copies have only the wall clock date. Use commit order even when that clock moves back.
const orderOf = copy => copy.order ?? copy.at
const newestFirst = async copies => (await result(copies.getAll())).sort((a, b) => orderOf(b) - orderOf(a))

export async function keepCopy(file, version) {
  const { id, name } = file, large = isLarge(file)
  await ownBase(file)
  if (file.id !== id) return
  const { base } = file
  const blob = await ask('save', { light: large })
  return within('readwrite', async (copies, blobs) => {
    const all = await newestFirst(copies), at = Date.now()
    const order = all.length ? Math.max(at, orderOf(all[0]) + 1) : at
    const key = id + ':' + crypto.randomUUID(), next = { key, id, name, at, order, version, size: blob.size, large }
    copies.put(next)
    blobs.put(blob, key)
    const count = new Map()
    for (const copy of [next, ...all]) {
      const mine = (count.get(copy.id) ?? 0) + 1
      count.set(copy.id, mine)
      if (mine > MOST || [...count.keys()].indexOf(copy.id) >= DOCUMENTS) { copies.delete(copy.key); blobs.delete(copy.key) }
    }
    const keys = await result(blobs.getAllKeys()), shared = keys.filter(key => key.startsWith('live:')).map(key => key.slice(5))
    const kept = new Set([...[...count.keys()].slice(0, DOCUMENTS), ...shared])
    // Another tab can discard the previous copy while the engine still holds its base.
    if (large && !keys.includes('base:' + id)) blobs.put(base, 'base:' + id)
    for (const key of keys) if (key.startsWith('base:') && !kept.has(key.slice(5))) blobs.delete(key)
    return key
  })
}

// A tab may have removed this revision. Check the keys without reading the pictures.
export const copyExists = key => within('readonly', async (copies, blobs) => {
  const copy = await result(copies.get(key))
  return !!copy && !!await result(blobs.getKey(key)) && (!copy.large || !!await result(blobs.getKey('base:' + copy.id)))
})

export const listCopies = () => within('readonly', newestFirst)
/** The newest copy, or the newest of one document. */
export const latestCopy = async id => (await listCopies()).find(copy => !id || copy.id === id) ?? null
export const removeCopy = key => within('readwrite', (copies, blobs) => { copies.delete(key); blobs.delete(key) })

// Changes of a shared document its server does not have yet.
const pendingKey = room => 'live:' + room

/** One tab at a time may resume an offline client. Older versions used the room name alone. */
export async function pendingSlot(room, client, locks = globalThis.navigator?.locks) {
  const stem = pendingKey(room), prefix = stem + '::', fresh = room + '::' + client
  const keys = await within('readonly', (_, blobs) => result(blobs.getAllKeys(IDBKeyRange.bound(stem, prefix + '\\uffff'))))
  const slots = keys.filter(key => key === stem || key.startsWith(prefix)).map(key => key.slice(5))
  let last
  try { last = globalThis.sessionStorage?.getItem(stem) } catch { /* storage is optional */ }
  if (slots.includes(last)) slots.unshift(...slots.splice(slots.indexOf(last), 1))
  for (const key of [...slots, fresh]) {
    if (!locks && key !== last && key !== room && key !== fresh) continue
    const release = !locks ? () => {} : await new Promise((done, fail) => {
      locks.request(pendingKey(key), { ifAvailable: true }, lock => {
        if (!lock) { done(null); return }
        return new Promise(unlock => done(unlock))
      }).catch(fail)
    })
    if (!release) continue
    try { globalThis.sessionStorage?.setItem(stem, key) } catch { /* the lock is enough */ }
    return { key, release }
  }
  throw Error('no free recovery slot')
}

export const keepPending = (room, { base, ...rest }) => within('readwrite', (_, blobs) => {
  blobs.put(rest, pendingKey(room))
  if (base) blobs.put(base, 'base:' + room)
  else if (base === null) blobs.delete('base:' + room)
})
export const forgetKept = room => within('readwrite', (_, blobs) => { blobs.delete(pendingKey(room)); blobs.delete('base:' + room) })
export const kept = room => within('readonly', async (_, blobs) => {
  const rest = await result(blobs.get(pendingKey(room)))
  return rest && { ...rest, base: await result(blobs.get('base:' + room)) ?? null }
})

// Libraries stay here until they are closed.
export const keepLibrary = (name, file) => within('readwrite', (_, blobs) => { blobs.put(file, 'library:' + name) })
export const keptLibrary = name => within('readonly', (_, blobs) => result(blobs.get('library:' + name)))
export const forgetLibrary = name => within('readwrite', (_, blobs) => { blobs.delete('library:' + name) })
export const keptLibraries = () => within('readonly', async (_, blobs) => {
  const keys = (await result(blobs.getAllKeys(IDBKeyRange.bound('library:', 'library:\uffff'))))
  return Promise.all(keys.map(async key => [key.slice(8), await result(blobs.get(key))]))
})

// Talks with a model about a document, the newest of all documents.
const TALKS = 30
const talksIn = async blobs => (await result(blobs.getAll(IDBKeyRange.bound('talk:', 'talk:\uffff')))).toSorted((a, b) => b.at - a.at)
export const keepTalk = talk => within('readwrite', async (_, blobs) => {
  blobs.put(talk, 'talk:' + talk.id)
  for (const { id } of (await talksIn(blobs)).slice(TALKS)) blobs.delete('talk:' + id)
})
export const forgetTalk = id => within('readwrite', (_, blobs) => { blobs.delete('talk:' + id) })
export const keptTalks = document => within('readonly', async (_, blobs) => (await talksIn(blobs)).filter(talk => talk.document === document))

export async function openCopy({ key, id, large }) {
  return within('readonly', async (_, blobs) => {
    const blob = await result(blobs.get(key)), base = large ? await result(blobs.get('base:' + id)) : null
    if (!blob || (large && !base)) throw Error('the copy is incomplete')
    return { blob, base }
  })
}
