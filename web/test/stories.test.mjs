// The inspect tab should save the same code shown for the whole selection.
import assert from 'node:assert/strict'
import test from 'node:test'
import { handsOf } from './hands.mjs'
import { openWindow } from './page.mjs'

const w = await openWindow({}), { $, ask, page, state } = w
const { settle, choose, button, calm } = await handsOf(w)
const panel = $('panel')
const inspect = async ids => {
  await ask('set_selection', { ids })
  page.querySelectorAll('[role=tab]').find(el => el.textContent === '검사').click()
  await settle()
}
const format = () => panel.querySelector('[data-key="code"]')
const sample = () => panel.querySelector('pre')?.textContent

test('the code panel includes the last layer beyond the details panel limit', async t => {
  const nodes = Array.from({ length: 101 }, (_, i) => ({ type: 'TEXT', characters: 'Line ' + (i + 1) }))
  const { id } = await ask('create_node', { type: 'FRAME', children: nodes })
  const children = (await ask('get_node', { id, depth: 1 })).children.map(n => n.id)
  assert.equal(children.length, 101)
  await inspect(children)
  await choose('코드 형식', 'REACT')
  const copy = t.mock.method(navigator.clipboard, 'writeText', async () => {})
  button('복사', panel).click()
  await settle()
  const full = copy.mock.calls[0].arguments[0]
  assert.ok(full.includes('Line 100'))
  assert.ok(full.includes('Line 101'), 'the last line must be included')
  assert.equal(full, (await ask('export_code', { format: 'REACT', ids: children })).code)
  calm('whole selection')
})

test('Storybook shows both variants, offers save and leaves the selection untouched', async () => {
  const ids = []
  for (const tone of ['Normal', 'Alert']) ids.push((await ask('create_node', { type: 'COMPONENT', name: 'Tone=' + tone, children: [{ type: 'TEXT', characters: tone }] })).id)
  const { id } = await ask('combine_variants', { ids })
  await inspect([id])
  const undo = state.undo
  assert.ok(format().options.some(o => o.value === 'STORYBOOK'))
  await choose('코드 형식', 'STORYBOOK')
  const expected = (await ask('export_code', { format: 'STORYBOOK', id })).code
  assert.equal(sample(), expected)
  assert.equal(expected.match(/export const /g)?.length, 2)
  assert.ok(button('파일로 저장', panel))
  assert.deepEqual([...state.selection], [id])
  assert.equal(state.undo, undo)
  await choose('코드 형식', 'STORYBOOK TAILWIND')
  assert.match(sample(), /className=/)
  assert.doesNotMatch(sample(), /<style/)
  calm('Storybook')
})

test('a Vue component is shown with its styles or with Tailwind classes', async () => {
  const { id } = await ask('create_node', { type: 'FRAME', name: 'Card', children: [{ type: 'TEXT', characters: 'Two  {{ words }}' }] })
  await inspect([id])
  await choose('코드 형식', 'VUE')
  assert.match(sample(), /^<template>/)
  assert.match(sample(), /<style scoped>/)
  assert.ok(button('파일로 저장', panel))
  await choose('코드 형식', 'VUE TAILWIND')
  assert.match(sample(), / class="/)
  assert.doesNotMatch(sample(), /<style/)
  calm('Vue')
})

test('a hidden layer clears stale code and still lets the user change the format', async () => {
  const { id } = await ask('create_node', { type: 'FRAME', name: 'Visible' })
  await inspect([id])
  await choose('코드 형식', 'REACT')
  assert.match(sample(), /export function Visible/)
  await ask('update_node', { id, set: { visible: false } })
  await settle()
  assert.equal(sample(), undefined, 'no previous code beside a hidden selection')
  assert.ok(format())
  assert.ok(panel.textContent.includes('숨겨진 레이어'))
  assert.equal(button('파일로 저장', panel), undefined)
  await choose('코드 형식', 'CSS')
  assert.equal(format().value, 'CSS')
  calm('retry after a hidden layer')
})
