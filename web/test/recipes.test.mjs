// Mesh gradients and shaders in the color picker.
import assert from 'node:assert/strict'
import test from 'node:test'
import { handsOf } from './hands.mjs'
import { load } from './modules.mjs'
import { openWindow, send, wait } from './page.mjs'

const w = await openWindow({}), { ask, page } = w
const { settle, button, choose, input, type, node, calm } = await handsOf(w)
const { handleOf, resample } = await load('recipes')
const picker = () => page.querySelector('.picker')
const recipe = async id => structuredClone(await ask('get_recipe', { image: (await node(id)).fills[0].image }))

const { id } = await ask('create_node', { type: 'RECTANGLE', width: 200, height: 100, fills: '#7B61FF' })
await ask('set_selection', { ids: [id] })
await settle()

test('a fill becomes a mesh whose points move and change color', async () => {
  button('색상 바꾸기').click()
  await settle()
  await choose('종류', 'MESH', picker())
  const first = (await recipe(id)).mesh
  assert.deepEqual([first.columns, first.rows, first.points.length], [3, 3, 9])
  const { type: kind, scaleMode } = (await node(id)).fills[0]
  assert.deepEqual([kind, scaleMode], ['IMAGE', 'CROP'])

  const points = picker().querySelector('.mesh').querySelectorAll('button')
  points[4].dispatchEvent(new Event('focus'))
  send(picker().querySelector('.mesh').querySelectorAll('button')[4], 'keydown', { key: 'ArrowRight', shiftKey: true })
  await settle()
  assert.deepEqual((await recipe(id)).mesh.points[4].at, [0.6, 0.5])
  const code = picker().querySelectorAll('input').find(b => b.getAttribute('aria-label') === '색상 코드')
  code.focus()
  code.value = '#00FF00'
  code.dispatchEvent(new Event('blur'))
  await settle()
  assert.equal((await recipe(id)).mesh.points[4].color, '#00FF00')
  await type(input('가로 지점 수', picker()), '5')
  const wide = (await recipe(id)).mesh
  assert.deepEqual([wide.columns, wide.points.length, wide.points[7].color], [5, 15, '#00FF00'])
  await ask('undo')
  await ask('undo')
  assert.notEqual((await recipe(id)).mesh.points[4].color, '#00FF00')
  calm('mesh')
})

test('a shader shows what can be set and says in Korean what is wrong', async () => {
  await choose('종류', 'SHADER', picker())
  await type(input('width', picker()), '40')
  assert.deepEqual((await recipe(id)).shader.values, { width: 40 })
  const area = picker().querySelector('textarea'), wrong = picker().querySelector('.warn')
  const write = async code => { area.value = code; send(area, 'input'); await wait(700); await settle() }
  await write('uniform bool on = true;\nhalf4 main(float2 p) { return p.x > 9.0 && on ? half4(1) : tint; }')
  assert.deepEqual([wrong.hidden, wrong.textContent], [false, '2번째 줄: ‘tint’의 정의를 찾을 수 없습니다.'])
  assert.deepEqual((await recipe(id)).shader.values, { width: 40 })
  await write('uniform bool on = true;\nhalf4 main(float2 p) { return p.x > 9.0 && on ? half4(1) : half4(0, 0, 0, 1); }')
  assert.equal(wrong.hidden, true)
  const box = picker().querySelectorAll('input').find(el => el.type === 'checkbox')
  box.checked = false
  send(box, 'change')
  await settle()
  assert.deepEqual((await recipe(id)).shader.values, { on: false })
  await choose('종류', 'SOLID', picker())
  assert.equal((await node(id)).fills[0].type, 'SOLID')
  calm('shader')
})

test('handles are where the engine puts them', () => {
  const points = [0, .5, 1].flatMap(y => [0, .4, 1].map(x => ({ at: [x, y], color: '#000000' }))), mesh = { columns: 3, rows: 3, points }
  const near = (a, b) => a.every((v, i) => Math.abs(v - b[i]) < 1e-9)
  assert.ok(near(handleOf(mesh, 4, 'right'), [1 / 6, 0]) && near(handleOf(mesh, 4, 'up'), [0, -1 / 6]) && near(handleOf(mesh, 0, 'right'), [.4 / 3, 0]))
  assert.equal(handleOf(mesh, 0, 'left'), null)
  assert.equal(resample(mesh, 2, 4, a => a).points.length, 8)
})
