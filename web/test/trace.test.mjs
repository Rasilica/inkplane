// Turning a picture into shapes.
import assert from 'node:assert/strict'
import test from 'node:test'
import { handsOf } from './hands.mjs'
import { load } from './modules.mjs'
import { openWindow, send } from './page.mjs'

const w = await openWindow({}), { ask, page, state } = w
const { settle, button, calm } = await handsOf(w)
const { openTrace } = await load('trace')

test('a layer is previewed as shapes and replaced in one step', async () => {
  const { id } = await ask('create_node', { type: 'FRAME', name: '로고', x: 10, y: 20, width: 80, height: 40, fills: ['#2A66FF'], children: [{ type: 'ELLIPSE', x: 10, y: 10, width: 20, height: 20, fills: ['#FFC020'] }] })
  await ask('set_selection', { ids: [id] })
  await settle()
  const steps = state.undo
  await openTrace()
  await settle()
  const box = page.querySelector('dialog'), status = box.querySelectorAll('p').find(p => p.getAttribute('role') === 'status')
  assert.deepEqual([status.textContent, state.undo], ['도형 2개', steps])
  assert.ok(box.querySelector('img').src)
  const colors = box.querySelectorAll('input')[0]
  colors.value = 2
  send(colors, 'input')
  await settle()
  assert.equal(status.textContent, '도형 2개')
  button('벡터로 변환', box).click()
  await settle()
  const made = await ask('get_node', { id: state.selection[0], depth: 1 })
  assert.deepEqual([made.name, made.x, made.y, made.width, made.height, made.children.map(c => c.type).join()], ['로고', 10, 20, 80, 40, 'VECTOR,VECTOR'])
  assert.deepEqual([state.undo, page.querySelector('dialog'), (await ask('query_nodes', { type: 'ELLIPSE' })).nodes.length], [steps + 1, null, 0])
  calm('tracing')
})

test('a layer without anything to see cannot be traced', async () => {
  const { id } = await ask('create_node', { type: 'FRAME', width: 20, height: 20, fills: [] })
  await ask('set_selection', { ids: [id] })
  await openTrace()
  await settle()
  const box = page.querySelector('dialog')
  assert.match(box.textContent, /보이는 부분이 없습니다/)
  assert.equal(button('벡터로 변환', box).disabled, true)
  box.close()
  calm('an empty layer')
})
