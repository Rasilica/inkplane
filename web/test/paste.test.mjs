import assert from 'node:assert/strict'
import test from 'node:test'
import { load } from './modules.mjs'
import { startPage } from './worker.mjs'

test('pasted and dropped things stand where they were put, as one step', async () => {
  const { ask, state } = await startPage(), { paste } = await load('clipboard'), { add } = await load('assets'), { view } = await load('view')
  Object.assign(view, { x: 0, y: 0, zoom: 1, width: 800, height: 600 })
  const frame = (await ask('create_node', { type: 'FRAME', x: 100, y: 100, width: 200, height: 200 })).id
  const steps = state.undo, boxOf = async id => { const { x, y, width, height, parent } = await ask('get_node', { id }); return { middle: [x + width / 2, y + height / 2].map(Math.round), parent } }

  await paste({ text: '붙여넣은 글' })
  assert.equal(state.undo, steps + 1)
  assert.deepEqual((await boxOf(state.selection[0])).middle, [400, 300])

  await paste({ files: [new File(['<svg xmlns="http://www.w3.org/2000/svg" width="20" height="20"><rect width="20" height="20"/></svg>'], 'a.svg', { type: 'image/svg+xml' })] }, [150, 160])
  assert.deepEqual(await boxOf(state.selection[0]), { middle: [50, 60], parent: frame })
  assert.equal(state.undo, steps + 2)

  // An asset that is clicked goes into the selected frame, and one that is dropped into the frame there.
  const maker = async parent => (await ask('create_node', { type: 'RECTANGLE', width: 10, height: 10, ...(parent && { parent }) })).id
  await ask('set_selection', { ids: [frame] })
  await add(maker)
  assert.deepEqual(await boxOf(state.selection[0]), { middle: [100, 100], parent: frame })
  await add(maker, [120, 130])
  assert.deepEqual(await boxOf(state.selection[0]), { middle: [20, 30], parent: frame })
  assert.equal(state.undo, steps + 4)

  // Layers pasted while they are still selected stand beside themselves, not in themselves.
  const { id: other } = await ask('create_node', { type: 'FRAME', x: 1000, y: 0, width: 300, height: 300 }), { html } = await ask('copy_nodes', { ids: [frame] })
  await ask('set_selection', { ids: [other] })
  await paste({ html })
  assert.deepEqual(await boxOf(state.selection[0]), { middle: [150, 150], parent: other })
  await paste({ html })
  assert.deepEqual(await boxOf(state.selection[0]), { middle: [150, 150], parent: other })
  await ask('move_node', { ids: state.selection, parent: state.page })
  const [left, , width] = state.box
  await paste({ html })
  const again = await boxOf(state.selection[0])
  assert.deepEqual([again.parent, again.middle[0]], [state.page, left + width * 1.5 + 40])

  // A component dropped on itself becomes an instance beside it.
  const { ids: [component] } = await ask('create_component', { ids: [frame] })
  await add(async () => (await ask('create_instance', { component })).id, [200, 200])
  assert.equal((await boxOf(state.selection[0])).parent, state.page)
})

test('a picture in a pasted layer survives without custom HTML and after saving', async () => {
  const { ask, state } = await startPage(), { paste } = await load('clipboard')
  const { id } = await ask('create_node', { type: 'RECTANGLE', width: 12, height: 7, fills: '#A05C24' })
  const data = await ask('export', { args: { id, format: 'PNG' } })
  const { image } = await ask('take_image', { data: data.slice(0) })
  await ask('update_node', { id, set: { fills: [{ type: 'IMAGE', image }] } })
  const { html } = await ask('copy_nodes', { id })
  await ask('blank')
  await paste({ html: html.split('<span data-pictures')[0] }, [0, 0])
  const [copy] = state.selection
  assert.ok(copy)
  await ask('open', { from: await ask('save') })
  const pasted = await ask('image', { hash: image })
  assert.deepEqual(Buffer.from(await pasted.arrayBuffer()), Buffer.from(data))
  assert.deepEqual(Buffer.from(await ask('export', { args: { id: copy, format: 'PNG' } })), Buffer.from(data))
})
