import assert from 'node:assert/strict'
import test from 'node:test'
import { startPage, DiskFile } from './worker.mjs'

test('pasting recognizes the document, even when another file in this window reuses its ids', async () => {
  const { ask } = await startPage()
  const setup = async fills => {
    const { id: style } = await ask('create_style', { type: 'FILL', name: '색', fills })
    const { id } = await ask('create_node', { type: 'COMPONENT', name: '단추', fillStyle: style })
    const { id: box } = await ask('create_node', { type: 'RECTANGLE', fillStyle: style })
    return { style, id, box }
  }
  const a = await setup('#FF6600')
  const component = await ask('copy_nodes', { id: a.id })
  const rectangle = await ask('copy_nodes', { id: a.box })
  const paste = async ({ html }) => {
    const { ids: [id] } = await ask('paste_nodes', { html })
    return ask('get_node', { id })
  }
  assert.equal((await paste(component)).type, 'INSTANCE')
  await assert.rejects(ask('open', { from: new DiskFile(Buffer.from('damaged')) }))
  assert.equal((await paste(component)).type, 'INSTANCE')

  await ask('blank')
  const b = await setup('#0033FF')
  assert.deepEqual(b, a)
  const pasted = await paste(rectangle)
  assert.notEqual(pasted.fillStyle, b.style)
  assert.match(JSON.stringify(pasted.fills), /#FF6600/)
  assert.equal((await paste(component)).type, 'COMPONENT')
  assert.match(JSON.stringify((await ask('get_node', { id: b.box })).fills), /#0033FF/)
})

test('a restarted worker cannot treat a previous clipboard as its own', async () => {
  const { ask, restartEngine } = await startPage()
  const component = async name => (await ask('create_node', { type: 'COMPONENT', name })).id
  const id = await component('이전 단추')
  const { html } = await ask('copy_nodes', { id })
  await restartEngine()
  assert.equal(await component('새 단추'), id)
  const { ids: [copy] } = await ask('paste_nodes', { html })
  const node = await ask('get_node', { id: copy })
  assert.deepEqual([node.type, node.name], ['COMPONENT', '이전 단추'])
})
