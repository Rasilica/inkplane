// Finding and replacing characters, and counting what a design uses.
import assert from 'node:assert/strict'
import test from 'node:test'
import { handsOf } from './hands.mjs'
import { openWindow, send, wait } from './page.mjs'

const w = await openWindow({}), { $, ask, page, said, state } = w
const { settle, button, key, node, calm } = await handsOf(w)
const { openFind } = await (await import('./modules.mjs')).load('find'), { openSearch } = await (await import('./modules.mjs')).load('keys')
const field = label => page.querySelector('.finder').querySelectorAll('input').find(el => el.getAttribute('aria-label') === label)
const write = async (label, text) => { const el = field(label); el.focus(); el.value = text; send(el, 'input'); await wait(160); await settle() }
const press = async (label, key, more = {}) => { send(field(label), 'keydown', { key, ...more }); await settle() }
const counted = () => page.querySelector('.finder').querySelector('output').textContent

test('characters are found one after another and replaced', async () => {
  for (const [i, characters] of ['사과 3개', '사과와 배, 사과', 'Apple apple'].entries()) await ask('create_node', { type: 'TEXT', characters, x: 0, y: i * 40 })
  openFind()
  await write('찾을 글자', '사과')
  assert.equal(counted(), '1 / 3')
  await press('찾을 글자', 'Enter')
  const first = state.selection[0]
  await press('찾을 글자', 'Enter')
  assert.equal(counted(), '2 / 3')
  assert.notEqual(state.selection[0], first)
  await press('찾을 글자', 'Enter', { shiftKey: true })
  assert.deepEqual([counted(), state.selection[0]], ['1 / 3', first])
  field('바꿀 글자').value = '감'
  await press('바꿀 글자', 'Enter')
  assert.equal(counted(), '1 / 2')
  button('모두 바꾸기').click()
  await settle()
  assert.equal(counted(), '없음')
  const all = (await ask('query_nodes', { type: 'TEXT' })).nodes.map(n => n.id)
  assert.deepEqual((await Promise.all(all.map(node))).map(n => n.characters).sort(), ['Apple apple', '감 3개', '감와 배, 감'])
  assert.ok(said.some(text => text.includes('2곳')))
  calm('replacing')
})

test('case and whole words narrow the search, and undo is followed', async () => {
  await write('찾을 글자', 'apple')
  assert.equal(counted(), '1 / 2')
  button('대소문자 구분').click()
  await settle()
  assert.equal(counted(), '1 / 1')
  button('대소문자 구분').click()
  await write('찾을 글자', 'app')
  assert.equal(counted(), '1 / 2')
  button('단어 단위로 찾기').click()
  await settle()
  assert.equal(counted(), '없음')
  await write('찾을 글자', '사과')
  await ask('undo')
  await wait(240)
  await settle()
  assert.equal(counted(), '1 / 1')
  await press('찾을 글자', 'Escape')
  assert.equal(page.querySelector('.finder'), null)
  calm('narrowing')
})

test('layers are found by an XPath too, and a mistake is explained', async () => {
  key('KeyF', { metaKey: true, ctrlKey: false })
  await settle()
  const box = page.querySelector('dialog.search') ?? (openSearch('layer'), page.querySelector('dialog.search')), input = box.querySelector('input')
  const look = async text => { input.value = text; send(input, 'input'); await settle(); return box.querySelector('.results').textContent }
  assert.match(await look("//TEXT[starts-with(@characters, 'Apple')]"), /^Apple apple/)
  assert.match(await look('//TEXT['), /XPath/)
  assert.equal(box.querySelectorAll('.results button').length, 0)
  send(input, 'keydown', { key: 'Escape' })
  calm('XPath')
})

test('what the page uses is counted, and an entry selects its layers', async () => {
  for (const [i, fills] of ['#FF0000', '#FF0000', '#FE0101'].entries()) await ask('create_node', { type: 'RECTANGLE', name: 'Box', x: i * 60, y: 300, width: 50, height: 50, fills })
  await ask('set_selection', { ids: [] })
  page.querySelectorAll('[role=tab]').find(el => el.textContent === '검사').click()
  await settle()
  button('이 페이지의 색상·글자·간격 세기').click()
  await settle()
  const lists = page.querySelectorAll('.usage'), of = title => lists.find(el => el.firstChild.textContent === title)
  assert.ok(of('거의 같은 색상').textContent.includes('#FE0101 → #FF0000'))
  of('색상').querySelectorAll('button').find(el => el.textContent.startsWith('#FF0000')).click()
  await settle()
  assert.equal(state.selection.length, 2)
  calm('counting')
})
