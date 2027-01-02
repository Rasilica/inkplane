// The timeline: keyframes made, moved and recorded, the moment on the canvas, and frames that move in the player.
import assert from 'node:assert/strict'
import { test } from 'node:test'
import { load } from './modules.mjs'
import { openWindow, send, wait } from './page.mjs'
import { handsOf } from './hands.mjs'

const w = await openWindow({}), { $, ask, page, state } = w
const { settle, drag, button, type, choose, pickItem, calm } = await handsOf(w)
const { fit } = await load('view'), { COMMANDS } = await load('keys')
const line = $('timeline'), foot = () => line.querySelector('footer')
const field = (label, within = line) => within.querySelectorAll('input').find(i => i.getAttribute('aria-label') === label)
const keys = () => line.querySelectorAll('.key'), press = (el, key, more = {}) => send(el, 'keydown', { key, ...more })
const pull = async (el, by) => {
  send(el, 'pointerdown', { clientX: 100, pointerId: 1 })
  for (const x of [100 + by / 2, 100 + by]) send(el, 'pointermove', { clientX: x, pointerId: 1 })
  send(el, 'pointerup', { clientX: 100 + by, pointerId: 1 })
  await calmDown()
}
const calmDown = async () => { await settle(); await wait(60); await settle() }
const tracks = async id => structuredClone((await ask('get_motion', { id })).layers.find(l => l.id === id)?.tracks)
const seen = async id => structuredClone((await ask('boxes', { ids: [id] }))[0].matrix).slice(4)

const { id: frame, refs: { box } } = await ask('create_node', { type: 'FRAME', name: 'Screen', x: 0, y: 0, width: 400, height: 300, fills: '#FFFFFF', children: [{ type: 'RECTANGLE', name: 'Box', ref: 'box', x: 20, y: 20, width: 60, height: 60, fills: '#FF0000' }] })
fit([0, 0, 400, 300])

test('the timeline follows the selected layer and adds a movement', async () => {
  COMMANDS.find(c => c.name === '타임라인 열기·닫기').action()
  await calmDown()
  assert.ok(!line.hidden && foot().textContent.includes('프레임 안의 레이어를 선택'))
  await ask('set_selection', { ids: [box] })
  await calmDown()
  button('움직임 추가…', line).click()
  const dialog = page.querySelector('dialog')
  await choose('움직임', '밀려 들어오기', dialog)
  await choose('방향', '왼쪽', dialog)
  button('움직임 추가', dialog).click()
  await calmDown()
  assert.deepEqual(await tracks(box), { x: [{ time: 0, value: -40, easing: 'LINEAR' }, { time: .5, value: 0, easing: 'OUT_CUBIC' }], opacity: [{ time: 0, value: 0, easing: 'LINEAR' }, { time: .5, value: 1, easing: 'OUT_CUBIC' }] })
  assert.equal(keys().length, 4)
  // The canvas shows the first moment, and the document stays where it was.
  assert.deepEqual(await seen(box), [-20, 20])
  assert.equal((await ask('get_node', { id: box })).x, 20)
  calm('adding')
})

test('keyframes are chosen, moved, changed and deleted', async () => {
  const at = time => button(`가로 이동 ${time}s`, line)
  await pull(at(.5), 80)
  assert.deepEqual((await tracks(box)).x.map(k => k.time), [0, 1])
  assert.equal(at(1).getAttribute('aria-pressed'), 'true')
  await type(field('값', foot()), '30')
  await choose('속도 변화', '일정하게', foot())
  assert.deepEqual((await tracks(box)).x[1], { time: 1, value: 30, easing: 'LINEAR' })
  await choose('속도 변화', '곡선 직접 정하기', foot())
  assert.deepEqual((await tracks(box)).x[1].easing, [.5, 0, .5, 1])
  await choose('속도 변화', '스프링 직접 정하기', foot())
  await type(field('튕기는 정도', foot()), '25')
  assert.deepEqual((await tracks(box)).x[1].easing, { stiffness: 100, damping: 15, mass: 1 })
  await choose('속도 변화', '일정하게', foot())
  // The arrows move a keyframe, and Delete takes only it, not the layer.
  at(1).focus()
  press(at(1), 'ArrowRight')
  await calmDown()
  assert.equal((await tracks(box)).x[1].time, 1.1)
  press(at(1.1), 'Delete')
  await calmDown()
  assert.deepEqual((await tracks(box)).x, [{ time: 0, value: -40, easing: 'LINEAR' }])
  assert.ok(await ask('get_node', { id: box }))
  await ask('undo')
  await ask('undo')
  await calmDown()
  assert.equal((await tracks(box)).x[1].time, 1)
  calm('changing')
})

