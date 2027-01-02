// The whole window with its real engine, on a document without pixels.
import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { gzipSync } from 'node:zlib'
import { database } from './database.mjs'
import { FakeEvent, openPage } from './dom.mjs'
import { load } from './modules.mjs'
import { sandbox } from '../sandbox.mjs'
import { framed } from './frame.mjs'
import { font, MemoryBlob, MemoryFile, startPage } from './worker.mjs'

const root = new URL('../../', import.meta.url), read = path => readFileSync(new URL(path, root))
const packed = data => gzipSync(data, { level: 1 }).toString('base64')

/**
 * Start the window. `errors` collects what it logs and `said` what it tells the user. With
 * `answers.hosted` it is the page of a server.
 */
export async function openWindow(answers) {
  const errors = [], said = []
  console.warn = console.error = (...all) => errors.push(all.map(one => one?.stack ?? String(one)).join(' '))
  Object.assign(globalThis, { Blob: MemoryBlob, File: MemoryFile, ICONS: new Proxy(JSON.parse(read('web/lucide.json')), { get: (all, name) => all[name] ?? void errors.push('TypeError: no icon ' + String(name)) }), WORDS: JSON.parse(read('web/app/en.json')) })
  const stores = database(), page = openPage(read('web/app/index.html').toString().replace(/<style>[\s\S]*?<\/style>|<script[\s\S]*?<\/script>/g, ''), answers)
  const script = (id, name, data) => { const el = page.createElement('script'); el.id = id; el.className = name; el.textContent = packed(data); page.body.append(el) }
  const resource = (id, name, data) => {
    const el = page.createElement('div')
    el.id = id
    el.className = name
    el.textContent = packed(data)
    el.setAttribute('data-size', Buffer.byteLength(el.textContent, 'base64'))
    page.body.append(el)
  }
  if (answers?.hosted) { const el = page.createElement('script'); el.id = 'hosted'; el.textContent = JSON.stringify(answers.hosted); page.body.append(el) }
  script('worker', '', read('web/app/worker.js'))
  resource('engine', '', read('engine/target/inkplane-engine.wasm'))
  script('sandbox', '', JSON.stringify(sandbox()))
  script('notices', '', read('engine/THIRD-PARTY.txt'))
  for (const name of ['Inter', 'NotoSansKR']) resource('', 'font', font(name))
  for (const name of ['NotoSansSC-spare', 'NotoColorEmoji']) resource('', 'spare', font(name))
  framed(page)
  const notice = page.getElementById('notice')
  let text = ''
  Object.defineProperty(notice, 'textContent', { get: () => text, set: next => { text = next; said.push(next) } })
  const workers = await startPage(true)
  process.on('unhandledRejection', reason => globalThis.view.dispatchEvent(new FakeEvent('unhandledrejection', { reason })))
  await load('main')
  for (let i = 0; i < 1000 && !page.body.dataset.ready; i++) await wait(10)
  assert.equal(page.body.dataset.ready, 'yes', [...errors, ...said].join('\n'))
  return { workers, page, errors, said, stores, notice, $: id => page.getElementById(id), ...await load('link') }
}

export const wait = time => new Promise(done => setTimeout(done, time))
export const send = (el, type, init) => el.dispatchEvent(new FakeEvent(type, init))
