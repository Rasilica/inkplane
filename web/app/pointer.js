// Tools of the canvas and what the pointer does with them.
import { ask, latest, state } from './link.js'
import { command, menu, say, t, why } from './dom.js'
import { corners, frameLabels, held, marks, redraw } from './overlay.js'
import { seen, setView, toPage, view, zoomAt } from './view.js'
import { beginText, endText, textDown, textMove, textUp, typing, writeOn } from './text.js'
import { beginPoints, dropPoints, endPoints, penDown, penMove, penUp, pointing, startPen } from './pen.js'

/** Layers a tool draws: what it makes, its key and its icon. */
export const TOOLS = {
  move: { key: 'V', icon: 'mouse-pointer-2', label: '선택' },
  hand: { key: 'H', icon: 'hand', label: '화면 이동' },
  scale: { key: 'K', icon: 'scaling', label: '비율 크기 조절' },
  frame: { key: 'F', icon: 'frame', label: '프레임', set: { type: 'FRAME' } },
  section: { key: '⇧S', icon: 'layout-panel-left', label: '섹션', set: { type: 'SECTION' } },
  rect: { key: 'R', icon: 'square', label: '사각형', set: { type: 'RECTANGLE' } },
  ellipse: { key: 'O', icon: 'circle', label: '원', set: { type: 'ELLIPSE' } },
  line: { key: 'L', icon: 'minus', label: '선', set: { type: 'LINE' } },
  arrow: { key: '⇧L', icon: 'move-up-right', label: '화살표', set: { type: 'ARROW' } },
  polygon: { icon: 'triangle', label: '다각형', set: { type: 'POLYGON' } },
  star: { icon: 'star', label: '별', set: { type: 'STAR' } },
  pen: { key: 'P', icon: 'pen-tool', label: '펜' },
  pencil: { key: '⇧P', icon: 'pencil', label: '연필' },
  sticky: { key: 'S', icon: 'sticky-note', label: '스티키 메모', set: { type: 'STICKY', color: '#FFE8A3' } },
  shape: { icon: 'shapes', label: '글자 도형', set: { type: 'SHAPE', shape: 'ROUNDED_RECTANGLE', color: '#FFFFFF' } },
  connector: { key: 'X', icon: 'workflow', label: '커넥터', style: {} },
  text: { key: 'T', icon: 'type', label: '텍스트', set: { type: 'TEXT', characters: '' } },
}

export let tool = 'move'
let canvas, space = false, press = null, chain = Promise.resolve()
const toolListeners = new Set()
export const onTool = f => toolListeners.add(f)

export function setTool(name) {
  if (typing()) endText()
  if (pointing() && name !== 'pen') endPoints()
  tool = name
  if (name === 'pen') startPen()
  marks.hover = marks.join = null
  setCursor()
  redraw()
  for (const f of toolListeners) f(name)
}

/** Run one thing after the other, so that a move never overtakes the click before it. */
export function queue(work) {
  chain = chain.then(work).catch(error => { console.warn(error); say(why(error), true) })
  return chain
}

const at = event => {
  const box = canvas.getBoundingClientRect()
  return [event.clientX - box.left, event.clientY - box.top]
}
const keys = event => ({ even: event.shiftKey, centered: event.altKey, free: command(event) })

function setCursor(name) {
  canvas.style.cursor = name ?? (space || tool === 'hand' ? 'grab' : tool === 'move' || tool === 'scale' ? 'default' : tool === 'text' ? 'text' : 'crosshair')
}

// ── Handles ──────────────────────────────────────────────────────────────

/**
 * Other things to grab: `f(point)` returns { cursor, move(point), end(point, keep) } or null. When
 * `move` returns { kind, extra }, such a drag of the engine goes on from there.
 */
export const grips = []

const near = (a, b, r) => Math.hypot(a[0] - b[0], a[1] - b[1]) <= r

