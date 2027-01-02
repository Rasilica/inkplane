// Editable local web snapshots. All requests below are fakes.
import assert from 'node:assert/strict'
import test from 'node:test'
import { handsOf } from './hands.mjs'
import { load } from './modules.mjs'
import { openWindow, wait } from './page.mjs'
import { MemoryFile } from './worker.mjs'

const w = await openWindow({}), { $, ask, page, state } = w
const { settle, button, choose, calm } = await handsOf(w)
const { COMMANDS } = await load('keys')
const { file } = await load('files')
const html = '<title>소개</title><body style="margin:0"><h1>첫 화면</h1><script>throw 1</script></body>'
const local = 'http://127.0.0.1:49100/demo'
const PNG = 'iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg=='
const reply = (text = html, type = 'text/html') => new Response(text, { headers: { 'Content-Type': type } })
const field = (box, label) => box.querySelectorAll('input').find(el => el.getAttribute('aria-label') === label)
const open = (address = local) => {
  const entry = COMMANDS.find(({ group, name }) => group === '파일' && name === '웹 페이지 가져오기…')
  assert.ok(entry, 'the File menu offers web frames')
  entry.action()
  const box = page.querySelector('dialog')
  field(box, '웹 주소').value = address
  return box
}
const start = box => button('가져오기', box).click()
const close = box => button('닫기', box).click()
const message = box => box.querySelector('[role="status"]').textContent

test('a saved page becomes editable layers, with a removable source and no request', async t => {
  const net = t.mock.method(globalThis, 'fetch', () => { throw Error('unexpected request') })
  const before = state.undo, box = open('https://example.test/design?private=1#demo')
  field(box, 'HTML 파일').files = [new MemoryFile([html], '소개.html')]
  await choose('화면 크기', '390x844', box)
  start(box)
  await settle()
  assert.equal(page.querySelector('dialog'), null)
  assert.equal(net.mock.callCount(), 0)
  assert.equal(state.undo, before + 1)
  const id = state.selection[0], read = () => ask('get_node', { id, depth: 2 })
  const frame = await read()
  assert.deepEqual([frame.name, frame.width, frame.height], ['소개', 390, 844])
  assert.equal(frame.webPage.url, 'https://example.test/design')
  assert.ok(JSON.stringify(frame.children).includes('첫 화면'))
  assert.ok($('panel').textContent.includes(frame.webPage.url))
  button('출처 지우기', $('panel')).click()
  await settle()
  assert.equal((await read()).webPage, undefined)
  await ask('undo')
  assert.equal((await read()).webPage.viewport.height, 844)
  await ask('undo')
  await assert.rejects(read)
  await settle()
  calm('web file and undo')
})

test('only an explicit local request can read HTML, without credentials or redirects', async t => {
  const fetch = t.mock.method(globalThis, 'fetch', async () => reply())
  const before = state.undo
  for (const address of ['https://example.test/page', 'http://user:pw@localhost/', 'javascript:alert(1)', 'http://127.0.0.1.example.test/']) {
    const box = open(address)
    start(box)
    await settle()
    assert.ok(message(box))
    assert.ok(!message(box).includes('pw'))
    close(box)
  }
  const box = open()
  field(box, '너비').value = '239'
  start(box)
  await settle()
  assert.ok(message(box))
  assert.equal(fetch.mock.callCount(), 0)
  assert.equal(state.undo, before)
  field(box, '너비').value = '900'
  start(box)
  start(box)
  await settle()
  assert.equal(fetch.mock.callCount(), 1)
  const [address, options] = fetch.mock.calls[0].arguments
  assert.equal(String(address), local)
  assert.deepEqual([options.credentials, options.referrerPolicy, options.redirect], ['omit', 'no-referrer', 'error'])
  assert.equal(state.undo, before + 1)
  const frame = await ask('get_node', { id: state.selection[0] })
  assert.equal(frame.width, 900)
  assert.equal(frame.webPage.url, local)
  calm('only local requests')
})

