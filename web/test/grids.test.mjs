// Layout guides in the design tab and over the canvas.
import assert from 'node:assert/strict'
import test from 'node:test'
import { handsOf } from './hands.mjs'
import { load } from './modules.mjs'
import { openWindow } from './page.mjs'

const w = await openWindow({}), { $, ask, page, state } = w
const { settle, button, choose, input, key, node, pickItem, type, calm } = await handsOf(w)
const { view } = await load('view')
const guides = async () => structuredClone(await node(state.selection[0])).layoutGrids

test('guides are added, changed and shared as a style', async () => {
  const { id } = await ask('create_node', { type: 'FRAME', name: 'Page', x: 0, y: 0, width: 1200, height: 800 })
  await ask('set_selection', { ids: [id] })
  await settle()
  button('레이아웃 가이드 추가').click()
  await pickItem('열')
  assert.deepEqual(await guides(), [{ pattern: 'COLUMNS', color: '#FF00001A', alignment: 'STRETCH', count: 12, gutterSize: 20 }])
  await type(input('개수'), '4')
  await type(input('바깥 여백'), '80')
  const [{ grids: [{ stripes }] }] = structuredClone(await ask('layout_grids'))
  assert.deepEqual([stripes.length, stripes[0], stripes[3]], [4, [0, 80, 325], [0, 875, 1120]])
  await choose('정렬', 'MIN')
  assert.equal((await guides())[0].sectionSize, 60)
  await type(input('개수'), '')
  assert.equal((await guides())[0].count, 'AUTO')
  button('레이아웃 가이드 추가').click()
  await pickItem('격자')
  assert.equal((await guides()).length, 2)
  globalThis.prompt = () => '기본 그리드'
  const palettes = $('panel').querySelectorAll('section').find(el => el.textContent.startsWith('레이아웃 가이드')).querySelectorAll('button')
  palettes.find(b => b.getAttribute('aria-label') === '공유 스타일').click()
  await settle()
  await pickItem('새 스타일 만들기…')
  const { styles } = await ask('get_styles')
  assert.deepEqual([styles[0].name, styles[0].styleType, styles[0].layoutGrids.length], ['기본 그리드', 'GRID', 2])
  assert.equal((await node(id)).gridStyle, styles[0].id)
  calm('guides')
})

test('Shift+G hides the guides', async () => {
  assert.equal(view.grids, true)
  key('KeyG', { shiftKey: true })
  await settle()
  assert.equal(view.grids, false)
  key('KeyG', { shiftKey: true })
  await settle()
  assert.equal(view.grids, true)
  calm('hiding')
})
