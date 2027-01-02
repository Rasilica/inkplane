// Opening, saving and leaving documents in the window.
import assert from 'node:assert/strict'
import test from 'node:test'
import { runInContext } from 'node:vm'
import { explain } from '../app/explain.js'
import { handsOf } from './hands.mjs'
import { load } from './modules.mjs'
import { openWindow, send, wait } from './page.mjs'
import { MemoryFile } from './worker.mjs'

const asked = [], answers = { yes: true, file: null }
const w = await openWindow({ confirm: text => { asked.push(text); return answers.yes }, files: () => answers.file ? [answers.file] : [] }), { $, ask, page, state, stores: { stores } } = w
const { canvas, settle, node, calm } = await handsOf(w)
const files = await load('files'), { file } = files
const make = async set => (await ask('create_node', { type: 'RECTANGLE', width: 10, height: 10, ...set })).id
const layers = async () => (await ask('get_document')).pages[0].layerCount
const packed = async name => new MemoryFile([await (await files.pack()).arrayBuffer()], name)
const drop = async one => {
  send(canvas, 'drop', { clientX: 100, clientY: 100, dataTransfer: { types: ['Files'], files: [one] } })
  await wait(300)
  await settle()
}
await ask('state')

test('a document is opened, changed and saved under its name', async () => {
  await make({ name: '첫 레이어' })
  answers.file = await packed('시안.fig')
  await files.blankDocument()
  assert.equal(await layers(), 0)
  asked.length = 0
  await files.openDocument()
  assert.deepEqual([asked.length, file.name, $('title').value, await layers(), files.isChanged()], [0, '시안', '시안', 1, false])
  await make({})
  assert.equal(files.isChanged(), true)
  await files.saveDocument()
  assert.equal(files.isChanged(), false)
  assert.match(w.said.at(-1), /저장했습니다/)
  calm('saving')
})

test('unsaved work is asked for before an empty document takes its place', async () => {
  await make({}); await make({})
  Object.assign(answers, { yes: false })
  asked.length = 0
  await files.blankDocument()
  assert.deepEqual([asked.length, await layers()], [1, 4])
  assert.match(asked[0], /저장하지 않은 변경/)
  answers.yes = true
  await files.blankDocument()
  assert.equal(await layers(), 0)
  assert.equal([...stores.copies.values()].filter(c => c.name === '시안').length > 0, true)
  // Nothing is in it, so a dropped file needs no tab of its own and no question.
  asked.length = 0
  await drop(answers.file)
  assert.deepEqual([asked.length, await layers(), $('docs').hidden], [0, 1, true])
  calm('dropping')
})

test('a copy that could not be kept is not promised', async () => {
  await make({})
  stores.isFull = true
  Object.assign(answers, { yes: false })
  asked.length = 0
  await files.blankDocument()
  assert.match(asked[0], /복사본도 남기지 못했습니다/)
  assert.equal($('kept').textContent, '자동 저장 실패')
  assert.equal(await layers(), 2)
  stores.isFull = false
  answers.yes = true
  w.errors.length = 0
  asked.length = 0
  await files.blankDocument()
  assert.doesNotMatch(asked[0], /못했습니다/)
  calm('failing')
})

test('a broken file leaves the document as it is', async () => {
  const id = await make({ name: '그대로' })
  for (const bytes of [[], [1, 2, 3], [0x50, 0x4b, 3, 4, 9, 9], [...new TextEncoder().encode('{"a":')]]) {
    answers.file = new MemoryFile([new Uint8Array(bytes)], 'broken.fig')
    await assert.rejects(files.openDocument(), error => /문서가 아닙니다|열 수 없습니다/.test(explain(error.message)) || assert.fail(error.message))
    assert.equal((await node(id)).name, '그대로', String(bytes))
  }
  assert.equal($('busy').hidden, true)
  w.errors.length = 0
  calm('broken files')
})

test('copies in the browser are listed, opened and taken away', async () => {
  await files.keepNow()
  await files.openRecent()
  await wait(50)
  const box = page.querySelector('dialog'), rows = () => box.querySelectorAll('.item')
  const count = rows().length
  assert.ok(count >= 2)
  rows()[count - 1].querySelectorAll('button')[1].click()
  await wait(100)
  assert.equal(rows().length, count - 1)
  rows()[0].querySelector('button').click()
  await wait(300)
  await settle()
  assert.equal(await layers(), 1)
  assert.equal(files.isChanged(), true, 'the copy is not in a file yet')
  calm('copies')
})