test('the playhead shows a moment, and an edit there is recorded', async () => {
  await type(field('재생 위치'), '1')
  await calmDown()
  assert.deepEqual(await seen(box), [50, 20])
  button('녹화', line).click()
  await calmDown()
  await drag([70, 40], [70, 100], true, { metaKey: true, ctrlKey: true })
  await calmDown()
  assert.deepEqual((await tracks(box)).y, [{ time: 0, value: 0 }, { time: 1, value: 60 }])
  assert.deepEqual(await seen(box), [50, 80])
  assert.equal((await ask('get_node', { id: box })).y, 20)
  button('녹화', line).click()
  await calmDown()
  // A new field begins with what the layer has.
  button('속성 추가', line).click()
  await wait(60)
  await pickItem('채우기 1 색상')
  await calmDown()
  assert.deepEqual((await tracks(box))['fills/0/color'], [{ time: 1, value: '#FF0000' }])
  calm('recording')
})

test('it plays to the end, and closing it shows the layers as they are', async () => {
  await type(field('전체 길이'), '0.2')
  await calmDown()
  const loops = line.querySelectorAll('input').find(i => i.parentNode.textContent === '반복 재생')
  loops.checked = false
  send(loops, 'change')
  await calmDown()
  assert.deepEqual(structuredClone((await ask('get_node', { id: frame })).timeline), { duration: .2, loop: false, autoplay: true })
  await type(field('재생 위치'), '0')
  button('움직임 재생', line).click()
  await wait(500)
  assert.equal(field('재생 위치').value, '0.2s')
  assert.ok(button('움직임 재생', line), 'it stopped')
  button('타임라인 닫기', line).click()
  await calmDown()
  assert.ok(line.hidden)
  assert.deepEqual(await seen(box), [20, 20])
  calm('playing')
})

test('the player draws a frame that moves until it ends', async () => {
  const { openPlayer } = await load('player')
  await openPlayer(frame)
  const player = page.querySelector('dialog.player')
  assert.equal(player.querySelectorAll('canvas.layer').length, 1)
  assert.ok(button('애니메이션 멈추기', player))
  button('애니메이션 멈추기', player).click()
  assert.ok(button('애니메이션 재생', player))
  button('애니메이션 재생', player).click()
  await wait(300)
  assert.equal(player.querySelectorAll('canvas.layer').length, 1)
  player.close()
  calm('the player')
})

// Two controls can change before the next refresh of the timeline.
async function openMovement(t, end = 1) {
  const { id, refs: { item } } = await ask('create_node', { type: 'FRAME', width: 400, height: 300, timeline: { duration: 2, loop: true, autoplay: true },
    children: [{ ref: 'item', type: 'RECTANGLE', x: 20, y: 20, width: 60, height: 60, motion: { x: [{ time: 0, value: -80 }, { time: end, value: 0, easing: 'LINEAR' }] } }] })
  await ask('set_selection', { ids: [item] })
  if (line.hidden) COMMANDS.find(c => c.name === '타임라인 열기·닫기').action()
  await calmDown()
  t.after(async () => { button('타임라인 닫기', line).click(); await calmDown() })
  return { id, item }
}

const enter = (input, value) => { input.value = value; press(input, 'Enter') }

test('rapid timeline settings keep the duration and both playback switches', async t => {
  const { id } = await openMovement(t)
  enter(field('전체 길이'), '1')
  for (const input of line.querySelectorAll('input').filter(i => i.type === 'checkbox')) {
    input.checked = false
    send(input, 'change')
  }
  await calmDown()
  assert.deepEqual(structuredClone((await ask('get_node', { id })).timeline), { duration: 1, loop: false, autoplay: false })
})

test('rapid timeline shortening moves the canvas to the new end too', async t => {
  const { item } = await openMovement(t)
  await type(field('재생 위치'), '1')
  assert.deepEqual(await seen(item), [20, 20])
  await type(field('전체 길이'), '0.25')
  await calmDown()
  assert.equal(field('재생 위치').value, '0.25s')
  assert.deepEqual(await seen(item), [-40, 20])
  assert.equal((await ask('get_node', { id: item })).x, 20)
})

test('rapid timeline edits preserve both keyframe value and easing', async t => {
  const { item } = await openMovement(t)
  await pull(button('가로 이동 1s', line), 0)
  enter(field('값', foot()), '30')
  await choose('속도 변화', '천천히 끝내기', foot())
  await calmDown()
  assert.deepEqual((await tracks(item)).x[1], { time: 1, value: 30, easing: 'OUT_CUBIC' })
})

test('a displayed fractional key still edits the original frame', async t => {
  const { item } = await openMovement(t, 1 / 3)
  await pull(button('가로 이동 0.3333s', line), 0)
  await type(field('값', foot()), '30')
  await calmDown()
  assert.deepEqual((await tracks(item)).x.map(k => [k.time, k.value]), [[0, -80], [0.3333, 30]])
})

test('rapid timeline arrow presses each advance the same selected key', async t => {
  const { item } = await openMovement(t)
  await pull(button('가로 이동 1s', line), 0)
  const chosen = button('가로 이동 1s', line)
  press(chosen, 'ArrowRight')
  press(chosen, 'ArrowRight')
  await calmDown()
  assert.equal((await tracks(item)).x[1].time, 1.2)
})
