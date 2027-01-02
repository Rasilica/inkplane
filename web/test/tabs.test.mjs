// Several documents in one window.
import assert from 'node:assert/strict'
import test from 'node:test'
import { handsOf } from './hands.mjs'
import { load } from './modules.mjs'
import { openWindow, wait } from './page.mjs'
import { MemoryFile } from './worker.mjs'

const asked = [], answers = { yes: true }
const w = await openWindow({ confirm: text => { asked.push(text); return answers.yes } }), { $, ask, state } = w
const { settle, button, calm } = await handsOf(w)
const files = await load('files'), { file } = files, tabs = await load('tabs'), { view, setView } = await load('view')
const make = async (name, x = 0) => (await ask('create_node', { type: 'RECTANGLE', name, x, width: 10, height: 10 })).id
const names = async () => (await ask('query_nodes', {})).nodes.map(n => n.name).join()
const shown = () => $('docs').querySelectorAll('.doc').map(el => el.textContent)
const now = () => $('docs').querySelectorAll('button').find(b => b.getAttribute('aria-current')).textContent
const go = async name => { $('docs').querySelectorAll('button').find(b => b.textContent === name).click(); await settle(); await settle() }
const until = async (is, what) => { for (let i = 0; i < 200; i++) { if (is()) return; await wait(20) } assert.fail(what) }
await ask('state')

test('a file opens beside the document at work, which stays as it was', async () => {
  const id = await make('첫째', 100)
  await make('둘째')
  await ask('set_selection', { ids: [id] })
  setView({ zoom: 3, x: 50, y: 60 })
  const packed = new MemoryFile([await (await files.pack()).arrayBuffer()], '다른 문서.fig'), steps = state.undo
  await files.openAside(packed)
  assert.deepEqual([shown(), now(), asked.length], [['제목 없는 디자인', '다른 문서'], '다른 문서', 0])
  await make('셋째')
  assert.equal(await names(), '첫째,둘째,셋째')
  await go('제목 없는 디자인')
  assert.deepEqual([await names(), state.selection.join(), state.undo, view.zoom, view.x, files.isChanged()], ['첫째,둘째', id, steps, 3, 50, true])
  await ask('undo')
  assert.equal(await names(), '첫째')
  await ask('redo')
  await tabs.nextTab(1)
  assert.deepEqual([file.name, await names(), state.undo], ['다른 문서', '첫째,둘째,셋째', 1])
  calm('two tabs')
})

test('a file that cannot be opened takes no tab', async () => {
  await assert.rejects(files.openAside(new MemoryFile([Uint8Array.of(1, 2, 3)], '깨짐.fig')))
  assert.deepEqual([shown().length, now(), await names(), state.undo], [2, '다른 문서', '첫째,둘째,셋째', 1])
  w.errors.length = 0
})

test('a tab with unsaved work closes only when told so', async () => {
  answers.yes = false
  asked.length = 0
  await tabs.closeTab()
  assert.deepEqual([asked.length, shown().length], [1, 2])
  answers.yes = true
  button('제목 없는 디자인 탭 닫기').click()
  await until(() => $('docs').hidden, 'one tab is left')
  await settle()
  assert.deepEqual([file.name, await names()], ['다른 문서', '첫째,둘째,셋째'])
  await files.newDocument()
  await files.newDocument()
  assert.equal(shown().length, 2, 'an empty document is not kept for another')
  await tabs.closeTab()
  assert.deepEqual([$('docs').hidden, file.name], [true, '다른 문서'])
  calm('closing')
})

test('every tab comes back after a crash and after a reload', async () => {
  await files.newDocument()
  await make('넷째')
  file.name = '새것'
  await files.keepNow()
  files.tell()
  w.workers.last.onerror({ message: 'unreachable' })
  await until(() => w.said.some(text => /다시 시작했습니다/.test(text)), 'the window says so')
  await settle()
  assert.deepEqual([file.name, await names()], ['새것', '넷째'])
  await go('다른 문서')
  assert.equal(await names(), '첫째,둘째,셋째')
  w.errors.length = w.said.length = 0
  await tabs.restoreTabs()
  await settle()
  assert.deepEqual([shown(), now(), await names()], [['다른 문서', '새것'], '다른 문서', '첫째,둘째,셋째'])
  await go('새것')
  assert.equal(await names(), '넷째')
  await files.openAside(new MemoryFile([JSON.stringify({ version: '2.8', children: [{ type: 'frame', id: 'a', name: '화면', width: 50, height: 50, children: [] }] })], '시안.pen'))
  await go('새것')
  await tabs.restoreTabs()
  await settle()
  assert.deepEqual(shown(), ['다른 문서', '새것', '시안'])
  await go('시안')
  assert.equal(await names(), '화면')
  calm('coming back')
})

test('the number of tabs has a limit', async () => {
  while (shown().length < 10) { await files.newDocument(); await make('하나') }
  await assert.rejects(files.newDocument(), /10개까지/)
  calm('many tabs')
})

test.after(() => setTimeout(() => process.exit(process.exitCode ?? 0), 50))
