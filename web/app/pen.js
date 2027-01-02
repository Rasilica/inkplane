// Drawing and editing vectors point by point.
import { ask, latest } from './link.js'
import { say, t } from './dom.js'
import { ACCENT, addPainter, marks, redraw } from './overlay.js'
import { toScreen, view } from './view.js'

const FLAT = [1, 0, 0, 1, 0, 0]
const LOOK = { strokes: '#1A1A1A', strokeWeight: 2, fills: [] }

/** { id, net, matrix, chosen, tail }. `tail` is the point the pen draws on from. */
let edit = null, press = null, near = null, tip = null, trail = null, setBack = () => {}
let chain = Promise.resolve()
const queue = work => { chain = chain.then(work).catch(error => { console.warn(error); say(t(error.message), true) }); return chain }

export const pointing = () => edit
export const onEnd = f => { setBack = f }

const empty = () => ({ vertices: [], segments: [], regions: [] })
const put = ([a, b, c, d, e, f], [x, y]) => [a * x + c * y + e, b * x + d * y + f]
const inverse = ([a, b, c, d, e, f]) => { const det = a * d - b * c; return [d / det, -b / det, -c / det, a / det, (c * f - d * e) / det, (b * e - a * f) / det] }
const at = v => [v.x, v.y]
const add = (a, b) => [a[0] + b[0], a[1] + b[1]]
const minus = (a, b) => [a[0] - b[0], a[1] - b[1]]
const screen = p => toScreen(...put(edit.matrix, p))
const copy = net => structuredClone(net)

export function startPen() { edit = { id: null, net: empty(), matrix: FLAT, chosen: new Set(), tail: null }; marks.label = '' }

export async function beginPoints(id) {
  edit = { id, net: empty(), matrix: FLAT, chosen: new Set(), tail: null }
  marks.label = ''
  marks.busy = true
  await load()
}

export function endPoints() {
  if (!edit) return
  edit = press = tip = near = null
  marks.busy = false
  marks.label = null
  setBack()
  redraw()
}

async function load() {
  if (!edit?.id) return
  const [net, [box]] = await Promise.all([ask('get_vector', { id: edit.id }), ask('boxes', { ids: [edit.id] })])
  if (!edit || !box) return
  edit.net = net
  edit.matrix = box.matrix
  redraw()
}

/** Store the points: a new layer once there is a line, else a change of the one edited. */
async function keep(net, name = 'update') {
  edit.net = net
  redraw()
  if (!edit.id) {
    if (!net.segments.length) return
    edit.id = (await ask('draw_path', { vectorNetwork: net, set: LOOK })).id
    marks.busy = true
  } else await ask('update_node', { id: edit.id, set: { vectorNetwork: net } })
  if (name === 'update') await load()
}

// ── What is under the pointer ────────────────────────────────────────────

const far = (a, b) => Math.hypot(a[0] - b[0], a[1] - b[1])

/** Handles of the chosen points: [segment, 'tangentStart' | 'tangentEnd', where, point]. */
function handles() {
  const out = []
  edit.net.segments.forEach((s, i) => {
    for (const [key, end] of [['tangentStart', 'start'], ['tangentEnd', 'end']]) {
      const by = s[key]
      if (by && (by[0] || by[1]) && (edit.chosen.has(s.start) || edit.chosen.has(s.end))) out.push([i, key, add(at(edit.net.vertices[s[end]]), by), s[end]])
    }
  })
  return out
}

function curve(s) {
  const a = at(edit.net.vertices[s.start]), d = at(edit.net.vertices[s.end])
  return [a, add(a, s.tangentStart ?? [0, 0]), add(d, s.tangentEnd ?? [0, 0]), d].map(screen)
}

const along = ([a, b, c, d], u) => {
  const w = 1 - u, mix = i => w * w * w * a[i] + 3 * w * w * u * b[i] + 3 * w * u * u * c[i] + u * u * u * d[i]
  return [mix(0), mix(1)]
}

