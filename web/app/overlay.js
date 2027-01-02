// Everything drawn over the page: outlines, handles, names, snap lines.
import { state, ask, onState } from './link.js'
import { colorSpace, drawTiles, onTiles } from './tiles.js'
import { corner, level, onView, toScreen, view } from './view.js'
import { debounce, t } from './dom.js'
import { seen } from './rgb.js'

export const ACCENT = '#7b61ff', PART = '#12a37f', LINE = '#ff3d71'
/** What the pointer adds: hovered layer, selection box, snap lines, frame that takes a drop. */
export const marks = { hover: null, marquee: null, lines: [], target: null, join: null, busy: false, label: null, distances: null }

let canvas, ink, frame = 0, labels = [], paper = '#1e1e1e'
const painters = [], backdrop = []

/** Draw something else on top: `f(ink, project)`, in pixels of the screen. */
export const addPainter = f => painters.push(f)
/** The same right over the page, below names and handles. */
export const addBackdrop = f => backdrop.push(f)
export const redraw = () => { frame ||= requestAnimationFrame(draw) }
export const setPaper = color => { paper = color; redraw() }
export const frameLabels = () => labels

export function startOverlay(element) {
  canvas = element
  ink = canvas.getContext('2d', { alpha: false, colorSpace })
  onTiles(redraw)
  onView(redraw)
  const relabel = debounce(refreshLabels, 60)
  onState((now, before) => {
    if (now.version !== before.version || now.page !== before.page) {
      // The layer under the pointer may be elsewhere or gone.
      marks.hover = null
      relabel()
    }
    redraw()
  })
  const resize = () => { if (sizeCanvas()) draw() }
  // A move between displays can leave the CSS size unchanged.
  function watchDensity() {
    matchMedia(`(resolution: ${devicePixelRatio}dppx)`).addEventListener?.('change', () => {
      resize()
      watchDensity()
    }, { once: true })
  }
  new ResizeObserver(resize).observe(canvas)
  watchDensity()
}

function sizeCanvas() {
  const width = canvas.clientWidth, height = canvas.clientHeight, ratio = devicePixelRatio
  if (width === view.width && height === view.height && ratio === view.ratio) return false
  Object.assign(view, { width, height, ratio })
  canvas.width = Math.round(width * ratio)
  canvas.height = Math.round(height * ratio)
  canvas.dispatchEvent(new Event('resized'))
  return true
}

export async function refreshLabels() {
  labels = await ask('labels')
  redraw()
}

/** A layer's corners on the screen. */
export function corners({ matrix: [a, b, c, d, e, f], size: [w, h] }) {
  return [[0, 0], [w, 0], [w, h], [0, h]].map(([x, y]) => toScreen(a * x + c * y + e, b * x + d * y + f))
}

export function boxCorners([x, y, w, h]) {
  return [[x, y], [x + w, y], [x + w, y + h], [x, y + h]].map(([x, y]) => toScreen(x, y))
}

const crisp = v => Math.round(v * view.ratio) / view.ratio

function trace(points) {
  ink.beginPath()
  points.forEach(([x, y], i) => ink[i ? 'lineTo' : 'moveTo'](crisp(x), crisp(y)))
  ink.closePath()
}

const isPart = type => /^(COMPONENT|COMPONENT_SET|INSTANCE)$/.test(type)
export const colorOf = type => isPart(type) ? PART : ACCENT

function outline(item, width) {
  ink.strokeStyle = colorOf(item.type)
  ink.lineWidth = width
  if (item.lines) {
    ink.beginPath()
    for (const line of item.lines) line.forEach(([x, y], i) => ink[i ? 'lineTo' : 'moveTo'](...toScreen(x, y)))
    ink.stroke()
    return
  }
  trace(corners(item))
  ink.stroke()
}

