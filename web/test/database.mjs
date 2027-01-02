// As much of IndexedDB as copies.js uses. What is read back is another object, as in a browser.
import { DiskFile } from './worker.mjs'

export function database() {
  const stores = { copies: new Map(), blobs: new Map() }, puts = []
  const answer = value => { const request = {}; setTimeout(() => { request.result = value; request.onsuccess?.() }); return request }
  const twin = value => value instanceof DiskFile ? new DiskFile(value.bytes, value.name, value.lastModified) : value
  const isIn = (range, key) => !range || (key >= range.from && key <= range.to)
  const storeOf = map => ({
    put(value, key = value.key) { puts.push(key); if (stores.isFull) throw Error('QuotaExceededError'); if (value.isGone) throw Error('NotReadableError'); map.set(key, twin(value)); return answer(key) },
    get: key => answer(twin(map.get(key))), getKey: key => answer(map.has(key) ? key : undefined),
    getAll: range => answer([...map].filter(([key]) => isIn(range, key)).map(([, value]) => value)), getAllKeys: range => answer([...map.keys()].filter(key => isIn(range, key))), delete: key => { map.delete(key); return answer() },
  })
  const db = {
    close() {},
    transaction() { const step = { objectStore: name => storeOf(stores[name]) }; setTimeout(() => setTimeout(() => setTimeout(() => step.oncomplete?.(), 20), 0), 0); return step },
  }
  globalThis.IDBKeyRange = { bound: (from, to) => ({ from, to }) }
  globalThis.indexedDB = { open() { const request = {}; setTimeout(() => { request.result = db; request.onsuccess() }); return request } }
  return { stores, puts }
}