function find(point) {
  const p = toScreen(...point)
  const vertex = edit.net.vertices.findIndex(v => far(screen(at(v)), p) < 8)
  if (vertex >= 0) return { vertex }
  const handle = handles().find(([, , where]) => far(screen(where), p) < 7)
  if (handle) return { handle }
  let best = null
  edit.net.segments.forEach((s, segment) => {
    const c = curve(s)
    for (let i = 0; i <= 40; i++) { const away = far(along(c, i / 40), p); if (away < (best?.away ?? 6)) best = { segment, at: i / 40, away } }
  })
  return best
}

const ends = net => net.vertices.map((_, i) => net.segments.filter(s => s.start === i || s.end === i).length)

// ── Pointer ──────────────────────────────────────────────────────────────

/** Take a press. Returns false when it is not for the points. */
export function penDown(event, point, tool) {
  if (tool === 'pencil') { trail = [point]; return true }
  if (!edit) return false
  const found = find(point)
  // Points stand on whole numbers of the page, as other layers do.
  const local = put(inverse(edit.matrix), found ? point : point.map(Math.round))
  if (tool === 'pen') { draw(found, local); return true }
  if (found?.vertex !== undefined) {
    const { vertex } = found
    if (event.shiftKey) { if (!edit.chosen.delete(vertex)) edit.chosen.add(vertex) } else if (!edit.chosen.has(vertex)) edit.chosen = new Set([vertex])
    press = { kind: event.altKey ? 'bend' : 'move', vertex, from: local, net: copy(edit.net), matrix: edit.matrix, moved: false }
  } else if (found?.handle) press = { kind: 'handle', handle: found.handle, from: local, net: copy(edit.net), matrix: edit.matrix, moved: false }
  else if (found) {
    if (event.altKey || command2(event)) { queue(async () => { await ask('split_segment', { id: edit.id, segment: found.segment, at: found.at }); await load() }); return true }
    const s = edit.net.segments[found.segment]
    edit.chosen = new Set([s.start, s.end])
    press = { kind: 'move', from: local, net: copy(edit.net), matrix: edit.matrix, moved: false }
  } else if (event.detail > 1) endPoints()
  else { edit.chosen.clear(); press = { kind: 'none' } }
  redraw()
  return true
}

const command2 = event => event.metaKey || event.ctrlKey

function draw(found, local) {
  const net = copy(edit.net), { tail } = edit
  if (found?.vertex !== undefined && found.vertex !== tail) {
    const target = found.vertex
    if (tail === null) { if (ends(net)[target] === 1) edit.tail = target; edit.chosen = new Set([target]); redraw(); return }
    net.segments.push({ start: tail, end: target, ...(edit.out ? { tangentStart: edit.out } : {}) })
    const loop = walk(net, net.segments.length - 1)
    if (loop) net.regions = [...(net.regions ?? []), { windingRule: 'NONZERO', loops: [loop] }]
    edit.tail = null
    edit.out = null
    press = { kind: 'close', segment: net.segments.length - 1, vertex: target, net }
    queue(() => keep(net))
    return
  }
  if (found?.segment !== undefined && tail === null && edit.id) { queue(async () => { await ask('split_segment', { id: edit.id, segment: found.segment, at: found.at }); await load() }); return }
  if (found?.vertex === tail && tail !== null) { edit.out = null; redraw(); return }
  net.vertices.push({ x: local[0], y: local[1] })
  const vertex = net.vertices.length - 1
  if (tail !== null) net.segments.push({ start: tail, end: vertex, ...(edit.out ? { tangentStart: edit.out } : {}) })
  edit.net = net
  edit.tail = vertex
  edit.chosen = new Set([vertex])
  edit.out = null
  press = { kind: 'pull', vertex, segment: tail === null ? -1 : net.segments.length - 1, net, at: local }
  redraw()
}

/** Numbers of the segments that lead from the last one back to its start, or null. */
function walk(net, last) {
  const goal = net.segments[last].start, loop = [last]
  let from = net.segments[last].end
  while (from !== goal) {
    const next = net.segments.findIndex((s, i) => !loop.includes(i) && (s.start === from || s.end === from))
    if (next < 0) return null
    loop.push(next)
    from = net.segments[next].start === from ? net.segments[next].end : net.segments[next].start
  }
  return loop
}

const store = latest(net => ask('update_node', { id: edit.id, set: { vectorNetwork: net } }).then(load))

