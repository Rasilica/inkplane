// The timeline under the canvas: what moves in a frame, moment by moment.
import { ask, latest, onState, state } from './link.js'
import { $, attempt, debounce, dialog, h, iconButton, menu, t } from './dom.js'
import { colorChip } from './color.js'
import { run } from './edits.js'
import { check, numberField, row, selectField, textField } from './fields.js'
import { EASINGS, named } from './moves.js'
import { queue } from './pointer.js'

const FIELDS = { x: '가로 이동', y: '세로 이동', rotation: '회전', scaleX: '가로 배율', scaleY: '세로 배율', width: '너비', height: '높이', opacity: '불투명도', cornerRadius: '모서리 반경', strokeWeight: '선 두께', trimStart: '선 시작점', trimEnd: '선 끝점', path: '벡터 모양' }
const LISTS = { fills: '채우기', strokes: '테두리', effects: '효과' }
const PARTS = { color: '색상', opacity: '불투명도', radius: '흐림', spread: '퍼짐', offsetX: '가로 위치', offsetY: '세로 위치' }
const PRESETS = [['FADE_IN', '서서히 나타나기'], ['FADE_OUT', '서서히 사라지기'], ['MOVE_IN', '밀려 들어오기'], ['MOVE_OUT', '밀려 나가기'], ['SCALE_IN', '커지며 나타나기'], ['SCALE_OUT', '작아지며 사라지기'], ['SPIN', '돌기'], ['PULSE', '커졌다 작아지기'], ['SHAKE', '흔들리기'], ['BOUNCE', '튀어 오르기'], ['BLINK', '깜박이기'], ['DRAW', '선 그리기']]
const SIDES = [['LEFT', '왼쪽'], ['RIGHT', '오른쪽'], ['TOP', '위쪽'], ['BOTTOM', '아래쪽']]
const REPEATS = new Set(['SPIN', 'PULSE', 'SHAKE', 'BOUNCE', 'BLINK'])
/** Width of the names, seconds between two marks of the ruler, and pixels of a second at least and at most. */
const NAMES = 220, MARKS = [.1, .2, .5, 1, 2, 5, 10, 30, 60, 300, 600], NEAR = 8, FAR = 800
const OPENS = new Set(['switch_tab', 'open', 'open_design', 'open_svg', 'open_drawing', 'blank', 'share_load'])

let isOn = false, records = false, reel = null, frame = null, time = 0, px = 160, chosen = null, playing = 0, turn = 0
let box, scroll, head, clock

const tidy = seconds => Math.round(seconds * 100) / 100
/** Shares are shown in percent. */
const isShare = field => /opacity$|^trim|^scale/.test(field)

export function fieldName(field) {
  const [list, index, part] = field.split('/')
  return part ? `${t(LISTS[list])} ${Number(index) + 1} ${t(PARTS[part])}` : t(FIELDS[field] ?? field)
}

// ── The moment ───────────────────────────────────────────────────────────

const send = latest(() => ask('motion_show', { id: isOn ? frame : null, time, record: records && !playing }))

function seek(next) {
  time = Math.min(reel?.duration ?? 0, Math.max(0, next))
  head.style.left = NAMES + time * px + 'px'
  scroll.querySelector('.ruler')?.setAttribute('aria-valuenow', String(tidy(time)))
  if (document.activeElement !== clock) clock.value = tidy(time) + 's'
  send()
}

function stop() {
  if (!playing) return
  cancelAnimationFrame(playing)
  playing = 0
  send()
  drawBar()
}

function play() {
  if (playing) { stop(); return }
  if (!reel?.layers.length) return
  const from = performance.now() - (time > reel.duration - .01 ? 0 : time) * 1000
  const step = () => {
    let now = (performance.now() - from) / 1000
    if (now >= reel.duration && !reel.loop) { seek(reel.duration); stop(); return }
    playing = requestAnimationFrame(step)
    seek(now % reel.duration)
  }
  playing = requestAnimationFrame(step)
  drawBar()
}

// ── Keyframes ────────────────────────────────────────────────────────────

const trackOf = ({ id, field }) => reel?.layers.find(l => l.id === id)?.tracks[field] ?? []
const chosenKey = () => chosen && trackOf(chosen).find(k => k.time === chosen.time)

