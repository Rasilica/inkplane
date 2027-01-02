// People at work in the window: keys, pointer, panels and menus with the real engine behind them.
// The document has no pixels, so this says nothing about how things look.
import assert from 'node:assert/strict'
import test from 'node:test'
import { handsOf } from './hands.mjs'
import { load } from './modules.mjs'
import { openWindow, send, wait } from './page.mjs'
import { until } from './window.mjs'

const w = await openWindow({ files: () => [] }), { $, ask, page, state } = w
const { canvas, settle, key, point, drag, click, button, input, type, choose, node, pickItem, calm } = await handsOf(w)
const { COMMANDS } = await load('keys'), { queue } = await load('pointer')

test('the window starts with an empty document', () => {
  calm('start')
  assert.equal($('title').value, '제목 없는 디자인')
  assert.equal($('tools').querySelectorAll('button').length > 8, true)
})

test('a frame and a layer in it are drawn, moved and taken back one by one', async () => {
  await ask('state')
  key('KeyF')
  await drag([0, 0], [300, 200])
  const [frame] = state.selection
  assert.deepEqual((await node(frame)).width, 300)
  key('KeyR')
  await drag([20, 20], [80, 60])
  const [box] = state.selection
  assert.equal((await node(box)).parent, frame, 'it goes into the frame it is drawn in')
  const steps = state.undo
  await drag([50, 40], [90, 110])
  assert.deepEqual([(await node(box)).x, (await node(box)).y], [60, 90])
  assert.equal(state.undo, steps + 1)
  // Escape in the middle of a drag leaves everything as it was.
  await drag([90, 110], [200, 150], false)
  key('Escape', { key: 'Escape' })
  send(canvas, 'pointerup', point([200, 150]))
  await settle()
  assert.deepEqual([(await node(box)).x, state.undo], [60, steps + 1])
  key('KeyZ', { metaKey: true })
  await settle()
  assert.equal((await node(box)).x, 20)
  await type(input('X'), '10+4*2')
  assert.equal((await node(box)).x, 18)
  calm('drawing')
})

test('a frame pasted while it is selected stands beside itself', async () => {
  const [box] = state.selection, { parent: frame } = await node(box), { copyLayers, pasteHeld } = await load('clipboard')
  await ask('set_selection', { ids: [frame] })
  await copyLayers(false)
  for (const x of [340, 680]) {
    await pasteHeld()
    const { type, parent, x: at } = await node(state.selection[0])
    assert.deepEqual([type, parent, at], ['FRAME', state.page, x])
  }
  await ask('delete_node', { ids: [state.selection[0]] })
  await ask('undo')
  for (let i = 0; i < 2; i++) await ask('undo')
  await ask('set_selection', { ids: [box] })
  await settle()
  calm('pasting')
})

test('layers are folded and renamed in the tree', async () => {
  const rows = () => $('layers').querySelectorAll('.layer'), before = rows().length
  rows()[0].querySelector('.fold').click()
  await settle()
  assert.equal(rows().length, before - 1)
  rows()[0].querySelector('.fold').click()
  await settle()
  assert.equal(rows().length, before)
  key('KeyR', { metaKey: true })
  await settle()
  const field = $('layers').querySelector('input')
  field.value = '카드'
  send(field, 'keydown', { key: 'Enter' })
  await settle()
  assert.equal((await node(state.selection[0])).name, '카드')
  calm('the tree')
})

test('an image fill gets its opacity in the picker', async () => {
  const png = Buffer.from('iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==', 'base64')
  const { image } = await ask('take_image', { data: new Uint8Array(png).buffer }), [id] = state.selection
  await ask('update_node', { id, set: { fills: [{ type: 'IMAGE', image, scaleMode: 'FILL' }] } })
  await settle()
  button('색상 바꾸기', $('panel')).click()
  await settle()
  await type(input('불투명도', page.querySelector('.picker')), '40')
  assert.equal((await node(id)).fills[0].opacity, .4)
  page.querySelector('.picker').remove()
  calm('the picker')
})