test('layers are exported in every format, each into its file', async () => {
  await files.blankDocument()
  const made = [], real = URL.createObjectURL
  URL.createObjectURL = blob => { made.push(blob); return real?.(blob) ?? 'blob:1' }
  const ids = []
  for (const name of ['하나/둘', 'B', 'C']) ids.push(await make({ name, fills: '#3355EE' }))
  const { openExport } = await load('export'), { button } = await handsOf(w)
  const starts = { PNG: '\x89PNG', JPG: '\xff\xd8\xff', SVG: '<svg', PDF: '%PDF', PPTX: 'PK' }
  for (const [format, magic] of Object.entries(starts)) {
    await ask('set_selection', { ids })
    await openExport()
    await wait(60)
    made.length = 0
    const box = page.querySelector('dialog'), field = box.querySelector('select')
    field.value = format
    send(field, 'change')
    button('내보내기', box).click()
    for (let i = 0; i < 40 && page.querySelector('dialog'); i++) await wait(20)
    assert.equal(made.length, /PDF|PPTX/.test(format) ? 1 : 3, format)
    for (const blob of made) assert.equal(Buffer.from(await blob.arrayBuffer()).toString('latin1').slice(0, magic.length), magic)
  }
  URL.createObjectURL = real
  calm('exporting')
})

test('a frame that moves is saved as an animation', async () => {
  await files.blankDocument()
  const made = [], real = URL.createObjectURL, { openExport } = await load('export'), { button } = await handsOf(w)
  URL.createObjectURL = blob => { made.push(blob); return real?.(blob) ?? 'blob:1' }
  const { id } = await ask('create_node', { type: 'FRAME', name: '장면', width: 100, height: 50, children: [{ type: 'RECTANGLE', width: 10, height: 10, fills: '#FF0000', motion: { x: [{ time: 0, value: 0 }, { time: 1, value: 50 }] } }] })
  await ask('set_selection', { ids: [id] })
  const save = async (format, more) => {
    await openExport()
    await wait(60)
    made.length = 0
    const box = page.querySelector('dialog'), field = box.querySelector('select')
    field.value = format
    send(field, 'change')
    more?.(box)
    button('내보내기', box).click()
    for (let i = 0; i < 40 && page.querySelector('dialog'); i++) await wait(20)
    return Buffer.from(await made[0].arrayBuffer())
  }
  const film = JSON.parse(await save('LOTTIE'))
  assert.deepEqual([film.nm, film.w, film.h, film.op, JSON.stringify(film).includes('"p":{"a":1,')], ['장면', 100, 50, 120, true])
  assert.ok((await save('DOTLOTTIE')).includes('a/animation.json'))
  assert.ok(!(await save('SVG')).includes('<animate'))
  const moving = await save('SVG', box => {
    const mark = [...box.querySelectorAll('input')].find(i => i.type === 'checkbox')
    mark.checked = true
    send(mark, 'change')
  })
  assert.ok(moving.includes('<animateTransform attributeName="transform" type="translate"'))
  URL.createObjectURL = real
  calm('exporting an animation')
})

test.after(() => setTimeout(() => process.exit(process.exitCode ?? 0), 50))

test('the pages shown are those of the document opened last', async () => {
  const shown = () => [...$('pages').querySelectorAll('button')].map(el => el.textContent).join()
  const saved = []
  for (const name of ['하나', '둘']) {
    await files.blankDocument()
    await ask('update_node', { id: state.page, set: { name } })
    saved.push(await packed(`${name}.inkplane`))
  }
  for (const [i, name] of ['하나', '둘', '하나'].entries()) {
    await files.openFile(saved[i % 2])
    await wait(100)
    assert.match(shown(), new RegExp(`^${name}`))
    assert.equal($('kept').textContent, '')
  }
  calm('opening one after another')
})

test('a broken SVG keeps the current layers and undo history', async () => {
  const id = await make({ name: '원본 레이어' })
  const before = [file.name, file.id, state.version, state.undo]
  const malformed = new MemoryFile(['<svg><rect></svg>'], 'broken.svg')
  await assert.rejects(files.openFile(malformed))
  assert.deepEqual([file.name, file.id, state.version, state.undo], before)
  assert.equal((await node(id)).name, '원본 레이어')
  assert.equal($('busy').hidden, true)
})

test('an unreadable SVG does not clear the previous document', async () => {
  const id = await make({ name: '읽기 실패 전에 만든 레이어' })
  const gone = () => { throw Error('NotReadableError') }
  const source = { name: 'lost.svg', size: 32, slice: gone, text: gone }
  await assert.rejects(files.openFile(source), /NotReadableError|SVG cannot be read/)
  assert.equal((await node(id)).name, '읽기 실패 전에 만든 레이어')
})