/** Which part of the selection is under a point: { kind, hold, cursor }. */
export function grip(point) {
  const box = held()
  if (!box || box.locked || box.inside || typing() || pointing()) return null
  if (box.ends) {
    const end = box.ends.findIndex(p => near(point, p, 9))
    return end < 0 ? null : { kind: 'END', hold: [end ? 1 : -1, 0], cursor: 'crosshair' }
  }
  const p = box.points, sides = [[-1, -1], [1, -1], [1, 1], [-1, 1]]
  const middle = [(p[0][0] + p[2][0]) / 2, (p[0][1] + p[2][1]) / 2]
  const angle = ([x, y]) => Math.round(Math.atan2(y, x) / Math.PI * 4 + 8) % 4
  const arrow = way => ['ew-resize', 'nwse-resize', 'ns-resize', 'nesw-resize'][angle(way)]
  const kind = tool === 'scale' ? 'SCALE' : 'RESIZE'
  if (box.size?.[1] === 0) {
    for (const i of [0, 1]) if (near(point, p[i], 8)) return { kind: 'RESIZE', hold: [i ? 1 : -1, 0], cursor: 'crosshair' }
    return null
  }
  for (let i = 0; i < 4; i++) if (near(point, p[i], 7)) return { kind, hold: sides[i], cursor: arrow([p[i][0] - middle[0], p[i][1] - middle[1]].map((v, a) => Math.sign(v) || a)) }
  for (let i = 0; i < 4; i++) {
    const a = p[i], b = p[(i + 1) % 4], length = Math.hypot(b[0] - a[0], b[1] - a[1])
    if (length < 12) continue
    const along = ((point[0] - a[0]) * (b[0] - a[0]) + (point[1] - a[1]) * (b[1] - a[1])) / length
    const away = Math.abs((point[0] - a[0]) * (b[1] - a[1]) - (point[1] - a[1]) * (b[0] - a[0])) / length
    if (along > 7 && along < length - 7 && away < 5) return { kind, hold: [[0, -1], [1, 0], [0, 1], [-1, 0]][i], cursor: arrow([b[1] - a[1], a[0] - b[0]]) }
  }
  for (let i = 0; i < 4; i++) if (near(point, p[i], 20) && !within(point, p)) return { kind: 'ROTATE', cursor: 'url("data:image/svg+xml,%3Csvg xmlns=\'http://www.w3.org/2000/svg\' width=\'20\' height=\'20\' fill=\'none\'%3E%3Cpath d=\'M5 12a5.5 5.5 0 1 1 3 3M5 16v-4h4\' stroke=\'white\' stroke-width=\'4\'/%3E%3Cpath d=\'M5 12a5.5 5.5 0 1 1 3 3M5 16v-4h4\' stroke=\'black\' stroke-width=\'1.6\'/%3E%3C/svg%3E") 10 10, grab' }
  return null
}

function within(point, p) {
  let sign = 0
  for (let i = 0; i < 4; i++) {
    const a = p[i], b = p[(i + 1) % 4], side = Math.sign((b[0] - a[0]) * (point[1] - a[1]) - (b[1] - a[1]) * (point[0] - a[0]))
    if (side && sign && side !== sign) return false
    sign ||= side
  }
  return true
}

const labelAt = ([x, y]) => frameLabels().findLast(({ spot }) => spot && x >= spot[0] && x <= spot[0] + spot[2] && y >= spot[1] && y <= spot[1] + spot[3])

// ── Pointer ──────────────────────────────────────────────────────────────

const pick = (event, more = {}) => ask('pick', { at: toPage(...at(event)), slack: 4 / view.zoom, deep: command(event), ...more })

const hover = latest(async event => {
  const label = labelAt(at(event))
  const found = label ? (await ask('boxes', { ids: [label.id] }))[0] : (await pick(event)).outline
  if (press) return
  marks.hover = found ?? null
  marks.distances = event.altKey && found && !state.selection.includes(found.id) ? bounds(found) : null
  redraw()
})