test('the style sheets and pictures of a local page come with it, and others are left alone', async t => {
  const png = Uint8Array.fromBase64?.(PNG) ?? Buffer.from(PNG, 'base64')
  const files = {
    '/demo': reply('<link rel=stylesheet href="/a.css"><link rel=stylesheet href="https://cdn.test/far.css"><h1>제목</h1><img src="p.png"><img src="gone.png">', 'text/html; charset=utf-8'),
    '/a.css': reply('@import "b.css";h1{color:#123456}', 'text/css'), '/b.css': reply('h1{text-transform:uppercase}', 'text/css'), '/p.png': reply(png, 'image/png'),
  }
  const asked = []
  t.mock.method(globalThis, 'fetch', async (url, options) => {
    asked.push(String(url))
    assert.deepEqual([options.credentials, options.redirect], ['omit', 'error'])
    return files[new URL(url).pathname] ?? new Response('', { status: 404 })
  })
  const box = open()
  start(box)
  await settle()
  assert.equal(page.querySelector('dialog'), null)
  assert.deepEqual(asked, ['/demo', '/a.css', '/gone.png', '/p.png', '/b.css'].map(path => `http://127.0.0.1:49100${path}`))
  const layers = JSON.stringify(await ask('get_node', { id: state.selection[0], depth: 4 }))
  assert.ok(layers.includes('#123456') && layers.includes('UPPER') && layers.includes('"IMAGE"'), layers)
  assert.ok(w.said.at(-1).includes('파일에 없는 스타일시트'), w.said.at(-1))
  calm('companions')
})

test('a page saved in one file needs no address', async t => {
  const net = t.mock.method(globalThis, 'fetch', () => { throw Error('unexpected request') })
  const archive = ['From: <Saved by Blink>', 'Snapshot-Content-Location: https://a.test/x?q=1', 'MIME-Version: 1.0', 'Content-Type: multipart/related; type="text/html"; boundary="--b"', '',
    '----b', 'Content-Type: text/html', 'Content-Location: https://a.test/x?q=1', '', '<h1>saved</h1>', '----b--', ''].join('\r\n')
  const box = open('')
  field(box, 'HTML 파일').files = [new MemoryFile([archive], 'x.mhtml')]
  start(box)
  await settle()
  assert.equal(page.querySelector('dialog'), null)
  assert.equal((await ask('get_node', { id: state.selection[0] })).webPage.url, 'https://a.test/x')
  const { importInto, isPart } = await load('imports')
  assert.ok(isPart('x.mhtml') && isPart('x.mht'))
  const [id] = await importInto(new MemoryFile([archive], 'x.mhtml'), 'x')
  assert.ok(JSON.stringify(await ask('get_node', { id, depth: 3 })).includes('saved'))
  assert.equal(net.mock.callCount(), 0)
  await settle()
  calm('archive')
})

test('a wrong type, an oversized stream or invalid markup leaves the selection intact', async t => {
  const before = [state.version, state.selection[0]]
  const replies = [reply('binary', 'image/png'), reply('x'.repeat(8 * 1024 * 1024 + 1)), reply('<script>bad()</script>'), new Response('', { status: 404 })]
  t.mock.method(globalThis, 'fetch', async () => replies.shift())
  const box = open()
  for (let i = 0; i < 4; i++) {
    start(box)
    await settle()
    assert.ok(box.open && message(box))
    assert.deepEqual([state.version, state.selection[0]], before)
  }
  assert.equal(replies.length, 0)
  close(box)
  calm('failed web import')
})

test('a late result cannot land after cancellation or a document switch', async t => {
  let finish, signal
  t.mock.method(globalThis, 'fetch', (_, options) => new Promise(resolve => { finish = resolve; signal = options.signal }))
  const before = state.undo
  for (const switchDoc of [false, true]) {
    const id = file.id, box = open()
    start(box)
    await wait(20)
    if (switchDoc) file.id = 'next'
    else { close(box); assert.ok(signal.aborted) }
    finish(reply())
    await settle()
    assert.equal(state.undo, before)
    if (switchDoc) { assert.ok(message(box)); close(box); file.id = id }
  }
  calm('cancelled web import')
})