/** Change a keyframe. Of two at one moment the changed one stays. */
function store(id, field, key, more) {
  chosen = { id, field, time: more.time ?? key.time }
  // Earlier edits in the queue may not be on screen yet.
  return queue(async () => {
    const track = (await ask('get_node', { id })).motion?.[field] ?? []
    // get_motion shows seconds to four decimal places, get_node keeps the source precision.
    const before = track.find(k => Math.round(k.time * 1e4) / 1e4 === key.time)
    if (!before) return
    const next = { ...before, ...more }, moved = next.time !== before.time
    const rest = moved ? track.filter(k => k !== before && k.time !== next.time) : []
    await ask('set_keyframes', { id, field, keyframes: [...rest, next], replace: moved })
  })
}

function setKey(more) {
  if (chosen) store(chosen.id, chosen.field, chosen, more)
}

function dropKey() {
  const { id, field, time } = chosen
  chosen = null
  run('remove_keyframes', { id, field, times: [time] })
}

const addKey = (id, field, at = time) => { chosen = { id, field, time: tidy(at) }; return run('set_keyframes', { id, field, keyframes: [{ time: tidy(at) }] }) }

/** Follow the pointer from where it went down. `move` gets seconds, `end` too, or null for a press alone. */
function pull(el, event, move, end) {
  if (event.button) return
  event.preventDefault()
  event.stopPropagation()
  const from = event.clientX
  let by = null
  el.setPointerCapture(event.pointerId)
  el.onpointermove = next => { if (by !== null || Math.abs(next.clientX - from) > 2) move(by = (next.clientX - from) / px) }
  el.onpointerup = el.onpointercancel = last => { el.onpointermove = el.onpointerup = el.onpointercancel = null; end(last.type === 'pointerup' ? by : null) }
}

function keyMark(id, field, key) {
  const isChosen = chosen?.id === id && chosen.field === field && chosen.time === key.time
  const el = h('button.key', { type: 'button', className: key.easing === 'HOLD' ? 'key hold' : 'key', 'aria-label': `${fieldName(field)} ${key.time}s`, title: `${key.time}s`, 'aria-pressed': String(isChosen), 'data-key': isChosen ? 'chosen' : undefined, style: { left: key.time * px + 'px' } })
  const at = by => Math.max(0, tidy(key.time + by))
  el.onpointerdown = event => pull(el, event, by => { el.style.left = at(by) * px + 'px' }, by => {
    if (by) { store(id, field, key, { time: at(by) }); return }
    pick()
  })
  const pick = () => { chosen = { id, field, time: key.time }; stop(); seek(key.time); draw() }
  // A key press on the button.
  el.onclick = event => { if (!event.detail) pick() }
  return el
}

/** All keyframes of a layer as one bar that can be moved. */
function span({ id, tracks }) {
  const times = Object.values(tracks).flat().map(k => k.time), start = Math.min(...times), end = Math.max(...times)
  const el = h('i.span', { style: { left: start * px + 'px', width: Math.max(6, (end - start) * px) + 'px' }, title: t('끌어서 이 레이어의 움직임 전체를 옮깁니다.') })
  const at = by => Math.max(-start, tidy(by))
  el.onpointerdown = event => pull(el, event, by => { el.style.left = (start + at(by)) * px + 'px' }, by => {
    if (by) run('apply_transaction', { label: 'move keyframes', commands: Object.entries(tracks).map(([field, keys]) => ({ name: 'set_keyframes', args: { id, field, replace: true, keyframes: keys.map(k => ({ ...k, time: tidy(k.time + at(by)) })) } })) })
    else queue(() => ask('set_selection', { ids: [id] }))
  })
  return el
}

// ── Drawing ──────────────────────────────────────────────────────────────

const lane = (...content) => h('div.lane', { style: { width: (reel.duration + 1) * px + 'px' } }, h('i.over', { style: { left: reel.duration * px + 'px' } }), ...content)

