import assert from 'node:assert/strict'
import test from 'node:test'
import { engine } from './engine.mjs'

test('a library opened beside the document lends components and brings changes', async () => {
  const kit = await engine(), work = await engine()
  const button = kit.ask('create_node', { type: 'COMPONENT', name: 'Button', layoutMode: 'HORIZONTAL', padding: 10, fills: '#3355EE', children: [{ type: 'TEXT', name: 'Label', characters: '확인', fontSize: 14, fills: '#FFFFFF' }] }).id
  work.openLibrary('kit', kit.save())
  const copy = work.ask('create_instance', { library: 'kit', component: button }).id
  const label = () => work.ask('query_nodes', { in: copy, name: 'Label', insideInstances: true, full: true }).nodes[0]
  work.ask('update_node', { id: label().id, set: { characters: '저장' } })
  const picture = work.call('thumbnail', button + '\nkit', 160)
  assert.equal(String.fromCharCode(...picture.slice(1, 4)), 'PNG')

  kit.ask('update_node', { id: button, set: { fills: '#00AA55' } })
  work.openLibrary('kit', kit.save())
  assert.equal(work.ask('get_libraries').libraries[0].outdated.length, 1)
  assert.equal(work.ask('update_library', { library: 'kit' }).updated.length, 1)
  assert.match(JSON.stringify(work.ask('get_node', { id: copy }).fills), /#00AA55/)
  assert.equal(label().characters, '저장')

  // Another document in this window still has the library, until it is closed.
  work.call('blank')
  assert.equal(work.ask('get_libraries').libraries[0].open, true)
  work.call('close_library', 'kit')
  assert.throws(() => work.ask('create_instance', { library: 'kit', component: button }), /no library is/)
})
