// Notes, shapes, lines between layers and mind maps.
import assert from 'node:assert/strict'
import test from 'node:test'
import { handsOf } from './hands.mjs'
import { load } from './modules.mjs'
import { openWindow, send, wait } from './page.mjs'

const w = await openWindow({ confirm: () => true }), { $, ask, page, state } = w
const { canvas, settle, key, point, drag, click, button, type, choose, node, pickItem, calm } = await handsOf(w)
const { setView } = await load('view'), { setTool } = await load('pointer'), { typing, endText } = await load('text'), { marks } = await load('overlay')
const panel = $('panel'), field = $('typing')
setView({ x: -200, y: -200, zoom: 1 })
const write = async text => { field.value += text; field.setSelectionRange(field.value.length, field.value.length); send(field, 'input'); await settle() }
const only = () => { assert.equal(state.selection.length, 1); return node(state.selection[0]) }
const twice = async at => { await click(at); send(canvas, 'dblclick', point(at)); await settle() }
const textOf = async id => (await ask('get_node', { id, depth: 1 })).children.find(c => c.type === 'TEXT').characters
let a, b, line

test('a click with the note tool makes a note that is written on at once', async () => {
  key('KeyS')
  await click([100, 100])
  assert.ok(typing())
  await write('첫 메모')
  await endText()
  a = (await only()).id
  assert.deepEqual(structuredClone((await node(a)).board), { kind: 'STICKY' })
  assert.equal(await textOf(a), '첫 메모')
  // A note without words stays, and is one step to undo.
  const before = state.undo
  setTool('shape')
  await drag([400, -20], [600, 220])
  await endText()
  b = (await only()).id
  assert.deepEqual([state.undo, (await node(b)).width, (await node(b)).height], [before + 1, 200, 240])
  calm('notes')
})

test('a line is drawn between two layers, shows where it goes and is written on', async () => {
  key('KeyX')
  send(canvas, 'pointermove', point([100, 100]))
  await wait(30)
  assert.equal(marks.join.id, a)
  await drag([100, 100], [500, 100], false)
  assert.equal(marks.join.id, b)
  send(canvas, 'pointerup', point([500, 100]))
  await settle()
  line = await only()
  assert.deepEqual([line.connector.start.node, line.connector.end.node, marks.join], [a, b, null])
  assert.equal(state.outlines[0].board, 'CONNECTOR')
  const [from, to] = [state.outlines[0].lines[0][0], state.outlines[0].lines.at(-1).at(-1)]
  await twice([(from[0] + to[0]) / 2, (from[1] + to[1]) / 2])
  assert.ok(typing())
  await write('그다음')
  await endText()
  assert.equal(state.selection[0], line.id)
  line = await node(line.id)
  assert.equal((await node(line.connector.label)).characters, '그다음')
  // The end is pulled away from its layer.
  await drag(to, [500, 400])
  assert.equal((await node(line.id)).connector.end, undefined)
  await ask('undo')
  calm('a line')
})

test('the panel changes how lines and notes look, and the next ones look like it', async () => {
  await ask('set_selection', { ids: [line.id] })
  await settle()
  button('곡선', panel).click()
  await settle()
  await choose('시작점 모양', 'CIRCLE_FILLED', panel)
  button('화살표 방향 바꾸기', panel).click()
  await settle()
  const now = (await node(line.id)).connector
  assert.deepEqual([now.line, now.startCap, now.endCap], ['CURVED', 'ARROW_LINES', 'CIRCLE_FILLED'])
  await type(panel.querySelectorAll('input').find(i => i.getAttribute('aria-label') === '라벨'), '바꾼 라벨')
  assert.equal((await node(now.label)).characters, '바꾼 라벨')
  await ask('set_selection', { ids: [b] })
  await settle()
  await choose('도형 종류', 'DIAMOND', panel)
  button('분홍', panel).click()
  await settle()
  const drawn = (await ask('get_node', { id: b, depth: 1 })).children.find(c => c.board)
  assert.equal(drawn.fills[0].color, '#F8C9EC')
  assert.equal(button('분홍', panel).getAttribute('aria-pressed'), 'true')
  assert.equal(button('두께', panel), undefined)
  setTool('shape')
  await click([500, 600])
  await endText()
  assert.equal((await only()).board.shape, 'DIAMOND')
  calm('the panel')
})

