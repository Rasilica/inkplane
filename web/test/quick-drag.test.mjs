// A pointer can move and lift before the worker has answered the initial pick.
import assert from 'node:assert/strict'
import test from 'node:test'
import { handsOf } from './hands.mjs'
import { load } from './modules.mjs'
import { openWindow, send } from './page.mjs'

const w = await openWindow({}), { ask, state } = w
const { canvas, point, settle, node, key, calm } = await handsOf(w)
const { setView } = await load('view')
const { marks } = await load('overlay')
const rect = (x = 0) => ask('create_node', { type: 'RECTANGLE', x, y: 0, width: 100, height: 50 })
const put = (kind, at, more) => send(canvas, kind, { ...point(at), ...more })
const origin = [50, 25]
async function setup() {
  await ask('blank')
  setView({ x: -100, y: -100, zoom: 1 })
  const { id } = await rect()
  await ask('set_selection', { ids: [] })
  await settle()
  return { id, undo: state.undo }
}
async function position(id) { const { x, y } = await node(id); return [x, y] }
function quick(from, to, more = {}) {
  put('pointerdown', from, more)
  put('pointermove', to, more)
  put('pointerup', to, more)
}

test('a quick move before picking ends moves the layer once and can be undone', async () => {
  const { id, undo } = await setup()
  quick(origin, [82, 43])
  await settle()
  assert.deepEqual(await position(id), [32, 18])
  assert.equal(state.undo, undo + 1)
  await ask('undo')
  assert.deepEqual(await position(id), [0, 0])
  calm('move before pick')
})

test('a quick area from empty space selects the objects inside and leaves no outline', async () => {
  const { id, undo } = await setup()
  quick([-20, -20], [120, 70])
  await settle()
  assert.deepEqual([...state.selection], [id])
  assert.equal(marks.marquee, null)
  assert.equal(state.undo, undo)
  calm('area before pick')
})

test('only the last position is needed when the pick takes several moves', async () => {
  const { id, undo } = await setup()
  put('pointerdown', origin)
  for (let dx = 1; dx <= 40; dx++) put('pointermove', [50 + dx, 40])
  await settle()
  const preview = await position(id)
  put('pointerup', [90, 40])
  await settle()
  assert.deepEqual(preview, [40, 15])
  assert.deepEqual(await position(id), preview)
  assert.equal(state.undo, undo + 1)
  calm('held while picking')
})

test('two quick pointer sequences stay in their own order', async () => {
  const { id, undo } = await setup()
  quick(origin, [60, 30])
  quick([60, 30], [75, 40])
  await settle()
  assert.deepEqual(await position(id), [25, 15])
  assert.equal(state.undo, undo + 2)
  await ask('undo')
  assert.deepEqual(await position(id), [10, 5])
  calm('two quick drags')
})

test('a quick Alt drag copies once, but cancellation and a tiny move add nothing', async () => {
  const { id, undo } = await setup()
  quick(origin, [51, 26], { altKey: true })
  await settle()
  for (const kind of ['pointercancel', 'Escape']) {
    put('pointerdown', origin)
    put('pointermove', [150, 100], { altKey: true })
    if (kind === 'Escape') key('Escape', { key: 'Escape' })
    else put(kind, [150, 100])
    await settle()
  }
  assert.equal(state.undo, undo)
  assert.deepEqual(await position(id), [0, 0])
  quick(origin, [170, 100], { altKey: true })
  await settle()
  assert.equal((await ask('query_nodes', { type: 'RECTANGLE' })).total, 2)
  assert.deepEqual(await position(id), [0, 0])
  assert.deepEqual(await position(state.selection[0]), [120, 75])
  assert.equal(state.undo, undo + 1)
  calm('copy and cancel')
})

test('the release coordinate wins when the last motion was coalesced', async () => {
  const { id, undo } = await setup()
  put('pointerdown', origin)
  put('pointermove', [63, 30])
  put('pointerup', [80, 41])
  await settle()
  assert.deepEqual(await position(id), [30, 16])
  assert.equal(state.undo, undo + 1)
  calm('release sample')
})

test('fast Shift areas extend the selection without overtaking each other', async () => {
  const { id } = await setup()
  const { id: next } = await rect(200)
  await ask('set_selection', { ids: [] })
  await settle()
  quick([-20, -20], [120, 70])
  quick([180, -20], [320, 70], { shiftKey: true })
  await settle()
  assert.deepEqual([...state.selection].sort(), [id, next].sort())
  assert.equal(marks.marquee, null)
  calm('two areas')
})

test('a second finger cancels a pending drag and starts no edit', async () => {
  const { id, undo } = await setup()
  const one = { pointerType: 'touch', pointerId: 1 }, two = { pointerType: 'touch', pointerId: 2 }
  put('pointerdown', origin, one)
  put('pointermove', [120, 60], one)
  put('pointerdown', [270, 100], two)
  put('pointermove', [280, 110], two)
  put('pointerup', [280, 110], two)
  put('pointerup', [120, 60], one)
  await settle()
  assert.deepEqual(await position(id), [0, 0])
  assert.equal(state.undo, undo)
  calm('pinch while picking')
})

test('opening a new tab mid-pick leaves the old and new documents untouched', async () => {
  const { id, undo } = await setup()
  const { newDocument } = await load('files'), { nextTab, isSeveral } = await load('tabs')
  put('pointerdown', origin)
  put('pointermove', [90, 55], { altKey: true })
  await newDocument()
  put('pointerup', [90, 55], { altKey: true })
  await settle()
  assert.ok(isSeveral())
  assert.equal((await ask('query_nodes', { type: 'RECTANGLE' })).total, 0)
  assert.equal(state.undo, 0)
  await nextTab(-1)
  await settle()
  assert.deepEqual(await position(id), [0, 0])
  assert.equal((await ask('query_nodes', { type: 'RECTANGLE' })).total, 1)
  assert.equal(state.undo, undo)
  calm('new tab while picking')
})