test('a shadow is seen while its values are dragged, and keeps its opacity with a new color', async () => {
  const { id } = await ask('create_node', { type: 'RECTANGLE', x: 0, y: 600, width: 100, height: 100, fills: '#FFFFFF', effects: [{ type: 'DROP_SHADOW', offset: { x: 0, y: 4 }, radius: 12, spread: 0, color: '#00000040' }] })
  await ask('set_selection', { ids: [id] })
  await settle()
  button('효과 설정', $('panel')).click()
  const box = page.querySelector('.picker'), shadow = async () => (await node(id)).effects[0], steps = state.undo
  const mark = input('Y', box).parentNode.querySelector('.mark'), at = x => ({ clientX: x, pointerId: 1, button: 0 })
  send(mark, 'pointerdown', at(0))
  for (const x of [4, 8, 12]) send(mark, 'pointermove', at(x))
  await settle()
  const during = (await shadow()).offset.y
  assert.ok(during > 4, 'the shadow moves with the pointer')
  send(mark, 'pointerup', at(12))
  await settle()
  assert.deepEqual([(await shadow()).offset.y, state.undo], [during, steps + 1])
  assert.equal(input('색상', box).value, '000000')
  await type(input('색상', box), '#FF0000')
  assert.equal((await shadow()).color, '#FF000040')
  await type(input('불투명도', box), '50')
  assert.equal((await shadow()).color, '#FF000080')
  box.remove()
  await ask('delete_node', { ids: [id] })
  await settle()
  calm('the shadow')
})

test('grain and texture show what their kind has', async () => {
  const { id } = await ask('create_node', { type: 'RECTANGLE', x: 0, y: 600, width: 100, height: 100, fills: '#FFFFFF', effects: [{ type: 'NOISE', noiseType: 'MONOTONE', noiseSize: 1, density: .5, color: '#00000040' }, { type: 'TEXTURE', noiseSize: 4, radius: 8 }] })
  await ask('set_selection', { ids: [id] })
  await settle()
  const [grain, texture] = $('panel').querySelectorAll('button').filter(b => b.title === '효과 설정'), effect = async at => (await node(id)).effects[at]
  grain.click()
  const box = page.querySelector('.picker')
  await choose('노이즈 종류', '두 색', box)
  await type(input('두 번째 색상', box), '#FF0000')
  assert.deepEqual([(await effect(0)).noiseType, (await effect(0)).secondaryColor], ['DUOTONE', '#FF0000'])
  await choose('노이즈 종류', '여러 색', box)
  assert.equal(input('색상', box), undefined, 'grain of many colors has none of its own')
  await type(input('불투명도', box), '30')
  assert.equal((await effect(0)).opacity, .3)
  box.remove()
  texture.click()
  key('Escape', { key: 'Escape' })
  await settle()
  assert.deepEqual([...state.selection], [id], 'Escape closes the panel and keeps the selection')
  const keep = page.querySelector('.picker').querySelector('input[type=checkbox]')
  keep.checked = true
  send(keep, 'change')
  await settle()
  assert.equal((await effect(1)).clipToShape, true)
  page.querySelector('.picker').remove()
  await ask('delete_node', { ids: [id] })
  await settle()
  calm('grain and texture')
})

test('one side is changed without touching the others', async () => {
  const { id } = await ask('create_node', { type: 'FRAME', x: 0, y: 600, width: 200, height: 100, layoutMode: 'HORIZONTAL', padding: 8, cornerRadius: 6, fills: '#FFFFFF', strokes: '#000000', strokeWeight: 2 })
  const { id: other } = await ask('create_node', { type: 'FRAME', x: 300, y: 600, width: 200, height: 100, layoutMode: 'HORIZONTAL', padding: 30, cornerRadius: 12, fills: '#FFFFFF', strokes: '#000000', strokeWeight: 5 })
  await ask('set_selection', { ids: [id] })
  await settle()
  assert.equal(input('좌우 여백').value, '8')
  await type(input('좌우 여백'), '20')
  await type(input('왼쪽 위'), '1')
  await type(input('위쪽'), '4')
  const sides = async id => { const { padding, cornerRadius, strokeWeights } = await node(id); return JSON.stringify([padding, cornerRadius, strokeWeights]) }
  assert.equal(await sides(id), '[[8,20,8,20],[1,6,6,6],[4,2,2,2]]')
  // What the layers do not share stays as it is in each of them.
  await ask('set_selection', { ids: [id, other] })
  await settle()
  await type(input('상하 여백'), '3')
  await type(input('왼쪽 아래'), '9')
  await type(input('아래쪽'), '7')
  assert.equal(await sides(other), '[[3,30,3,30],[12,12,12,9],[5,5,7,5]]')
  await ask('delete_node', { ids: [id, other] })
  await settle()
  calm('one side')
})