test('a drawing above the SVG importer limit is refused before reading the file', async () => {
  const source = { name: 'oversize.svg', size: 32 * 1024 * 1024 + 1, async text() { assert.fail('read an oversized file') } }
  await assert.rejects(files.openFile(source), /32 MB/)
})

test('an SVG replaces the document with editable layers on success', async () => {
  await make({ name: '이전 문서' })
  const source = new MemoryFile(['<svg xmlns="http://www.w3.org/2000/svg" width="100" height="50"><rect width="70" height="40" fill="#4866ff"/></svg>'], '표지.svg')
  await files.openFile(source)
  assert.equal(file.name, '표지')
  assert.equal(files.isChanged(), true)
  assert.equal((await ask('query_nodes', { name: '이전 문서' })).total, 0)
  const [frame] = (await ask('query_nodes', { name: '표지' })).nodes
  await ask('update_node', { id: frame.id, set: { name: '편집됨' } })
  assert.equal((await node(frame.id)).name, '편집됨')
})

test('a blank document releases the previous source file', async () => {
  await files.openFile(await packed('saved.inkplane'))
  const references = () => runInContext('files.length', w.workers.last.inside)
  assert.equal(references(), 1)
  const { setView, view } = await load('view')
  setView({ ...view, zoom: 0.2 })
  await files.blankDocument()
  assert.equal(references(), 0)
  assert.equal(view.zoom, 1)
})

// File writes are staged until close. Another application can replace the target in between.
async function diskDocument() {
  await ask('blank')
  const source = await packed('draft.inkplane')
  const disk = { modified: source.lastModified, size: source.size, writes: 0, closes: 0, aborts: 0 }
  const handle = {
    name: source.name,
    requestPermission: async () => 'granted',
    getFile: async () => ({ lastModified: disk.modified, size: disk.size }),
    createWritable: async () => ({
      async write(blob) { disk.writes++; disk.onWrite?.(); disk.staged = blob },
      async close() { disk.closes++; disk.modified++; disk.size = disk.staged.size },
      async abort() { disk.aborts++ },
    }),
  }
  await files.openFile(source, handle)
  await make({ name: '저장할 내용' })
  asked.length = 0
  return { handle, disk }
}

test('an unreadable file or denied permission never starts a write', async () => {
  const { handle, disk } = await diskDocument()
  const read = handle.getFile
  handle.getFile = async () => { handle.getFile = read; throw Error('NotReadableError') }
  await assert.rejects(files.saveDocument())
  handle.requestPermission = async () => 'denied'
  await assert.rejects(files.saveDocument())
  assert.equal(disk.writes, 0)
  assert.equal(files.isChanged(), true)
  assert.equal($('busy').hidden, true)
})

test('Save as recognises the same file even with another handle', async () => {
  const { handle, disk } = await diskDocument()
  disk.modified++
  globalThis.showSaveFilePicker = async () => ({ ...handle, isSameEntry: async other => other === handle })
  answers.yes = false
  try { await files.saveDocument(true) } finally { delete globalThis.showSaveFilePicker; answers.yes = true }
  assert.equal(disk.writes, 0)
  assert.match(asked.at(-1), /덮어쓸까요/)
  assert.equal(files.isChanged(), true)
})

test('same timestamp with a different length is still an external change', async () => {
  const { disk } = await diskDocument()
  disk.size++
  answers.yes = false
  try { await files.saveDocument() } finally { answers.yes = true }
  assert.equal(disk.writes, 0)
  assert.match(asked.at(-1), /덮어쓸까요/)
  await files.saveDocument()
  assert.equal(disk.closes, 1)
  assert.equal(files.isChanged(), false)
  await make({})
  await files.saveDocument()
  assert.deepEqual([disk.closes, asked.length], [2, 2])
})

for (const [name, contents] of [
  ['design.fig'],
  ['이전.inkplane.json', '{"version":1,"width":400,"height":300,"background":"#ffffff","layers":[]}'],
  ['표지.svg', '<svg xmlns="http://www.w3.org/2000/svg" width="80" height="40"><rect width="60" height="20"/></svg>'],
]) {
  test(`Save as cannot silently overwrite the imported ${name}`, async () => {
    const { handle, disk } = await diskDocument()
    const source = contents ? new MemoryFile([contents], name) : await packed(name)
    await files.openFile(source, handle)
    await make({})
    globalThis.showSaveFilePicker = async () => ({ ...handle, name, isSameEntry: async other => other === handle })
    try { await assert.rejects(files.saveDocument(), /원본/) } finally { delete globalThis.showSaveFilePicker }
    assert.equal(disk.writes, 0)
    assert.equal(files.isChanged(), true)
  })
}