function bounds({ matrix: [a, b, c, d, e, f], size: [w, h] }) {
  const xs = [e, a * w + e, c * h + e, a * w + c * h + e], ys = [f, b * w + f, d * h + f, b * w + d * h + f]
  return [Math.min(...xs), Math.min(...ys), Math.max(...xs) - Math.min(...xs), Math.max(...ys) - Math.min(...ys)]
}

const dragTo = latest(async (point, hand) => {
  const shown = await ask('drag_to', { at: point, ...hand })
  marks.lines = shown.lines
  marks.target = shown.target ?? null
  marks.join = shown.join ?? null
  marks.label = shown.angle === undefined ? null : Math.round(shown.angle * 10) / 10 + '°'
  redraw()
})

/** The layer that a line begun here would start at. */
const showJoin = latest(async point => {
  const join = await ask('join_at', { at: point, zoom: view.zoom })
  if (press || tool !== 'connector') return
  marks.join = join
  redraw()
})

const firstOf = (list, point) => { for (const f of list) { const found = f(point); if (found) return found } return null }

function down(event) {
  if (event.button === 2) return
  canvas.focus()
  canvas.setPointerCapture(event.pointerId)
  const point = at(event)
  if (space || tool === 'hand' || event.button === 1) {
    press = { mode: 'pan', from: point, x: view.x, y: view.y }
    setCursor('grabbing')
    return
  }
  if (typing()) {
    if (textDown(event, toPage(...point))) { press = { mode: 'text' }; return }
    queue(endText)
  }
  if (tool === 'pen' || tool === 'pencil' || pointing()) {
    if (penDown(event, toPage(...point), tool)) { press = { mode: 'points' }; return }
  }
  const extra = tool === 'move' && !pointing() && firstOf(grips, point)
  if (extra) { press = { mode: 'extra', extra }; return }
  if (tool === 'connector') { press = { mode: 'drag', from: point, kind: 'CONNECT', moved: false, once: true, extra: { set: TOOLS.connector.style } }; return }
  const make = TOOLS[tool].set
  if (make) { press = { mode: 'create', from: point, moved: false }; queue(() => startDrag('CREATE', point, { set: make })); return }
  const part = grip(point)
  if (part) { press = { mode: 'drag', from: point, kind: part.kind, moved: false, extra: { hold: part.hold } }; marks.busy = part.kind === 'ROTATE'; return }
  press = { mode: 'pick', from: point, moved: false }
  const mine = press
  queue(async () => {
    const label = labelAt(point)
    const found = label ? label.id : (await pick(event)).id
    if (press !== mine && !mine.ending) return
    if (!found) {
      if (!event.shiftKey && state.selection.length) await ask('set_selection', { ids: [] })
      mine.mode = 'marquee'
      mine.keep = event.shiftKey ? state.selection : null
      return
    }
    const chosen = state.selection.includes(found)
    if (event.shiftKey) await ask('set_selection', { ids: chosen ? state.selection.filter(id => id !== found) : [...state.selection, found] })
    else if (!chosen) await ask('set_selection', { ids: [found] })
    else mine.only = found
    mine.mode = 'drag'
    mine.kind = 'MOVE'
  })
}

function startDrag(kind, from, extra = {}) {
  return ask('drag', { kind, at: toPage(...from), zoom: view.zoom, view: seen(), guides: view.rulers, grids: view.grids, ...extra })
}

const marquee = latest((area, keep) => ask('marquee', { area, ...(keep ? { add: true, with: keep } : {}) }))