export function penMove(event, point) {
  if (trail) { trail.push(point); redraw(); return }
  if (!edit) return
  if (!press) { tip = point; near = find(point); redraw(); return }
  let local = put(inverse(press.matrix ?? edit.matrix), point)
  if (press.kind === 'pull') {
    let by = minus(local, press.at)
    if (event.shiftKey) by = Math.abs(by[0]) > Math.abs(by[1]) ? [by[0], 0] : [0, by[1]]
    if (far(screen(local), screen(press.at)) < 3) return
    edit.out = by
    if (press.segment >= 0 && !event.altKey) press.net.segments[press.segment].tangentEnd = [-by[0], -by[1]]
    redraw()
    return
  }
  if (press.kind === 'close' || press.kind === 'none') return
  if (!press.moved) {
    if (far(toScreen(...put(press.matrix, press.from)), toScreen(...point)) < 3) return
    press.moved = true
    queue(() => ask('gesture'))
  }
  const net = copy(press.net)
  let by = minus(local, press.from)
  if (press.kind === 'move') {
    const from = put(press.matrix, at(net.vertices[press.vertex ?? [...edit.chosen][0]]))
    const goal = [0, 1].map(i => Math.round(from[i] + point[i] - put(press.matrix, press.from)[i]))
    by = minus(put(inverse(press.matrix), goal), put(inverse(press.matrix), from))

    if (event.shiftKey) by[Math.abs(by[0]) > Math.abs(by[1]) ? 1 : 0] = 0
    for (const i of edit.chosen) if (net.vertices[i]) { net.vertices[i].x += by[0]; net.vertices[i].y += by[1] }
  } else if (press.kind === 'bend') {
    // Pulling a corner with Alt makes it round.
    for (const s of net.segments) { if (s.start === press.vertex) s.tangentStart = by; if (s.end === press.vertex) s.tangentEnd = [-by[0], -by[1]] }
  } else {
    const [index, key, , vertex] = press.handle, segment = net.segments[index], now = minus(local, at(net.vertices[vertex]))
    const old = segment[key]
    segment[key] = now
    for (const [i, s] of net.segments.entries()) for (const [other, end] of [['tangentStart', 'start'], ['tangentEnd', 'end']]) {
      if ((i === index && other === key) || s[end] !== vertex || !s[other]) continue
      const straight = Math.abs(old[0] * s[other][1] - old[1] * s[other][0]) < .01 * Math.hypot(...old) * Math.hypot(...s[other]) && old[0] * s[other][0] + old[1] * s[other][1] < 0
      if (straight && !event.altKey) { const length = Math.hypot(...s[other]) / (Math.hypot(...now) || 1); s[other] = [-now[0] * length, -now[1] * length] }
    }
  }
  const matrix = press.matrix
  edit.net = net
  edit.matrix = matrix
  redraw()
  queue(() => { if (edit) store(net) })
}

export function penUp() {
  if (trail) { const points = trail; trail = null; queue(() => finishTrail(points)); return }
  const mine = press
  press = null
  if (!edit || !mine) return
  if (mine.kind === 'pull' && mine.net.segments.length) queue(() => keep(mine.net))
  else if (mine.moved) queue(async () => { await store.rest(); await ask('gesture_end', { keep: true }); await load() })
}

/** Leave what the pointer is doing with the points, as if it had not begun. */
export function dropPoints() {
  const mine = press
  press = trail = null
  if (mine?.moved) queue(async () => { store.clear(); await store.rest(); await ask('gesture_end', { keep: false }); await load() })
  redraw()
}

async function finishTrail(points) {
  const kept = simplify(points, 1.5 / view.zoom)
  if (kept.length < 2) return
  const net = smooth(kept)
  await ask('draw_path', { vectorNetwork: net, set: { ...LOOK, strokeCap: 'ROUND', strokeJoin: 'ROUND' } })
}

