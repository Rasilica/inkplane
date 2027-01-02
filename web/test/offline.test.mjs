// Local WebSocket replacement, with both ends using the real WASM engine.
import assert from 'node:assert/strict'
import test from 'node:test'
import { keepRoom, linkWithin } from '../app/share.js'
import { engine } from './engine.mjs'
import { load } from './modules.mjs'
import { openWindow, send, wait } from './page.mjs'
import { windowOf, until } from './window.mjs'

const host = await windowOf()
await host('share', { name: 'room_open', data: { client: 1, epoch: 31 } })
const room = keepRoom(host)
let online = true, socket
globalThis.WebSocket = class {
  constructor() { socket = this; if (online) this.connect() }
  connect() {
    const link = this.link = linkWithin(room, { name: 'Writer', color: '#1155bb', canEdit: true })
    link.onopen = () => { this.readyState = 1; this.onopen() }
    link.onmessage = data => this.onmessage({ data })
    link.onclose = () => { this.readyState = 3; this.onclose({ code: 1006 }) }
  }
  send(data) { this.link.send(data) }
  close() { return this.link?.close() }
}
const hosted = { room: 'shared', socket: '/live', name: '문서', saves: true }
const prompts = []
const storage = new Map()
globalThis.sessionStorage = { getItem: key => storage.get(key), setItem: (key, value) => storage.set(key, value) }
const w = await openWindow({ hosted, location: new URL('http://localhost/'), confirm: text => { prompts.push(text); return prompts.length === 1 } })
const { file, keepNow, mayLeave, openDocument, saveDocument, isChanged } = await load('files')
const { kept, keepPending } = await load('copies')
const { stores } = w.stores
const { leave, joinHosted } = await load('live')
let live = file.live
const status = w.$('kept')

test('a saved window leaves another window’s pending work intact', async () => {
  await keepPending(hosted.room, { pending: [1], file: new Blob(['other']), base: new Blob(['pictures']) })
  await wait(2250)
  const other = await kept(hosted.room)
  assert.deepEqual(other?.pending, [1])
  assert.equal(other.base.size, 8)
})

test('saving immediately online sends the edit and retires the acknowledged copy', async () => {
  await w.ask('create_node', { type: 'RECTANGLE', name: '즉시 전송' })
  await keepNow()
  await until(() => live.now.isJoined && live.isSaved, 'sent before the timer')
  await wait(2250)
  assert.equal(await kept(live.slot.key), undefined)
})

test('hiding the page preserves offline edits through a restart and a failed write', async () => {
  online = false
  await socket.close()
  await until(() => !live.now.isOnline, 'disconnected')
  await w.ask('create_node', { type: 'TEXT', characters: '오프라인 수정' })
  w.page.hidden = true
  send(w.page, 'visibilitychange')
  await wait(350)
  const copies = [...stores.blobs].filter(([key, copy]) => key.startsWith('live:') && copy.pending.length > 1)
  assert.equal(copies.length, 1)
  assert.equal(isChanged(), true)
  const reader = await engine()
  const [, copy] = copies[0]
  reader.open(new Uint8Array(await copy.file.arrayBuffer()))
  reader.share('resume', copy.pending)
  assert.equal(reader.ask('query_nodes', { text: '오프라인 수정' }).total, 1)
  const before = (await w.ask('get_document')).pages[0].layerCount
  stores.isFull = true
  await w.ask('create_node', { type: 'RECTANGLE', name: '두 번째' })
  await keepNow()
  assert.match(status.textContent, /저장 실패/)
  assert.match(status.title, /다른 이름/)
  let offered = false
  globalThis.showSaveFilePicker = async () => { offered = true; return null }
  await saveDocument()
  assert.equal(offered, true)
  assert.equal(await mayLeave(), false)
  assert.match(prompts.at(-1), /복사본도 남기지 못했습니다/)
  assert.equal(file.live === live, true)
  stores.isFull = false
  await keepNow()
  assert.doesNotMatch(status.textContent, /저장 실패/)
  online = true
  if (socket.readyState === undefined) socket.connect()
  else live.retry()
  await until(() => live.now.isJoined && live.isSaved, 'joined and saved')
  assert.equal((await w.ask('get_document')).pages[0].layerCount, before + 1)
  assert.equal((await w.ask('query_nodes', { text: '오프라인 수정' })).total, 1)
  assert.equal(isChanged(), false)
})

test('a new connection resumes only its own saved offline session', async () => {
  online = false
  await socket.close()
  await until(() => !live.now.isOnline, 'disconnected')
  const key = live.slot.key
  await w.ask('create_node', { type: 'TEXT', characters: '저장 후 다시 열기' })
  await keepNow()
  await leave()
  online = true
  await joinHosted()
  live = file.live
  assert.equal(live.slot.key, key)
  await until(() => live.isSaved, 'saved the recovered change')
  assert.equal((await w.ask('query_nodes', { text: '저장 후 다시 열기' })).total, 1)
  await keepNow()
  assert.equal(await kept(key), undefined)
})

test('a damaged recovery record remains available and the server copy opens separately', async () => {
  const key = live.slot.key
  await leave()
  await keepPending(key, { file: new Blob(['invalid']), pending: [1] })
  await joinHosted()
  live = file.live
  assert.notEqual(live.slot.key, key)
  assert.ok(w.said.some(line => line.includes('복구하지 못해')))
  assert.deepEqual((await kept(key)).pending, [1])
  assert.equal(live.now.isJoined, true)
})

test('cancelling the picker never leaves the shared document', async () => {
  let asked = 0
  globalThis.confirm = () => { asked++; return false }
  globalThis.showOpenFilePicker = async () => { throw new DOMException('Cancelled', 'AbortError') }
  try { await openDocument() } finally { delete globalThis.showOpenFilePicker }
  assert.equal(asked, 0)
  assert.equal(file.live === live, true)
  assert.equal(live.now.isJoined, true)
})

test('a failed replacement leaves the room connected, a successful one leaves it once', async () => {
  globalThis.confirm = () => true
  let source = new File(['<svg>'], 'invalid.svg')
  globalThis.showOpenFilePicker = async () => [{ getFile: async () => source }]
  try {
    await assert.rejects(openDocument())
    assert.equal(file.live === live, true)
    assert.equal(live.now.isJoined, true)
    source = new File(['<svg xmlns="http://www.w3.org/2000/svg" width="30" height="30"><circle cx="10" cy="10" r="5"/></svg>'], 'new.svg')
    await openDocument()
    assert.equal(file.live, null)
    assert.equal(live.now.isOnline, false)
    assert.equal(file.name, 'new')
  } finally { delete globalThis.showOpenFilePicker }
})

test.after(() => { live.close(); setTimeout(() => process.exit(process.exitCode ?? 0), 50) })