/** Corners of what the handles belong to, or null. */
export function held() {
  if (!state.selection.length || !state.box) return null
  if (state.selection.length > 1) return { points: boxCorners(state.box), many: true }
  const one = state.outlines[0]
  return one && { ends: one.lines?.length ? [one.lines[0][0], one.lines.at(-1).at(-1)].map(p => toScreen(...p)) : null, points: corners(one), type: one.type, size: one.size, locked: one.locked, inside: one.inside, turned: one.matrix[3] * one.matrix[0] - one.matrix[1] * one.matrix[2] < 0 }
}

function handles() {
  const at = held()
  if (!at || at.locked || at.inside) return
  if (at.many) { ink.strokeStyle = ACCENT; ink.lineWidth = 1; trace(at.points); ink.stroke() }
  if (at.ends) {
    ink.fillStyle = '#fff'
    ink.strokeStyle = ACCENT
    ink.lineWidth = 1.5
    for (const end of at.ends) { ink.beginPath(); ink.arc(...end, 5, 0, 7); ink.fill(); ink.stroke() }
    return
  }
  const line = at.type === 'LINE' || at.size?.[1] === 0
  ink.fillStyle = '#fff'
  ink.strokeStyle = colorOf(at.type)
  ink.lineWidth = 1
  for (const [x, y] of line ? [at.points[0], at.points[1]] : at.points) {
    ink.beginPath()
    ink.rect(crisp(x) - 3.5, crisp(y) - 3.5, 7, 7)
    ink.fill()
    ink.stroke()
  }
  // The lower add button on a board extends 31 pixels below the selection.
  const [, , w, h] = state.box, low = Math.max(...at.points.map(p => p[1])), xs = at.points.map(p => p[0])
  const gap = !at.many && state.outlines[0]?.board ? 46 : 16
  if (marks.label !== '') badge(marks.label ?? show(at.size?.[0] ?? w) + ' × ' + show(at.size?.[1] ?? h), (Math.min(...xs) + Math.max(...xs)) / 2, low + gap, colorOf(at.type))
}

export const show = v => String(Math.round(v * 100) / 100)

export function badge(text, x, y, color) {
  ink.font = '500 11px Inter, system-ui, sans-serif'
  const width = ink.measureText(text).width + 10
  ink.fillStyle = color
  ink.beginPath()
  ink.roundRect(x - width / 2, y - 9, width, 18, 4)
  ink.fill()
  ink.fillStyle = '#fff'
  ink.textAlign = 'center'
  ink.textBaseline = 'middle'
  ink.fillText(text, x, y + .5)
  ink.textAlign = 'start'
  ink.textBaseline = 'alphabetic'
}

// A document starts with two statuses that are called this in the file.
const USUAL = { 'Ready for dev': '개발 준비', Completed: '개발 완료' }
export const statusName = name => USUAL[name] ? t(USUAL[name]) : name

/** The status of a frame at the end of its name, and the room it takes. Only its dot when both do not fit. */
function statusAt({ name, status }, x, y, width) {
  if (!status) return 0
  const text = statusName(status.name), all = ink.measureText(text).width + 12
  const fits = ink.measureText(name).width + 14 + all <= width
  ink.fillStyle = seen(status.color)
  ink.beginPath()
  ink.arc(x + width - (fits ? all : 8) + 4, y - 10, 3.5, 0, Math.PI * 2)
  ink.fill()
  if (fits) ink.fillText(text, x + width - all + 12, y - 6)
  return fits ? all + 14 : 14
}

function names() {
  ink.font = '11px Inter, system-ui, sans-serif'
  for (const label of labels) {
    const [x, y] = toScreen(label.box[0], label.box[1]), width = label.box[2] * view.zoom
    label.spot = null
    if (width < 24 || x > view.width || x + width < 0 || y < 0 || y > view.height + 20) continue
    const chosen = state.selection.includes(label.id)
    const most = Math.max(width, 40) - statusAt(label, x, y, Math.max(width, 40))
    ink.fillStyle = isPart(label.type) ? PART : chosen ? '#a99bff' : '#9a9aa4'
    let text = label.name
    if (ink.measureText(text).width > most) {
      while (text.length > 1 && ink.measureText(text + '…').width > most) text = text.slice(0, Math.ceil(text.length * .9) - 1)
      text += '…'
    }
    ink.fillText(text, x, y - 6)
    label.spot = [x, y - 20, ink.measureText(text).width, 18]
  }
}

