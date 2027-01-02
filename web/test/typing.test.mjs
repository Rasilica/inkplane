// Writing in the window: the hidden field, the caret, styles of characters and the history.
import assert from 'node:assert/strict'
import test from 'node:test'
import { handsOf } from './hands.mjs'
import { load } from './modules.mjs'
import { openWindow, send, wait } from './page.mjs'

const w = await openWindow({}), { $, ask, page, state } = w
const { canvas, settle, key, point, drag, click, node, calm } = await handsOf(w)
const { typing } = await load('text'), field = () => page.activeElement
/** Put text where the caret is, as the keyboard does. */
const write = async (text, more = {}) => {
  const el = field(), { selectionStart: from, selectionEnd: to, value } = el
  el.value = value.slice(0, from) + text + value.slice(to)
  el.setSelectionRange(from + text.length, from + text.length)
  send(el, 'input', more)
  await settle()
}
const words = async () => (await node(state.selection[0])).characters

test('a text is drawn, written in and closed as one step', async () => {
  await ask('state')
  key('KeyT')
  await click([100, 100])
  assert.ok(typing())
  await write('안녕')
  await write(' 🙂')
  await write('!')
  assert.equal(await words(), '안녕 🙂!')
  key('Escape', { key: 'Escape' })
  await settle()
  assert.equal(typing(), null)
  assert.equal(state.undo, 1)
  assert.equal((await node(state.selection[0])).name, '안녕 🙂!')
  calm('writing')
})

test('Hangul is composed in place, and what was composed is one text', async () => {
  key('Enter', { key: 'Enter' })
  await settle()
  field().setSelectionRange(6, 6)
  send(page, 'selectionchange')
  const el = field()
  send(el, 'compositionstart')
  for (const syllable of ['ㅎ', '하', '한']) {
    el.value = '안녕 🙂!' + syllable
    el.setSelectionRange(7, 7)
    send(el, 'input', { isComposing: true })
    await wait(5)
  }
  // Keys of the input method are not shortcuts.
  send(el, 'keydown', { key: 'Process', code: 'Escape', isComposing: true, keyCode: 229 })
  send(el, 'compositionend')
  await settle()
  assert.equal(await words(), '안녕 🙂!한')
  assert.ok(typing())
  calm('composing')
})

test('the arrows, a double click and a drag choose characters', async () => {
  const el = field(), id = state.selection[0]
  await ask('update_node', { id, set: { characters: 'one two\nthree' } })
  key('Escape', { key: 'Escape' })
  await settle()
  key('Enter', { key: 'Enter' })
  await settle()
  assert.deepEqual([el.selectionStart, el.selectionEnd], [0, 13])
  el.setSelectionRange(2, 2)
  send(page, 'selectionchange')
  key('ArrowDown', { key: 'ArrowDown' })
  await settle()
  assert.ok(el.selectionStart >= 9 && el.selectionStart <= 11, String(el.selectionStart))
  key('ArrowUp', { key: 'ArrowUp', shiftKey: true })
  await settle()
  assert.deepEqual([el.selectionStart, el.selectionDirection], [2, 'backward'])
  key('End', { key: 'End' })
  await settle()
  assert.equal(el.selectionEnd, 7)
  const { matrix, size } = state.outlines[0], at = (x, y) => [matrix[4] + x, matrix[5] + y]
  for (let i = 0; i < 2; i++) for (const kind of ['pointerdown', 'pointerup']) send(canvas, kind, { ...point(at(size[0] - 6, 4)), timeStamp: 100 + i })
  await settle()
  assert.equal(el.value.slice(el.selectionStart, el.selectionEnd), 'two')
  await drag(at(0, 4), at(size[0] + 2, size[1] - 4))
  assert.equal(el.selectionStart, 0)
  assert.ok(el.selectionEnd > 10)
  calm('choosing')
})

test('styles go to the chosen characters or to those written next', async () => {
  const el = field(), id = state.selection[0]
  el.setSelectionRange(0, 3)
  send(page, 'selectionchange')
  key('KeyB', { key: 'ㅠ', metaKey: true })
  await settle()
  const ranges = (await node(id)).styledRanges
  assert.deepEqual([ranges[0].start, ranges[0].end, ranges[0].fontStyle], [0, 3, 'Bold'], JSON.stringify(ranges))
  el.setSelectionRange(13, 13)
  send(page, 'selectionchange')
  key('KeyU', { metaKey: true })
  await settle()
  await write('!')
  assert.equal((await node(id)).styledRanges.at(-1).textDecoration, 'UNDERLINE')
  // The keys mean the same with the Hangul layout on.
  key('KeyZ', { key: 'ㅋ', metaKey: true })
  await settle()
  assert.equal(await words(), 'one two\nthree')
  assert.equal(el.value, 'one two\nthree')
  assert.ok(typing(), 'writing goes on')
  key('KeyZ', { key: 'ㅋ', metaKey: true, shiftKey: true })
  await settle()
  assert.equal(await words(), 'one two\nthree!')
  key('Escape', { key: 'Escape' })
  await settle()
  calm('styles')
})

test('a text emptied by hand is gone, and one never written in leaves no step', async () => {
  const id = state.selection[0], steps = state.undo
  key('KeyT')
  await click([400, 400])
  key('Escape', { key: 'Escape' })
  await settle()
  assert.equal(state.undo, steps)
  await ask('set_selection', { ids: [id] })
  key('Enter', { key: 'Enter' })
  await settle()
  await write('')
  key('Escape', { key: 'Escape' })
  await settle()
  await assert.rejects(node(id))
  await ask('undo')
  await settle()
  calm('emptying')
})

test('tools and layers are chosen while writing', async () => {
  await ask('create_node', { type: 'RECTANGLE', x: 600, y: 0, width: 50, height: 50 })
  key('KeyT')
  await drag([100, 300], [300, 340])
  await write('고정 너비 글')
  const id = state.selection[0]
  assert.deepEqual([(await node(id)).width, (await node(id)).characters], [200, '고정 너비 글'])
  await click([625, 25])
  assert.equal(typing(), null)
  assert.equal((await node(state.selection[0])).type, 'RECTANGLE')
  assert.equal((await node(id)).characters, '고정 너비 글')
  calm('leaving')
})

test.after(() => setTimeout(() => process.exit(process.exitCode ?? 0), 50))