test('a separate file can be saved without touching the original', async () => {
  const { handle, disk } = await diskDocument()
  const copy = { ...handle, name: 'new.inkplane', isSameEntry: async () => false,
    getFile: async () => ({ lastModified: 30, size: 0 }),
    createWritable: async () => ({ async write(data) { copy.data = data }, async close() {} }) }
  globalThis.showSaveFilePicker = async () => copy
  try { await files.saveDocument(true) } finally { delete globalThis.showSaveFilePicker }
  assert.equal(file.handle, copy)
  assert.equal(disk.writes, 0)
  assert.ok(copy.data.size > 0)
  assert.equal(asked.length, 0)
})

test('overlapping saves cannot start two writes to the same file', async () => {
  const { disk } = await diskDocument()
  await Promise.all([files.saveDocument(), files.saveDocument()])
  assert.deepEqual([disk.writes, disk.closes], [1, 1])
  assert.equal(files.isChanged(), false)
})

test('a late external change aborts the staged file and leaves the document dirty', async () => {
  const { disk } = await diskDocument()
  disk.onWrite = () => { disk.modified++ }
  await assert.rejects(files.saveDocument(), /저장.*바뀌/)
  assert.deepEqual([disk.writes, disk.closes, disk.aborts], [1, 0, 1])
  assert.equal(files.isChanged(), true)
})

test('Save as without a picker downloads a copy without touching the open file', async () => {
  const { disk } = await diskDocument()
  await files.saveDocument(true)
  assert.equal(disk.writes, 0)
})

// Wait at the database boundary, after the engine has made the copy.
function holdNextCopy() {
  const open = indexedDB.open
  return new Promise(ready => {
    indexedDB.open = (...args) => {
      indexedDB.open = open
      const request = {}
      ready(() => {
        const real = open(...args)
        real.onsuccess = () => { request.result = real.result; request.onsuccess() }
      })
      return request
    }
  })
}

test('waiting autosaves keep just one copy of the new revision', async () => {
  await files.blankDocument()
  await make({ name: '처음' })
  const key = file.id + ':', held = holdNextCopy(), first = files.keepNow()
  const resume = await held
  await make({ name: '최신' })
  const second = files.keepNow(), third = files.keepNow()
  resume()
  await Promise.all([first, second, third])
  // Each copy writes its metadata and its blob.
  assert.equal(w.stores.puts.filter(k => k.startsWith(key)).length, 4)
  assert.equal(files.isKept(), true)
  assert.equal($('kept').dataset.state, 'done')
})

test('a completed autosave does not mark newer edits as kept', async () => {
  await files.blankDocument()
  await make({ name: '첫 사본' })
  const held = holdNextCopy(), first = files.keepNow()
  const resume = await held
  await make({ name: '다음 사본' })
  resume()
  await first
  assert.equal(files.isKept(), false)
  assert.equal($('kept').dataset.state, 'waiting')
  await files.keepNow()
  assert.equal($('kept').dataset.state, 'done')
})

test('a replacement never inherits an in-flight autosave or its old image base', async () => {
  await files.blankDocument()
  await make({ name: '이전 문서' })
  const held = holdNextCopy(), first = files.keepNow()
  const resume = await held
  const waiting = files.keepNow()
  file.owned = file.base = new Blob(['이전 파일'])
  await ask('blank')
  await files.settled('새 문서', { changed: true })
  resume()
  await Promise.all([first, waiting])
  assert.equal(file.kept, -1)
  assert.equal($('kept').textContent, '')
  assert.equal(file.owned ?? null, null)
  assert.equal([...stores.copies.values()].some(c => c.id === file.id), false)
})

test('an autosave warning belongs only to the revision and document that failed', async () => {
  await files.blankDocument()
  await make({ name: '복사할 문서' })
  stores.isFull = true
  try { await files.keepNow() } finally { stores.isFull = false; w.errors.length = 0 }
  assert.equal($('kept').dataset.state, 'failed')
  assert.match($('kept').title, /QuotaExceededError/)
  await files.keepNow()
  assert.equal($('kept').title, '')
  await make({ name: '지연된 저장' })
  const held = holdNextCopy(), late = files.keepNow()
  const resume = await held
  await ask('blank')
  await files.settled('다른 문서')
  stores.isFull = true
  try { resume(); await late } finally { stores.isFull = false; w.errors.length = 0 }
  assert.equal($('kept').textContent, '')
  assert.equal($('kept').title, '')
})

