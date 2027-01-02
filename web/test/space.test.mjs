// The color space of the document in the page tab.
import assert from 'node:assert/strict'
import test from 'node:test'
import { handsOf } from './hands.mjs'
import { load } from './modules.mjs'
import { openWindow } from './page.mjs'

const w = await openWindow({}), { ask, state, page } = w
const { settle, choose, node } = await handsOf(w)
const { css, fromScreen, seen } = await load('color')

test('a document changes to Display P3 and its colors keep their look or their numbers', async () => {
  const { id } = await ask('create_node', { type: 'RECTANGLE', width: 100, height: 100, fills: '#FF0000' })
  const fill = async () => (await node(id)).fills[0].color
  await ask('set_selection', { ids: [] })
  await settle()
  assert.equal(seen('#FF0000'), '#FF0000')
  await choose('문서 색 공간', 'DISPLAY_P3')
  assert.deepEqual([state.wide, await fill()], [true, '#EA3323'])
  // Chips say what the numbers mean, and a color taken from the screen gets the document's numbers.
  assert.equal(seen('#FF000080'), 'color(display-p3 1 0 0 / 0.502)')
  assert.match(css({ type: 'SOLID', color: '#00FF00', opacity: 1 }), /display-p3 0 1 0/)
  assert.equal(fromScreen('#FF0000'), '#EA3323')
  const keep = [...page.querySelectorAll('label.check')].find(l => l.textContent === '바꿀 때 보이는 색 유지').querySelector('input')
  keep.checked = false
  keep.dispatchEvent(new Event('change'))
  await choose('문서 색 공간', 'SRGB')
  assert.deepEqual([state.wide, await fill()], [false, '#EA3323'])
  await ask('undo')
  await ask('undo')
  assert.deepEqual([state.wide, await fill()], [false, '#FF0000'])
})