function snapLines() {
  ink.strokeStyle = LINE
  ink.lineWidth = 1
  for (const line of marks.lines) {
    const [a, b] = line.vertical ? [toScreen(line.at, line.from), toScreen(line.at, line.to)] : [toScreen(line.from, line.at), toScreen(line.to, line.at)]
    ink.beginPath()
    ink.moveTo(crisp(a[0]) + .5, crisp(a[1]) + .5)
    ink.lineTo(crisp(b[0]) + .5, crisp(b[1]) + .5)
    ink.stroke()
    if (line.gap) badge(show(Math.abs(line.to - line.from)), (a[0] + b[0]) / 2, (a[1] + b[1]) / 2 + 14, LINE)
  }
}

/** Distances between the selection and the layer under the pointer. */
function distances() {
  if (!marks.distances || !state.box) return
  const [x, y, w, h] = state.box, [u, v, p, q] = marks.distances
  const middle = (a, b, c, d) => (Math.max(a, c) + Math.min(b, d)) / 2
  const inside = u <= x && v <= y && u + p >= x + w && v + q >= y + h
  const lines = []
  const across = middle(y, y + h, v, v + q), down = middle(x, x + w, u, u + p)
  if (inside) lines.push([u, across, x, across], [x + w, across, u + p, across], [down, v, down, y], [down, y + h, down, v + q])
  else {
    if (u >= x + w) lines.push([x + w, across, u, across]); else if (u + p <= x) lines.push([u + p, across, x, across])
    if (v >= y + h) lines.push([down, y + h, down, v]); else if (v + q <= y) lines.push([down, v + q, down, y])
  }
  ink.strokeStyle = LINE
  for (const [x0, y0, x1, y1] of lines) {
    const a = toScreen(x0, y0), b = toScreen(x1, y1), far = Math.hypot(x1 - x0, y1 - y0)
    if (far < .01) continue
    ink.beginPath(); ink.moveTo(...a); ink.lineTo(...b); ink.stroke()
    badge(show(far), (a[0] + b[0]) / 2, (a[1] + b[1]) / 2, LINE)
  }
}

function grid() {
  if (view.zoom < 8) return
  const [x0, y0] = toScreen(Math.floor(corner()[0] / level()), Math.floor(corner()[1] / level()))
  ink.strokeStyle = '#80808038'
  ink.lineWidth = 1 / view.ratio
  ink.beginPath()
  for (let x = x0; x < view.width; x += view.zoom) { ink.moveTo(x, 0); ink.lineTo(x, view.height) }
  for (let y = y0; y < view.height; y += view.zoom) { ink.moveTo(0, y); ink.lineTo(view.width, y) }
  ink.stroke()
}

export function draw() {
  frame = 0
  if (view.ratio !== devicePixelRatio) sizeCanvas()
  ink.setTransform(1, 0, 0, 1, 0, 0)
  drawTiles(ink, canvas.width, canvas.height, level(), ...corner(), paper)
  ink.setTransform(view.ratio, 0, 0, view.ratio, 0, 0)
  for (const f of backdrop) f(ink)
  grid()
  names()
  if (marks.target) { ink.strokeStyle = ACCENT; ink.lineWidth = 2; trace(boxCorners(marks.target)); ink.stroke() }
  if (marks.hover && !state.selection.includes(marks.hover.id)) outline(marks.hover, 2)
  if (!marks.busy) {
    for (const item of state.outlines) outline(item, 1)
    handles()
  }
  distances()
  snapLines()
  for (const f of painters) f(ink)
  if (marks.marquee) {
    const [x, y, w, h] = marks.marquee
    ink.fillStyle = ACCENT + '22'
    ink.strokeStyle = ACCENT
    ink.lineWidth = 1
    ink.fillRect(x, y, w, h)
    ink.strokeRect(crisp(x) + .5, crisp(y) + .5, w, h)
  }
}