test('a note goes on in the next one, or in a line that is pulled from it', async () => {
  await ask('set_selection', { ids: [a] })
  await settle()
  const { x, y, width, height } = await node(a)
  await click([x + width / 2, y + height + 22])
  assert.ok(typing())
  await write('아래')
  await endText()
  const below = await only()
  assert.deepEqual([below.x, below.y > y + height, await textOf(below.id)], [x, true, '아래'])
  await ask('set_selection', { ids: [below.id] })
  await settle()
  await drag([below.x + below.width + 22, below.y + below.height / 2], [500, 600])
  assert.deepEqual([(await only()).connector.start.node, (await only()).connector.start.side], [below.id, 'RIGHT'])
  await ask('set_selection', { ids: [a, b] })
  await settle()
  const { commandNamed } = await load('keys')
  await commandNamed('커넥터로 잇기').action()
  await settle()
  calm('going on')
})

test('a mind map is made from an outline and grows with the keyboard', async () => {
  const { openMindMap } = await load('board')
  openMindMap()
  const box = page.querySelector('dialog'), input = box.querySelector('textarea')
  button('만들기', box).click()
  await settle()
  assert.ok(page.querySelector('dialog'), 'nothing is made of nothing')
  input.value = '계획\n  디자인\n  개발'
  button('만들기', box).click()
  await settle()
  assert.equal(page.querySelector('dialog'), null)
  const root = await only()
  assert.deepEqual(structuredClone(root.topic), {})
  canvas.focus()
  send(canvas, 'keydown', { code: 'Tab', key: 'Tab' })
  await settle()
  assert.ok(typing())
  await write('시험')
  send(field, 'keydown', { code: 'Tab', key: 'Tab' })
  await settle()
  await wait(80)
  assert.ok(typing(), 'the next topic is open')
  // Left empty it is gone again.
  await endText()
  await settle()
  const words = async () => (await ask('query_nodes', { type: 'TEXT' })).nodes.map(n => n.characters)
  assert.equal((await words()).filter(w => ['계획', '디자인', '개발', '시험', ''].includes(w)).sort().join(), ',,개발,계획,디자인,시험')
  calm('a mind map')
})

test('a size badge clears the lower add button without moving ordinary badges', async () => {
  const { draw, held } = await load('overlay'), ink = canvas.getContext('2d')
  const sticky = await ask('create_sticky', { text: '메모' })
  const mind = await ask('create_mind_map', { outline: '출시\n  테스트' })
  const frame = await ask('create_node', { type: 'FRAME', width: 120, height: 80 })
  for (const ids of [[frame.id], [sticky.id, frame.id], [sticky.id], [mind.topics[1]]]) {
    await ask('set_selection', { ids })
    await settle()
    const bottom = Math.max(...held().points.map(p => p[1])), buttons = []
    const { arc, roundRect } = ink
    let top
    ink.arc = (_, y, r) => { if (y > bottom) buttons.push(y + r) }
    ink.roundRect = (_, y) => { top = y }
    try { draw() } finally { Object.assign(ink, { arc, roundRect }) }
    if (ids.includes(frame.id)) assert.equal(top, bottom + 7)
    else {
      assert.equal(buttons.length, 1)
      assert.ok(top >= buttons[0] + 4, `size starts at ${top}, button ends at ${buttons[0]}`)
    }
  }
})

test('a board of Figma opens as a new document', async () => {
  const { bare } = await load('files')
  assert.deepEqual([bare('회의.jam'), bare('발표.deck')], ['회의', '발표'])
})