test('a layer in a component is exposed as a property and set on an instance', async () => {
  const { id: part, refs } = await ask('create_node', { type: 'COMPONENT', name: 'Button', x: 400, y: 0, layoutMode: 'HORIZONTAL', padding: 8, fills: '#1144CC', children: [{ type: 'TEXT', name: 'Label', ref: 'label', characters: 'OK' }] })
  await ask('set_selection', { ids: [refs.label] })
  await settle()
  button('속성 추가', $('panel')).click()
  await pickItem('글자')
  assert.match($('panel').textContent, /컴포넌트 속성으로 노출Label글자/)
  const { id: copy } = await ask('create_instance', { component: part, x: 400, y: 200 })
  await ask('set_selection', { ids: [copy] })
  await settle()
  await type(input('Label'), '저장')
  assert.equal((await ask('get_node', { id: copy, depth: 1 })).children[0].characters, '저장')

  // What is pasted while a layer inside the instance is selected goes beside the instance.
  const inner = (await ask('get_node', { id: copy, depth: 1 })).children[0].id
  await ask('set_selection', { ids: [part] })
  key('KeyC', { metaKey: true })
  await COMMANDS.find(c => c.name === '복사').action()
  await ask('set_selection', { ids: [inner] })
  await COMMANDS.find(c => c.name === '붙여넣기').action()
  assert.equal((await node(state.selection[0])).type, 'INSTANCE')
  assert.notEqual(state.selection[0], copy)
  await ask('set_selection', { ids: [refs.label] })
  await settle()
  button('노출 해제', $('panel')).click()
  await settle()
  assert.equal((await node(refs.label)).componentPropertyReferences, undefined)
  calm('components')
})

test('a layer that can be hidden and replaced has a field for each', async () => {
  const icons = []
  for (const name of ['별', '달']) icons.push((await ask('create_node', { type: 'COMPONENT', name, x: 1700, width: 20, height: 20 })).id)
  const { id: card } = await ask('create_node', { type: 'COMPONENT', name: 'Badge', x: 1700, y: 100, width: 60, height: 40 })
  const { id: icon } = await ask('create_instance', { component: icons[0], parent: card, set: { name: 'Icon' } })
  for (const label of ['인스턴스 교체', '표시 여부']) {
    await ask('set_selection', { ids: [icon] })
    await settle()
    button('속성 추가', $('panel')).click()
    await pickItem(label)
  }
  const { id: copy } = await ask('create_instance', { component: card, x: 1700, y: 200 })
  await ask('set_selection', { ids: [copy] })
  await settle()
  await choose('Icon', icons[1])
  const box = $('panel').querySelectorAll('label').find(one => one.textContent === 'Icon').querySelector('input')
  box.checked = false
  send(box, 'change')
  await settle()
  const inside = (await ask('get_node', { id: copy, depth: 1 })).children[0]
  assert.deepEqual([inside.mainComponent, inside.visible], [icons[1], false])
  await ask('delete_node', { ids: [copy, card, ...icons] })
  await settle()
  calm('two properties of one name')
})

test('an instance picks its variant and what is in its slot by name', async () => {
  const names = ['Card/Small', 'Card/Large'], parts = []
  for (const name of names) parts.push(await ask('create_node', { type: 'COMPONENT', name, x: 1400, width: 90, height: 60, children: [{ type: 'FRAME', name: 'Body', ref: 'body', width: 40, height: 30 }] }))
  for (const { refs } of parts) {
    await ask('set_selection', { ids: [refs.body] })
    await settle()
    button('속성 추가', $('panel')).click()
    await pickItem('슬롯')
    assert.match($('panel').textContent, /컴포넌트 속성으로 노출Body슬롯/)
  }
  await ask('combine_variants', { ids: parts.map(p => p.id) })
  const { id: given } = await ask('create_node', { type: 'FRAME', name: 'Given', x: 1400, y: 400, width: 40, height: 30, children: [{ type: 'TEXT', characters: '내용' }] })
  const { id: copy } = await ask('create_instance', { component: parts[0].id, x: 1400, y: 200 })
  await ask('set_selection', { ids: [copy] })
  await settle()
  const labels = () => $('panel').querySelectorAll('.named').map(one => one.firstChild.textContent)
  assert.deepEqual(labels(), ['Property 1', 'Body'])
  const inside = async () => Array.from((await ask('get_node', { id: copy, depth: 2 })).children[0].children ?? [], c => c.characters)
  await choose('Body', given)
  assert.deepEqual(await inside(), ['내용'])
  await choose('Property 1', 'Large')
  assert.equal((await node(copy)).mainComponent, parts[1].id)
  assert.deepEqual(await inside(), ['내용'])
  await choose('Body', '기본 내용')
  assert.deepEqual(await inside(), [])
  calm('variants and slots')
})

test('points are drawn with the pen, and Escape gives a point back', async () => {
  key('KeyP')
  for (const at of [[500, 400], [560, 400], [560, 450]]) await click(at)
  key('Enter', { key: 'Enter' })
  await settle()
  key('Enter', { key: 'Enter' })
  await settle()
  const id = state.selection[0]
  assert.equal((await node(id)).type, 'VECTOR')
  send(canvas, 'dblclick', { ...point([530, 400]), detail: 2 })
  await settle()
  const before = JSON.stringify((await ask('get_vector', { id })).vertices), steps = state.undo
  await drag([560, 400], [600, 380], false)
  assert.notEqual(JSON.stringify((await ask('get_vector', { id })).vertices), before)
  key('Escape', { key: 'Escape' })
  await settle()
  assert.equal(JSON.stringify((await ask('get_vector', { id })).vertices), before)
  assert.equal(state.undo, steps)
  send(canvas, 'pointerup', point([600, 380]))
  key('Escape', { key: 'Escape' })
  await settle()
  await drag([530, 400], [540, 410])
  assert.equal(state.undo, steps + 1, 'the next thing is a step of its own')
  calm('points')
})

