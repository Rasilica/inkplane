// Layers as code that can be changed and made again.
import assert from 'node:assert/strict'
import test from 'node:test'
import { handsOf } from './hands.mjs'
import { load } from './modules.mjs'
import { openWindow, send } from './page.mjs'

const asked = []
const w = await openWindow({ confirm: text => { asked.push(text); return false } }), { ask, state, page } = w
const { settle, button, choose, calm } = await handsOf(w)
const { commandNamed } = await load('keys'), { isCode, isPart } = await load('imports'), { paste } = await load('clipboard')
const box = () => page.querySelector('dialog[open]') ?? page.querySelector('dialog')
const open = async () => { await commandNamed('JSX로 만들기…').action(); await settle(); return box().querySelector('textarea') }
await ask('state')

test('code of layers is told apart from that of web pages', () => {
  assert.deepEqual(['a.jsx', 'Card.design.jsx', 'a.js', 'a.tsx'].map(isPart), [true, true, false, false])
  assert.deepEqual(['<Frame w={4} />', ' <>\n <Text>a</Text></>', '<Rect/>', '<Framework />', '<Button>a</Button>', '<div>', 'export const A = () => <Frame />'].map(isCode), [true, true, true, false, false, false, false])
})

test('a text is made into layers, and mistakes are told beside it', async () => {
  const input = await open()
  assert.equal(input.value, '')
  input.value = '<Frame name="카드" flex="col" gap={8}>\n  <Text>제목</Text>\n  <Box />\n</Frame>'
  button('만들기', box()).click()
  await settle()
  assert.match(box().querySelector('.warn').textContent, /^3번째 줄: <Box> 요소는 없습니다/)
  assert.equal(input.value.includes('카드'), true)
  const event = send(input.parentElement, 'cancel', {})
  assert.deepEqual([asked, event?.defaultPrevented ?? true], [['고친 내용을 버릴까요?'], true])
  input.value = input.value.replace('<Box />', '<Rect w={30} h={10} />')
  const steps = state.undo
  send(input, 'keydown', { key: 'Enter', metaKey: true })
  await settle()
  assert.equal(box(), null)
  const made = await ask('get_node', { id: state.selection[0], depth: 1 })
  assert.deepEqual([made.name, made.children.length, state.undo], ['카드', 2, steps + 1])
  const { free } = await load('specs'), { setView, view } = await load('view')
  setView({ ...view, zoom: 0.5 })
  await ask('create_node', { type: 'RECTANGLE', x: 2000, y: -50, width: 100, height: 40 })
  assert.deepEqual(await free(), { x: 2180, y: -50 }, 'beside everything on the page, frame or not')
  await ask('undo')
  await ask('set_selection', { ids: [made.id] })
  calm('making layers')
})

test('selected layers come as code and what is made of it goes beside them', async () => {
  const [id] = state.selection, old = await ask('get_node', { id })
  const input = await open()
  assert.match(input.value, /^<Frame name="카드" flex="col" gap=\{8\}/)
  input.value = input.value.replace('제목', '바꾼 제목')
  button('만들기', box()).click()
  await settle()
  const made = await ask('get_node', { id: state.selection[0], depth: 1 })
  assert.deepEqual([made.id !== id, made.x, made.y, made.children[0].characters], [true, old.x + old.width + 80, old.y, '바꾼 제목'])
  page.querySelectorAll('[role=tab]').find(el => el.textContent === '검사').click()
  await settle()
  await choose('코드 형식', 'DESIGN_JSX')
  assert.match(w.$('panel').querySelector('pre').textContent, /바꾼 제목/)
  calm('code of a selection')
})

test('pasted JSX becomes layers', async () => {
  await ask('set_selection', { ids: [] })
  await paste({ text: '<>\n<Rect name="하나" w={10} h={10} />\n<Rect name="둘" x={20} w={10} h={10} />\n</>' })
  const made = await Promise.all(state.selection.map(id => ask('get_node', { id })))
  assert.deepEqual([made.map(n => n.name), made[1].x - made[0].x], [['하나', '둘'], 20])
  calm('pasting')
})