function ruler() {
  const apart = MARKS.find(m => m * px >= 56 && reel.duration / m <= 400) ?? 600, all = Array.from({ length: Math.floor(reel.duration / apart + 1e-6) + 1 }, (_, i) => tidy(i * apart))
  const el = h('div.lane.ruler', { role: 'slider', tabIndex: 0, 'aria-label': t('재생 위치'), 'aria-valuemin': 0, 'aria-valuemax': reel.duration, 'aria-valuenow': tidy(time), style: { width: (reel.duration + 1) * px + 'px' }, 'data-key': 'ruler' }, all.map(at => h('span', { style: { left: at * px + 'px' } }, at + 's')))
  el.onpointerdown = event => {
    const from = (event.clientX - el.getBoundingClientRect().left) / px
    stop()
    seek(tidy(from))
    pull(el, event, by => seek(tidy(from + by)), () => {})
    el.focus()
  }
  return el
}

function rows() {
  return reel.layers.flatMap(layer => [
    h('div.line.owner', { 'aria-current': String(state.selection.includes(layer.id)) }, h('div.name', h('button', { type: 'button', onclick: () => queue(() => ask('set_selection', { ids: [layer.id] })) }, h('span', layer.name)), iconButton('trash-2', t('{0} 움직임 지우기', layer.name), () => run('remove_keyframes', { id: layer.id }))), lane(span(layer))),
    ...Object.entries(layer.tracks).map(([field, keys]) => {
      const name = fieldName(field), el = lane(keys.map(key => keyMark(layer.id, field, key)))
      el.ondblclick = event => { if (event.target === el) addKey(layer.id, field, (event.clientX - el.getBoundingClientRect().left) / px) }
      return h('div.line', h('div.name', h('span', name), iconButton('diamond-plus', t('{0}: 재생 위치에 키프레임 추가', name), () => addKey(layer.id, field)), iconButton('minus', t('{0} 움직임 지우기', name), () => run('remove_keyframes', { id: layer.id, field }))), el)
    }),
  ])
}

function valueField(key) {
  const label = t('값'), { field } = chosen
  if (typeof key.value === 'number') {
    const by = isShare(field) ? 100 : 1
    return numberField({ label, mark: label, key: 'key-value', value: key.value * by, suffix: by > 1 ? '%' : field === 'rotation' ? '°' : '', set: v => setKey({ value: v / by }) })
  }
  return key.value.startsWith('#') ? colorChip(key.value, label, value => setKey({ value })) : textField({ label, key: 'key-value', value: key.value, set: value => setKey({ value }) })
}

/** What the chosen keyframe is and how the value gets there. */
function tune() {
  const key = chosenKey()
  if (!key) return h('p.hint', !frame ? t('프레임 안의 레이어를 선택하면 움직임을 만들 수 있습니다.') : reel.layers.length ? t('키프레임을 누르면 값을 바꿀 수 있습니다. 줄을 두 번 누르면 그 자리에 추가됩니다.') : t('레이어를 선택하고 움직임을 추가하세요. 녹화를 켜면 캔버스에서 바꾼 모습이 재생 위치의 키프레임이 됩니다.'))
  const own = key.easing ?? 'INOUT_CUBIC', isCurve = Array.isArray(own), isSpring = !isCurve && typeof own === 'object'
  return row(h('b', fieldName(chosen.field)),
    numberField({ label: t('시각'), mark: 'timer', key: 'key-time', value: key.time, min: 0, max: 3600, step: .1, suffix: 's', set: time => setKey({ time: tidy(time) }) }),
    valueField(key),
    selectField({ label: t('속도 변화'), key: 'key-easing', value: isCurve ? 'CURVE' : isSpring ? 'SPRING' : own, options: named([...EASINGS, ['HOLD', '멈춰 있다가 바뀌기'], ['CURVE', '곡선 직접 정하기'], ['SPRING', '스프링 직접 정하기']]), set: easing => setKey({ easing: easing === 'CURVE' ? [.5, 0, .5, 1] : easing === 'SPRING' ? springOf(.4) : easing }) }),
    isCurve && textField({ label: t('곡선 조절점'), key: 'key-curve', value: own.join(', '), set: text => setKey({ easing: text.split(',').map(Number) }) }),
    isSpring && numberField({ label: t('튕기는 정도'), mark: 'activity', key: 'key-bounce', value: Math.round(bounceOf(own) * 100), min: 0, max: 99, suffix: '%', set: share => setKey({ easing: springOf(share / 100) }) }),
    iconButton('trash-2', t('키프레임 지우기'), dropKey))
}