test('every tab can show every kind of layer', async () => {
  const kinds = [{ type: 'SECTION', width: 100, height: 100 }, { type: 'ELLIPSE', width: 40, height: 40 }, { type: 'POLYGON', width: 40, height: 40 }, { type: 'STAR', width: 40, height: 40 }, { type: 'LINE', width: 40, height: 0, strokes: '#000000' }, { type: 'TEXT', characters: '가나다' }, { type: 'FRAME', layoutMode: 'GRID', children: [{ type: 'RECTANGLE', width: 10, height: 10 }] }]
  const ids = []
  for (const set of kinds) ids.push((await ask('create_node', set)).id)
  const { nodes } = await ask('query_nodes', { limit: 100 })
  for (const tab of ['design', 'prototype', 'inspect']) {
    page.querySelectorAll('#tabs button').find(b => b.dataset.tab === tab).click()
    for (const one of [[], ids.slice(1, 3), ...nodes.map(n => [n.id])]) {
      await ask('set_selection', { ids: one })
      await wait(45)
      await ask('state')
      assert.ok($('panel').textContent.length > 10, tab)
      calm(tab + ' of ' + one)
    }
  }
  page.querySelectorAll('#tabs button')[0].click()
})

test('every command does its work or says in Korean why not', async () => {
  const text = (await ask('query_nodes', { type: 'TEXT', name: '가나다' })).nodes[0].id, others = (await ask('query_nodes', { type: 'ELLIPSE' })).nodes[0].id
  const left = new Set(['새 문서', '탭 닫기', '열기…', '실행 취소', '다시 실행', '프로토타입 재생'])
  for (const ids of [[], [text], [text, others]]) for (const one of COMMANDS) {
    if (left.has(one.name)) continue
    await ask('set_selection', { ids })
    if (!one.when()) continue
    const steps = state.undo
    await one.action()
    await queue(() => {})
    await wait(12)
    for (const box of page.querySelectorAll('dialog')) box.close()
    page.activeElement.blur()
    while (state.undo > steps) await ask('undo')
    calm(one.name)
  }
})

test('a prototype is played, and screens drawn at once do not pile up', async () => {
  const [a, b] = [await ask('create_node', { type: 'FRAME', name: 'A', x: 2000, y: 0, width: 200, height: 200, fills: '#FFFFFF' }), await ask('create_node', { type: 'FRAME', name: 'B', x: 2300, y: 0, width: 200, height: 200, fills: '#DDDDDD' })]
  await ask('update_node', { id: a.id, set: { reactions: [{ trigger: 'ON_CLICK', target: b.id, navigation: 'NAVIGATE', transition: 'INSTANT_TRANSITION' }] } })
  await ask('set_selection', { ids: [a.id] })
  const { openPlayer } = await load('player')
  await openPlayer(a.id)
  const box = page.querySelector('.player'), stage = box.querySelector('.stage')
  assert.equal(box.querySelector('header').querySelector('span').textContent, 'A')
  for (let i = 0; i < 3; i++) send(globalThis.view, 'resize')
  button('처음부터', box).click()
  for (const kind of ['pointerdown', 'pointerup']) send(stage, kind, { clientX: 50, clientY: 50, pointerId: 1 })
  await until(() => box.querySelector('header').querySelector('span').textContent === 'B', 'the click leads to B')
  await wait(50)
  assert.equal(stage.children.length, 1)
  box.close()
  calm('playing')
})

test('after a crash the engine starts again with the last copy', async () => {
  const { file, keepNow } = await load('files')
  await keepNow()
  assert.equal(file.kept, state.version)
  const { layerCount } = (await ask('get_document')).pages[0]
  assert.ok(layerCount > 5)
  w.workers.last.onerror({ message: 'unreachable' })
  await until(() => w.said.some(text => /다시 시작했습니다/.test(text)), 'the window says so')
  assert.equal((await ask('get_document')).pages[0].layerCount, layerCount)
  w.errors.length = w.said.length = 0
  await ask('create_node', { type: 'RECTANGLE', width: 10, height: 10 })
  await settle()
  calm('after the crash')
})

test.after(() => setTimeout(() => process.exit(process.exitCode ?? 0), 50))
