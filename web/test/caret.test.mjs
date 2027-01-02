import assert from 'node:assert/strict'
import test from 'node:test'
import { load } from './modules.mjs'
import { openWindow, send } from './page.mjs'
import { until } from './window.mjs'

test('only a blinking insertion point needs a repeating timer', async t => {
  const active = new Set()
  t.mock.method(globalThis, 'setInterval', draw => { const timer = { draw }; active.add(timer); return timer })
  t.mock.method(globalThis, 'clearInterval', timer => active.delete(timer))
  const { ask, page } = await openWindow({})
  const { beginText, endText, typing } = await load('text')
  assert.equal(active.size, 0, 'idle window')
  const { id } = await ask('create_node', { type: 'TEXT', characters: '서울' })
  await beginText(id)
  assert.equal(active.size, 0, 'whole text selected')
  for (const [start, end] of [[1, 1], [2, 2], [0, 2], [0, 0]]) {
    page.activeElement.setSelectionRange(start, end)
    send(page, 'selectionchange')
    assert.equal(active.size, start === end ? 1 : 0)
  }
  await endText()
  assert.equal(active.size, 0, 'typing ended')

  await beginText(id, { at: [0, 0] })
  assert.equal(active.size, 1)
  send(page.activeElement, 'keydown', { key: 'z', code: 'KeyZ', ctrlKey: true, metaKey: true })
  await until(() => !typing(), 'undo removed the text')
  assert.equal(active.size, 0, 'undo closed the field')
})