/** A spring as it is described by how much it goes past its place, from 0 to 1. */
const springOf = bounce => ({ stiffness: 100, damping: tidy(20 * (1 - bounce)), mass: 1 })
const bounceOf = ({ stiffness, damping, mass }) => Math.max(0, 1 - damping / (2 * Math.sqrt(stiffness * mass)))

function drawBar() {
  const id = frame, off = !id, { duration, loop, autoplay } = reel ?? {}
  const set = more => queue(async () => {
    const { timeline } = await ask('get_node', { id })
    await ask('update_node', { id, set: { timeline: { duration, loop, autoplay, ...timeline, ...more } } })
  })
  const field = numberField({ label: t('재생 위치'), mark: 'timer', key: 'time', value: tidy(time), min: 0, max: 3600, step: .1, suffix: 's', disabled: off, set: v => { stop(); seek(v) } })
  clock = field.querySelector('input')
  box.firstChild.replaceChildren(
    iconButton(playing ? 'pause' : 'play', playing ? t('움직임 멈추기') : t('움직임 재생'), play, { disabled: off || !reel.layers.length }),
    iconButton('skip-back', t('처음으로 가기'), () => { stop(); seek(0) }, { disabled: off }), field,
    h('button.record', { type: 'button', 'aria-pressed': String(records), disabled: off, title: t('캔버스에서 바꾼 모습을 재생 위치의 키프레임으로 남깁니다.'), onclick: () => { records = !records; stop(); send(); drawBar() } }, h('i'), t('녹화')),
    h('button', { type: 'button', disabled: off || !state.selection.length, 'aria-haspopup': 'menu', onclick: event => attempt(() => fieldMenu(event.currentTarget)) }, t('속성 추가')),
    h('button', { type: 'button', disabled: off || !state.selection.length, onclick: openPresets }, t('움직임 추가…')),
    h('span.grow'),
    ...(off ? [] : [numberField({ label: t('전체 길이'), mark: 'ruler', key: 'duration', value: reel.duration, min: .05, max: 3600, step: .1, suffix: 's', set: duration => set({ duration }) }),
      check(t('반복 재생'), reel.loop, loop => set({ loop })), check(t('저절로 시작'), reel.autoplay, autoplay => set({ autoplay }))]),
    iconButton('zoom-out', t('타임라인 축소'), () => zoom(px / 1.5)), iconButton('zoom-in', t('타임라인 확대'), () => zoom(px * 1.5)), iconButton('x', t('타임라인 닫기'), toggleTimeline))
  box.classList.toggle('recording', records)
}

function zoom(next) { px = Math.min(FAR, Math.max(NEAR, next)); draw() }

function draw() {
  const focus = box.contains(document.activeElement) && document.activeElement.dataset.key
  drawBar()
  head = h('i.head', { hidden: !frame, style: { left: NAMES + time * px + 'px' } })
  scroll.replaceChildren(...(frame ? [h('div.line.top', h('div.name', reel.name), ruler()), ...rows(), head] : []))
  box.lastChild.replaceChildren(tune())
  if (focus) box.querySelector(`[data-key="${focus}"]`)?.focus({ preventScroll: true })
}

/** Read what moves in the frame of the selected layer, or in the one shown before. */
async function read() {
  const mine = ++turn
  let next = null
  for (const id of [state.selection[0], frame]) if (id && !next) next = await ask('get_motion', { id }).catch(() => null)
  if (next) next.name = (await ask('get_node', { id: next.frame })).name
  if (mine !== turn || !isOn) return
  const isOther = next?.frame !== (frame ?? undefined)
  reel = next
  if (isOther) { frame = next?.frame ?? null; chosen = null; time = 0; stop() }
  if (!chosenKey()) chosen = null
  time = Math.min(time, reel?.duration ?? 0)
  draw()
  if (isOther) send()
}
const later = debounce(() => attempt(read), 30)

// ── Adding ───────────────────────────────────────────────────────────────