function move(event, point = at(event)) {
  if (!press) {
    if (space || tool === 'hand') return
    if (typing()) { canvas.style.cursor = 'text'; return }
    if (tool === 'pen' || pointing()) { penMove(event, toPage(...point)); return }
    if (tool === 'connector') { showJoin(toPage(...point)); return }
    if (tool !== 'move' && tool !== 'scale') return
    const part = firstOf(grips, point) ?? grip(point)
    setCursor(part?.cursor)
    if (part) { marks.hover = null; redraw() } else hover(event)
    return
  }
  const far = press.from && Math.hypot(point[0] - press.from[0], point[1] - press.from[1])
  if (press.mode === 'pan') { setView({ x: press.x - (point[0] - press.from[0]) / view.zoom, y: press.y - (point[1] - press.from[1]) / view.zoom }); return }
  if (press.mode === 'extra') {
    const drag = press.extra.move(point)
    if (!drag?.kind) return
    press = { mode: 'drag', from: point, kind: drag.kind, moved: false, first: keys(event), extra: drag.extra }
  }
  if (press.mode === 'text') { textMove(toPage(...point)); return }
  if (press.mode === 'points') { penMove(event, toPage(...point)); return }
  // A slow pick can finish after the pointer is up. Keep one pending move for that press.
  const mine = press, hand = keys(event)
  if (far >= 3) mine.first ??= hand
  mine.last = { point, hand }
  if (mine.queued) return
  mine.queued = true
  queue(async () => {
    try { await moveLayer(mine) } finally { mine.queued = false }
  })
}

async function moveLayer(mine) {
  if (press !== mine && !mine.ending) return
  if (mine.mode === 'marquee') {
    const [x, y] = mine.from, [u, v] = mine.last.point
    const area = [Math.min(x, u), Math.min(y, v), Math.abs(u - x), Math.abs(v - y)]
    marks.marquee = area
    redraw()
    marquee([...toPage(area[0], area[1]), area[2] / view.zoom, area[3] / view.zoom], mine.keep)
    return
  }
  if (mine.mode === 'pick' || !mine.first) return
  if (!mine.moved) {
    mine.moved = true
    marks.hover = marks.distances = null
    marks.busy = mine.kind === 'MOVE'
    if (mine.mode === 'drag') {
      const copy = mine.kind === 'MOVE' && mine.first.centered
      await startDrag(copy ? 'COPY' : mine.kind, mine.from, mine.extra)
    }
  }
  if (press === mine || mine.ending) dragTo(toPage(...mine.last.point), mine.last.hand)
}

function up(event) {
  const mine = press
  if (!mine) return
  if (event.type === 'pointerup' && mine.from && mine.mode !== 'pan') {
    const point = at(event), [x, y] = mine.last?.point ?? mine.from
    if (point[0] !== x || point[1] !== y) move(event, point)
  }
  press = null
  if (mine.mode === 'pan') { setCursor(); return }
  if (mine.mode === 'extra') { mine.extra.end(at(event), event.type !== 'pointercancel'); return }
  if (mine.mode === 'text') { textUp(); return }
  if (mine.mode === 'points') { penUp(); return }
  const cancelled = event.type === 'pointercancel'
  mine.ending = !cancelled
  queue(async () => {
    if (mine.mode === 'marquee') { marks.marquee = null; redraw(); await marquee.rest(); return }
    await dragTo.rest()
    if (mine.moved || mine.mode === 'create') await finish(!cancelled, mine)
    else if (!cancelled && mine.only && state.selection.length > 1) await ask('set_selection', { ids: [mine.only] })
  })
}

async function finish(keep, mine) {
  Object.assign(marks, { lines: [], target: null, join: null, busy: false, label: null })
  const writes = mine.mode === 'create' && /^(text|sticky|shape)$/.test(tool) && tool
  const done = await ask('drag_end', { keep, open: !!writes })
  redraw()
  if (mine.mode !== 'create' && !mine.once || !keep) return
  setTool('move')
  if (writes) await (writes === 'text' ? beginText : writeOn)(done.id, { fresh: true })
}