test('removing the current copy never promises an older revision or recreates the deleted one', async () => {
  const { latestCopy, listCopies, removeCopy } = await load('copies')
  await files.blankDocument()
  await make({ name: '이전 버전' })
  await files.keepNow()
  const older = await latestCopy(file.id)
  await make({ name: '아직 저장하지 않은 편집' })
  await files.keepNow()
  const current = await latestCopy(file.id)
  answers.yes = false
  try {
    await files.mayReplace()
    assert.doesNotMatch(asked.at(-1), /못했습니다/)
    await removeCopy(current.key)
    assert.equal(await files.mayReplace(), false)
    assert.match(asked.at(-1), /복사본도 남기지 못했습니다/)
    assert.notEqual($('kept').dataset.state, 'done')
    assert.equal(await layers(), 2)
    assert.deepEqual((await listCopies()).filter(c => c.id === file.id).map(c => c.key), [older.key])
    await files.restore(older)
    await files.mayReplace()
    assert.doesNotMatch(asked.at(-1), /못했습니다/)
    assert.equal(await layers(), 1)
  } finally { answers.yes = true }
})

test('a missing drawing or large base cannot count as a browser copy', async () => {
  const { latestCopy } = await load('copies')
  await files.blankDocument()
  await make({})
  await files.keepNow()
  const copy = await latestCopy(file.id), blob = stores.blobs.get(copy.key)
  answers.yes = false
  try {
    stores.blobs.delete(copy.key)
    await files.mayReplace()
    assert.match(asked.at(-1), /복사본도 남기지 못했습니다/)
    stores.blobs.set(copy.key, blob)
    await files.restore(copy)
    stores.copies.set(copy.key, { ...copy, large: true })
    await files.mayReplace()
    assert.match(asked.at(-1), /복사본도 남기지 못했습니다/)
  } finally { answers.yes = true; stores.copies.set(copy.key, copy) }
})

test('removing the active copy in the file menu clears its success indicator', async () => {
  await files.blankDocument()
  await make({})
  await files.keepNow()
  await files.openRecent()
  const box = page.querySelector('dialog')
  box.querySelector('.item').querySelectorAll('button')[1].click()
  await wait(110)
  box.close()
  assert.notEqual($('kept').dataset.state, 'done')
  assert.equal(files.isChanged(), true)
})

test('deleting a copy of a saved document does not label it as edited', async () => {
  await diskDocument()
  await files.keepNow()
  await files.saveDocument()
  await files.openRecent()
  const box = page.querySelector('dialog')
  box.querySelector('.item').querySelectorAll('button')[1].click()
  await wait(110)
  box.close()
  assert.equal(files.isChanged(), false)
  assert.equal($('kept').textContent, '')
})

test('failure to check storage never promises the drawing or discards it', async t => {
  await files.blankDocument()
  await make({})
  await files.keepNow()
  const error = t.mock.method(indexedDB, 'open', () => { throw Error('storage unavailable') })
  answers.yes = false
  try {
    assert.equal(await files.mayReplace(), false)
    assert.match(asked.at(-1), /복사본도 남기지 못했습니다/)
    assert.equal(await layers(), 1)
  } finally { error.mock.restore(); answers.yes = true; w.errors.length = 0 }
})

test('an edit during the copy check stops the replacement', async () => {
  await files.blankDocument()
  await make({})
  await files.keepNow()
  const held = holdNextCopy(), before = asked.length
  const leaving = files.mayReplace()
  const resume = await Promise.race([held, leaving.then(() => null)])
  assert.ok(resume, 'the copy must be checked in storage')
  await make({})
  resume()
  assert.equal(await leaving, false)
  assert.equal(asked.length, before)
  assert.equal(await layers(), 2)
})

test('a new document cannot inherit an older save still in progress', async () => {
  const { handle, disk } = await diskDocument()
  let finish
  const entering = new Promise(done => { handle.requestPermission = () => new Promise(yes => { finish = yes; done() }) })
  const saving = files.saveDocument()
  await entering
  await files.blankDocument()
  await make({ name: '새 문서' })
  finish('granted')
  await saving
  assert.equal(file.handle, null)
  assert.equal(disk.writes, 0)
  assert.equal(files.isChanged(), true)
})
