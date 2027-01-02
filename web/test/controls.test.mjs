// Controls: how the prototype tab sets one up, and how the player works them by pointer and keyboard.
import assert from 'node:assert/strict'
import test from 'node:test'
import { handsOf } from './hands.mjs'
import { load } from './modules.mjs'
import { openWindow, send, wait } from './page.mjs'

const w = await openWindow({}), { $, ask, page, state } = w
const { settle, button, choose, input, type, node, calm } = await handsOf(w)
const panel = $('panel'), tab = async name => { panel.parentElement.querySelectorAll('button').find(b => b.textContent === name).click(); await settle() }
const select = async id => { await ask('set_selection', { ids: [id] }); await settle() }
const make = async (type, more) => (await ask('create_node', { type, ...more })).id
const own = async id => structuredClone((await node(id)).behaviour)
let screen, set, box, field, slider

test('a set of variants becomes a checkbox, and its copies say where that was set', async () => {
  screen = await make('FRAME', { name: '화면', width: 400, height: 300, fills: '#FFFFFF' })
  const ids = []
  for (const [i, [name, fills]] of [['모양=켬', '#0000FF'], ['모양=끔', '#FF0000']].entries()) ids.push(await make('COMPONENT', { name, x: 600 + i * 40, width: 20, height: 20, fills }))
  set = (await ask('combine_variants', { ids })).id
  await select(set)
  await tab('프로토타입')
  await choose('컨트롤 종류', 'CHECKBOX')
  assert.ok(panel.querySelector('.hint.warn').textContent.includes('구분할 수 없습니다'))
  await choose('켜짐을 나타내는 속성', '모양')
  await choose('켜졌을 때의 값', '켬')
  assert.deepEqual(await own(set), { kind: 'CHECKBOX', property: '모양', yes: '켬', no: '끔' })
  assert.equal(panel.querySelector('.hint.warn'), null)
  assert.deepEqual(panel.querySelector('.looks').querySelectorAll('li').map(li => li.textContent), ['모양=켬켜짐', '모양=끔꺼짐'])
  box = (await ask('create_instance', { component: ids[1], parent: screen, x: 10, y: 10 })).id
  await select(box)
  assert.ok(panel.textContent.includes('컴포넌트에서 정한 동작입니다: 체크박스'))
  button('컴포넌트 선택', panel).click()
  await settle()
  assert.deepEqual([...state.selection], [set])
  calm('a set')
})

test('fields and sliders are told their parts, limits and placeholder', async () => {
  field = await make('FRAME', { name: '이름', parent: screen, x: 10, y: 50, width: 200, height: 30, fills: '#EEEEEE', children: [{ type: 'TEXT', name: '값', x: 5, y: 5, characters: '이름을 적어 주세요', fontSize: 14 }] })
  await select(field)
  await choose('컨트롤 종류', 'TEXT_FIELD')
  await choose('글자 레이어', '값')
  const secret = panel.querySelectorAll('label').find(l => l.textContent.includes('비밀번호')).querySelector('input')
  for (const checked of [true, false]) { secret.checked = checked; send(secret, 'change'); await settle() }
  assert.deepEqual(await own(field), { kind: 'TEXT_FIELD', parts: { text: '값' } })
  await choose('글자 레이어', '')
  assert.deepEqual(await own(field), { kind: 'TEXT_FIELD' })
  slider = await make('FRAME', { name: '음량', parent: screen, x: 10, y: 100, width: 100, height: 10, fills: '#CCCCCC', children: [{ type: 'RECTANGLE', name: '손잡이', width: 10, height: 10, fills: '#000000' }] })
  await select(slider)
  await choose('컨트롤 종류', 'SLIDER')
  assert.ok(panel.querySelector('.hint.warn').textContent.includes('손잡이 또는 채워지는 부분'))
  await choose('손잡이', '손잡이')
  await type(input('최대', panel), '10')
  assert.deepEqual(await own(slider), { kind: 'SLIDER', parts: { thumb: '손잡이' }, max: 10 })
  calm('settings')
})

test('the player works them by keyboard and by pointer', async () => {
  const { openPlayer } = await load('player')
  await openPlayer(screen)
  await wait(60)
  const player = page.querySelector('dialog.player'), stage = player.querySelector('.stage'), text = player.querySelector('textarea.typing')
  const press = async (key, more = {}) => { send(page.activeElement, 'keydown', { key, ...more }); await wait(250) }
  const now = () => ask('play_key', { key: 'F13' }).then(s => structuredClone(s.controls))
  const shown = async id => (await ask('play_key', { key: 'F13' })).controls.focus?.id === id
  assert.equal(stage.querySelector('.ring'), null)
  await press('Tab')
  assert.ok(await shown(box))
  assert.ok(stage.querySelector('.ring'))
  await press(' ')
  await press('Tab')
  assert.ok(await shown(field))
  assert.equal(page.activeElement, text)
  // A letter is typed and starts nothing over.
  text.value = '한r'
  text.setSelectionRange(2, 2)
  send(text, 'input')
  await press('r')
  assert.deepEqual((({ value, start, end }) => ({ value, start, end }))((await now()).focus.text), { value: '한r', start: 2, end: 2 })
  assert.ok(stage.querySelector('.caret'))
  await press('Tab')
  assert.ok(await shown(slider))
  await press('End')
  await press('Tab')
  assert.equal((await now()).focus, null)
  assert.equal(page.activeElement.closest('header') !== null, true)
  // Escape leaves the control first, and only then the player.
  stage.focus()
  await wait(100)
  assert.ok(await shown(box))
  const isKept = () => { let kept = false; send(player, 'cancel', { preventDefault: () => { kept = true } }); return kept }
  assert.equal(isKept(), true)
  await press('Escape')
  assert.equal(isKept(), false)
  player.close()
  await settle()
  calm('the player')
})

test.after(() => setTimeout(() => process.exit(process.exitCode ?? 0), 50))