/** Everything of a layer that can move. */
function fieldsOf(node) {
  const lists = Object.keys(LISTS).flatMap(list => (node[list] ?? []).flatMap((one, i) => (list !== 'effects' ? [...(one.type === 'SOLID' ? ['color'] : []), 'opacity'] : /SHADOW/.test(one.type) ? ['color', 'offsetX', 'offsetY', 'radius', 'spread'] : ['radius']).map(part => `${list}/${i}/${part}`)))
  return ['x', 'y', 'rotation', 'scaleX', 'scaleY', 'width', 'height', 'opacity', ...(/^(RECTANGLE|FRAME|COMPONENT|INSTANCE)$/.test(node.type) ? ['cornerRadius'] : []), ...(node.strokes?.length ? ['strokeWeight', 'trimStart', 'trimEnd'] : []), ...(node.type === 'VECTOR' ? ['path'] : []), ...lists]
}

async function fieldMenu(el) {
  const [id] = state.selection, moved = reel.layers.find(l => l.id === id)?.tracks ?? {}
  menu(el, fieldsOf(await ask('get_node', { id })).filter(f => !moved[f]).map(field => [fieldName(field), () => addKey(id, field)]))
}

function openPresets() {
  const ids = [...state.selection]
  let wish = { preset: 'FADE_IN', start: tidy(time), duration: .5, stagger: 0, side: 'BOTTOM', distance: 40, times: 1, easing: 'OUT_CUBIC' }
  const set = more => { wish = { ...wish, ...more }; fill() }, seconds = (label, key) => numberField({ label, mark: label, key, value: wish[key], min: key === 'duration' ? .05 : 0, max: 3600, step: .1, suffix: 's', set: v => set({ [key]: v }) })
  const body = h('div.animate'), apply = async () => { const { side, distance, times, ...rest } = wish; if (await attempt(() => run('animate', { ids, ...rest, ...(/^MOVE/.test(wish.preset) ? { side, distance } : {}), ...(REPEATS.has(wish.preset) ? { times } : {}) }))) shown.close() }
  const fill = () => body.replaceChildren(
    selectField({ label: t('움직임'), key: 'preset', value: wish.preset, options: named(PRESETS), set: preset => set({ preset }) }),
    row(seconds(t('시작'), 'start'), seconds(t('길이'), 'duration')),
    /^MOVE/.test(wish.preset) && row(selectField({ label: t('방향'), key: 'side', value: wish.side, options: named(SIDES), set: side => set({ side }) }), numberField({ label: t('거리'), mark: t('거리'), key: 'distance', value: wish.distance, min: 0, max: 10000, set: distance => set({ distance }) })),
    REPEATS.has(wish.preset) && numberField({ label: t('횟수'), mark: t('횟수'), key: 'times', value: wish.times, min: 1, max: 100, set: times => set({ times: Math.round(times) }) }),
    selectField({ label: t('속도 변화'), key: 'easing', value: wish.easing, options: named(EASINGS), set: easing => set({ easing }) }),
    ids.length > 1 && seconds(t('레이어 간격'), 'stagger'),
    h('button.primary', { type: 'button', onclick: apply }, t('움직임 추가')))
  const shown = dialog(t('움직임 추가'), body)
  fill()
}

// ── Keys and start ───────────────────────────────────────────────────────

function pressed(event) {
  if (event.metaKey || event.ctrlKey || event.target.closest('input, textarea, select')) return
  const { key } = event, by = { ArrowLeft: -.1, ArrowRight: .1 }[key] * (event.shiftKey ? 10 : 1), isKey = event.target.closest('.key')
  if ((key === 'Delete' || key === 'Backspace') && chosen) dropKey()
  else if (by && isKey && chosen) setKey({ time: Math.max(0, tidy(chosen.time + by)) })
  else if (by) { stop(); seek(tidy(time + by)) }
  else if (key === ' ' && !event.target.closest('button')) play()
  else return
  event.preventDefault()
  event.stopPropagation()
}

export function toggleTimeline() {
  isOn = !isOn
  box.hidden = !isOn
  stop()
  frame = reel = chosen = null
  records = false
  send()
  if (isOn) { draw(); later() }
}

export function startTimeline() {
  box = $('timeline')
  box.setAttribute('aria-label', t('타임라인'))
  scroll = h('div.moments')
  box.append(h('header'), scroll, h('footer'))
  box.addEventListener('keydown', pressed)
  onState((now, before, cause) => {
    if (!isOn) return
    // The numbers of another document's layers mean nothing here.
    if (OPENS.has(cause) || now.page !== before.page) { frame = null; later() }
    else if (now.version !== before.version || now.selection.join() !== before.selection.join()) later()
  })
}