/** Leave out points closer to the line than `slack` (Ramer, Douglas and Peucker). */
export function simplify(points, slack) {
  const kept = new Set([0, points.length - 1]), parts = [[0, points.length - 1]]
  while (parts.length) {
    const [a, b] = parts.pop(), [x, y] = points[a], [u, v] = minus(points[b], points[a]), length = Math.hypot(u, v)
    let most = slack, at = -1
    for (let i = a + 1; i < b; i++) {
      const [p, q] = [points[i][0] - x, points[i][1] - y], away = length ? Math.abs(p * v - q * u) / length : Math.hypot(p, q)
      if (away > most) { most = away; at = i }
    }
    if (at > 0) { kept.add(at); parts.push([a, at], [at, b]) }
  }
  return [...kept].sort((a, b) => a - b).map(i => points[i])
}

/** A curve through points, each handle along the line between its neighbours. */
export function smooth(points) {
  const slope = i => minus(points[Math.min(i + 1, points.length - 1)], points[Math.max(i - 1, 0)])
  const reach = (i, j) => { const s = slope(i), length = Math.hypot(...s) || 1, by = far(points[i], points[j]) / 3; return [s[0] / length * by, s[1] / length * by] }
  return {
    vertices: points.map(([x, y]) => ({ x, y })),
    segments: points.slice(1).map((_, i) => { const [u, v] = reach(i + 1, i); return { start: i, end: i + 1, tangentStart: reach(i, i + 1), tangentEnd: [-u, -v] } }),
    regions: [],
  }
}

/** Keys while editing points. Returns whether one was used. */
export function pointKey(event) {
  if (!edit) return false
  if (event.key === 'Escape' && press) { dropPoints(); return true }
  if (event.key === 'Escape' || event.key === 'Enter') {
    if (edit.tail !== null && edit.id) { edit.tail = null; edit.out = null; redraw() } else endPoints()
    return true
  }
  if ((event.key === 'Delete' || event.key === 'Backspace') && edit.id) {
    const vertices = [...edit.chosen]
    edit.chosen.clear()
    edit.tail = null
    if (vertices.length) queue(async () => { try { await ask('remove_vertex', { id: edit.id, vertices }); await load() } catch (error) { if (edit.net.vertices.length <= vertices.length) { await ask('delete_node', { id: edit.id }); endPoints() } else throw error } })
    return true
  }
  return false
}

export const reloadPoints = () => queue(async () => { try { await load() } catch { endPoints() } })

// ── Drawing ──────────────────────────────────────────────────────────────

addPainter(ink => {
  if (trail) {
    ink.strokeStyle = ACCENT
    ink.lineWidth = 2
    ink.beginPath()
    for (const p of trail) ink.lineTo(...toScreen(...p))
    ink.stroke()
  }
  if (!edit) return
  ink.strokeStyle = ACCENT
  ink.lineWidth = 1
  edit.net.segments.forEach((s, i) => {
    const [a, b, c, d] = curve(s)
    ink.lineWidth = near?.segment === i ? 2 : 1
    ink.beginPath()
    ink.moveTo(...a)
    ink.bezierCurveTo(...b, ...c, ...d)
    ink.stroke()
  })
  ink.lineWidth = 1
  if (edit.tail !== null && edit.net.vertices[edit.tail]) {
    const from = at(edit.net.vertices[edit.tail])
    if (edit.out) {
      const out = screen(add(from, edit.out)), back = screen(minus(from, edit.out))
      ink.beginPath(); ink.moveTo(...back); ink.lineTo(...out); ink.stroke()
      dot(ink, out, 3); dot(ink, back, 3)
    }
    if (tip && !press) {
      const a = screen(from), b = edit.out ? screen(add(from, edit.out)) : a, d = toScreen(...tip)
      ink.beginPath(); ink.moveTo(...a); ink.bezierCurveTo(...b, ...d, ...d); ink.stroke()
    }
  }
  for (const [, , where, vertex] of handles()) {
    ink.beginPath(); ink.moveTo(...screen(at(edit.net.vertices[vertex]))); ink.lineTo(...screen(where)); ink.stroke()
    dot(ink, screen(where), 3)
  }
  edit.net.vertices.forEach((v, i) => dot(ink, screen(at(v)), near?.vertex === i ? 5 : 4, edit.chosen.has(i)))
})

function dot(ink, [x, y], r, full = false) {
  ink.beginPath()
  ink.arc(x, y, r, 0, 7)
  ink.fillStyle = full ? ACCENT : '#fff'
  ink.fill()
  ink.strokeStyle = ACCENT
  ink.stroke()
}
