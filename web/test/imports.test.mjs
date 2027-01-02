// Files and code of other programs in the window.
import assert from 'node:assert/strict'
import test from 'node:test'
import { handsOf } from './hands.mjs'
import { load } from './modules.mjs'
import { openWindow, send, wait } from './page.mjs'
import { MemoryFile } from './worker.mjs'

const w = await openWindow({ confirm: () => true }), { $, ask, state } = w
const { canvas, settle, calm } = await handsOf(w)
const { isCode, isPart, isWhole } = await load('imports'), { paste } = await load('clipboard'), { file } = await load('files')
const drop = async one => {
  send(canvas, 'drop', { clientX: 100, clientY: 100, dataTransfer: { types: ['Files'], files: [one] } })
  await wait(300)
  await settle()
}
await ask('state')

test('Pixso import warnings and errors are understandable in Korean', async () => {
  const { explain } = await load('explain')
  assert.match(explain('missing image'), /이미지/)
  assert.match(explain('Pixso: it has no pages'), /페이지가 없습니다/)
  assert.match(explain('Pixso: damaged Zstd frame'), /손상/)
})

test('files and code are told apart', () => {
  assert.deepEqual(['a.sketch', 'a.PEN', 'a.PIX', 'a.pix.png', 'a.fig', 'a.html'].map(isWhole), [true, true, true, false, false, false])
  assert.deepEqual(['a.drawio', 'a.drawio.png', 'a.png', 'a.svg', 'a.mmd', 'a.html', 'a.md'].map(isPart), [true, true, false, false, true, true, true])
  assert.deepEqual(['flowchart LR\n a --> b', '%% note\nsequenceDiagram\n A->>B: hi', '<!DOCTYPE html><p>a', '<mxfile><diagram/></mxfile>'].map(isCode), [true, true, true, true])
  assert.deepEqual(['graph paper', 'pie', 'the pie\n', '<p>a</p>', 'mindmap'].map(isCode), [false, false, false, false, false])
})

test('pasted Mermaid becomes layers in one step, and broken code stays text', async () => {
  const steps = state.undo
  await paste({ text: 'flowchart LR\n a[하나] --> b[둘]' })
  assert.deepEqual([state.selection.length, state.undo], [1, steps + 1])
  const frame = await ask('get_node', { id: state.selection[0], depth: 1 })
  assert.deepEqual([frame.name, frame.type, frame.children.length], ['다이어그램', 'FRAME', 3])
  await ask('delete_node', { ids: [frame.id] })
  await paste({ text: '<!doctype html><title>x</title>' })
  assert.equal((await ask('get_node', { id: state.selection[0] })).type, 'TEXT')
  assert.match(w.said.at(-1), /HTML 요소가 없습니다/)
  calm('pasting code')
})

test('a dropped web page goes into the document, a dropped design opens', async () => {
  await drop(new MemoryFile(['<body style="margin:0"><h1 style="float:left">제목</h1><p>본문</p></body>'], '소개.html'))
  const { pages } = await ask('get_document')
  assert.equal(pages.length, 1)
  assert.match((await ask('query_nodes', { text: '본문' })).nodes[0].characters, /본문/)
  await drop(new MemoryFile([JSON.stringify({ version: '2.8', children: [{ type: 'frame', id: 'a', name: '화면', width: 50, height: 50, children: [] }, { type: 'mystery', id: 'b' }] })], '시안.pen'))
  assert.deepEqual([file.name, $('title').value, state.undo], ['시안', '시안', 0])
  assert.equal((await ask('query_nodes', { name: '화면' })).nodes.length, 1)
  assert.match(w.said.at(-1), /원본과 다르게 옮긴 항목/)
  calm('dropping files')
})

test('a file is not blamed for what the one before it lost, and fonts it lacks are named', async () => {
  const pen = children => new MemoryFile([JSON.stringify({ version: '2.8', children })], '다음.pen')
  await drop(pen([{ type: 'mystery', id: 'b' }, { type: 'text', id: 't', content: '글', fontFamily: 'No Such Font' }]))
  assert.match(w.said.at(-1), /^원본과 다르게 옮긴 항목.* · 편집기에 없는 글꼴이 있습니다: No Such Font\./)
  assert.equal($('notice').hidden, false)
  await drop(pen([{ type: 'frame', id: 'a', width: 50, height: 50, children: [] }]))
  assert.equal($('notice').hidden, true)
  calm('opening one file after another')
})
