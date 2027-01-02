// Frames as slides: their list, how they take turns, and the show itself.
import assert from 'node:assert/strict'
import test from 'node:test'
import { handsOf } from './hands.mjs'
import { load } from './modules.mjs'
import { openWindow, send, wait } from './page.mjs'

const w = await openWindow({}), { $, ask, page, state } = w
const { settle, button, choose, input, type, node, calm } = await handsOf(w)
const panel = $('panel'), tab = async name => { panel.parentElement.querySelectorAll('button').find(b => b.textContent === name).click(); await settle() }
const names = () => [...panel.querySelector('ol.slides').querySelectorAll('li')].map(li => li.querySelector('button').textContent)
const ids = []

test('the frames of the page are listed and put in another order', async () => {
  for (const [i, name] of ['하나', '둘', '셋'].entries()) ids.push((await ask('create_node', { type: 'FRAME', name, x: i * 500, y: 0, width: 400, height: 225, fills: '#FFFFFF' })).id)
  await ask('set_selection', { ids: [] })
  await tab('프로토타입')
  assert.deepEqual(names(), ['1하나', '2둘', '3셋'])
  button('셋 앞으로', panel).click()
  await settle()
  assert.deepEqual(names(), ['1하나', '2셋', '3둘'])
  await ask('undo')
  await settle()
  await ask('set_selection', { ids: [ids[0]] })
  const { addSlide } = await load('slides')
  addSlide()
  await settle()
  const { slides } = await ask('get_slides')
  assert.deepEqual([slides.map(s => s.name).join(), state.selection[0]], ['하나,슬라이드 4,둘,셋', slides[1].id])
  await ask('undo')
  await settle()
  calm('the list')
})

test('a slide is told how to leave and a layer how to appear', async () => {
  await ask('set_selection', { ids: [ids[0]] })
  await settle()
  await choose('다음 슬라이드로 넘어갈 때', 'PUSH_FROM_RIGHT')
  await type(input('시간', panel), '500')
  const notes = panel.querySelectorAll('textarea').find(el => el.getAttribute('aria-label') === '발표자 노트')
  await type(notes, '인사부터')
  const wait5 = input('시간이 지나면 저절로 넘어가기', panel) ?? panel.querySelectorAll('label').find(l => l.textContent.includes('저절로')).querySelector('input')
  for (const checked of [true, false]) { wait5.checked = checked; send(wait5, 'change'); await settle() }
  assert.deepEqual(structuredClone((await node(ids[0])).slide), { transition: 'PUSH_FROM_RIGHT', duration: .5, notes: '인사부터' })
  const { id } = await ask('create_node', { type: 'RECTANGLE', parent: ids[1], width: 100, height: 100, fills: '#FF0000' })
  await ask('set_selection', { ids: [id] })
  await settle()
  button('등장 효과 추가', panel).click()
  await settle()
  await choose('효과', 'SLIDE_FROM_LEFT')
  assert.deepEqual(structuredClone((await node(id)).appears), { style: 'SLIDE_FROM_LEFT', duration: .5 })
  calm('settings')
})

test('the show goes on by keys, and tells the speaker what the others do not see', async () => {
  await ask('set_selection', { ids: [ids[0]] })
  const { startShow } = await load('slides')
  await startShow()
  const box = page.querySelector('dialog.player'), press = async key => { send(box, 'keydown', { key }); await wait(700) }, at = () => box.querySelector('header span').textContent
  await wait(60)
  assert.equal(at(), '1 / 3')
  await press('n')
  assert.equal(box.querySelector('.notes').textContent, '인사부터')
  await press('ArrowRight')
  assert.equal(at(), '2 / 3')
  // The layer first, then the next slide.
  await press(' ')
  assert.equal(at(), '2 / 3')
  await press('PageDown')
  assert.equal(at(), '3 / 3')
  assert.equal(box.querySelector('.next').textContent, '마지막 슬라이드입니다.')
  await press('Enter')
  assert.equal(at(), '3 / 3')
  await press('ArrowLeft')
  assert.equal(at(), '2 / 3')
  assert.equal(box.querySelectorAll('.stage .screen').length, 1)
  box.close()
  await settle()
  calm('the show')
})

test.after(() => setTimeout(() => process.exit(process.exitCode ?? 0), 50))