async function enter(event) {
  if (tool !== 'move' || typing()) return
  if (pointing()) return
  const label = labelAt(at(event))
  if (label) { canvas.dispatchEvent(new CustomEvent('rename', { detail: label.id })); return }
  const { id, outline } = await pick(event, { enter: true })
  if (!id) return
  if (outline.board && !outline.inside) { await writeOn(id, { at: toPage(...at(event)) }); return }
  await ask('set_selection', { ids: [id] })
  if (outline.type === 'TEXT') await beginText(id, { at: toPage(...at(event)) })
  else if (outline.type === 'VECTOR') await beginPoints(id)
}

export const isDragging = () => !!press

/** Stop what the pointer is doing. Returns whether there was something. */
export function cancelDrag() {
  if (!press) return false
  const mine = press
  press = null
  marks.marquee = null
  if (mine.mode === 'extra') mine.extra.end(null, false)
  else if (mine.mode === 'points') dropPoints()
  else if (mine.moved || mine.mode === 'create') queue(async () => { dragTo.clear(); await dragTo.rest(); await finish(false, mine) })
  return true
}

function wheel(event) {
  event.preventDefault()
  const [x, y] = at(event), unit = event.deltaMode ? 16 : 1
  if (event.ctrlKey || event.metaKey) { zoomAt(x, y, view.zoom * Math.exp(-event.deltaY * unit * (Math.abs(event.deltaY) < 50 ? .01 : .002))); return }
  const [dx, dy] = event.shiftKey && !event.deltaX ? [event.deltaY, 0] : [event.deltaX, event.deltaY]
  setView({ x: view.x + dx * unit / view.zoom, y: view.y + dy * unit / view.zoom })
}

// Two fingers move and zoom on a touch screen.
const fingers = new Map()
function touch(event) {
  if (event.pointerType !== 'touch') return false
  if (event.type === 'pointerup' || event.type === 'pointercancel') { const was = fingers.size; fingers.delete(event.pointerId); return was > 1 }
  const before = [...fingers.values()]
  if (event.type === 'pointerdown' || fingers.has(event.pointerId)) fingers.set(event.pointerId, at(event))
  if (fingers.size !== 2) return false
  if (event.type === 'pointerdown') { cancelDrag(); return true }
  const now = [...fingers.values()], span = ([a, b]) => Math.hypot(a[0] - b[0], a[1] - b[1]), center = ([a, b]) => [(a[0] + b[0]) / 2, (a[1] + b[1]) / 2]
  const [x, y] = center(now), [u, v] = center(before)
  setView({ x: view.x - (x - u) / view.zoom, y: view.y - (y - v) / view.zoom })
  zoomAt(x, y, view.zoom * span(now) / Math.max(1, span(before)))
  return true
}

export function startPointer(element, contextItems) {
  canvas = element
  const guard = f => event => { if (!touch(event)) f(event) }
  canvas.addEventListener('pointerdown', guard(down))
  canvas.addEventListener('pointermove', guard(move))
  canvas.addEventListener('pointerup', guard(up))
  canvas.addEventListener('pointercancel', guard(up))
  canvas.addEventListener('pointerleave', () => { if (!press) { marks.hover = marks.distances = marks.join = null; hover.clear(); showJoin.clear(); redraw() } })
  canvas.addEventListener('dblclick', event => queue(() => enter(event)))
  canvas.addEventListener('wheel', wheel, { passive: false })
  canvas.addEventListener('contextmenu', event => {
    event.preventDefault()
    queue(async () => {
      const { id } = await pick(event)
      if (id && !state.selection.includes(id)) await ask('set_selection', { ids: [id] })
      if (!id) await ask('set_selection', { ids: [] })
      menu([event.clientX, event.clientY], contextItems(toPage(...at(event))))
    })
  })
  addEventListener('keydown', event => {
    if (event.code !== 'Space' || event.target.closest?.('input, textarea, select, button, [contenteditable]')) return
    event.preventDefault()
    if (!space) { space = true; setCursor() }
  })
  addEventListener('keyup', event => { if (event.code === 'Space' && space) { space = false; setCursor() } })
  addEventListener('blur', () => { space = false })
  setCursor()
}
