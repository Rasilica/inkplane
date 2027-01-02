// Rulers along the canvas, and guides pulled out of them. A guide belongs to the page and is saved with it.
import { ask, onState, state } from './link.js'
import { addPainter, badge, LINE, redraw, show } from './overlay.js'
import { grip, grips, queue } from './pointer.js'
import { toPage, toScreen, view } from './view.js'

const WIDE = 20, KEPT = 'inkplane.rulers'
let guides = [], held = null, asked = 0

/** Units between two numbers of the ruler: the smallest round one that leaves room for them. */
export function stepOf(zoom, room = 56) {
  const least = room / zoom, ten = 10 ** Math.floor(Math.log10(least))
  return Math.max(1, [1, 2, 5, 10].map(n => n * ten).find(n => n >= least * (1 - 1e-9)))
}

const across = guide => guide.axis === 'X'
/** Where a guide lies on the screen, along the axis it holds. */
const spot = guide => across(guide) ? toScreen(guide.offset, 0)[0] : toScreen(0, guide.offset)[1]

function ruler(ink, vertical) {
  const length = vertical ? view.height : view.width, at = v => vertical ? toScreen(0, v)[1] : toScreen(v, 0)[0]
  const from = vertical ? toPage(0, 0)[1] : toPage(0, 0)[0], step = stepOf(view.zoom)
  ink.fillStyle = '#232228'
  if (vertical) ink.fillRect(0, 0, WIDE, length); else ink.fillRect(0, 0, length, WIDE)
  if (state.box) {
    const [x, y, w, h] = state.box, a = at(vertical ? y : x), b = at(vertical ? y + h : x + w)
    ink.fillStyle = '#7b61ff40'
    if (vertical) ink.fillRect(0, a, WIDE, b - a); else ink.fillRect(a, 0, b - a, WIDE)
  }
  ink.fillStyle = ink.strokeStyle = '#8d8b98'
  ink.lineWidth = 1
  ink.beginPath()
  for (let v = Math.floor(from / step) * step; at(v) < length; v += step) {
    const p = Math.round(at(v)) + .5
    if (p < WIDE) continue
    if (vertical) { ink.moveTo(WIDE - 5, p); ink.lineTo(WIDE, p) } else { ink.moveTo(p, WIDE - 5); ink.lineTo(p, WIDE) }
    ink.save()
    if (vertical) { ink.translate(11, p); ink.rotate(-Math.PI / 2) } else ink.translate(p, 11)
    ink.fillText(String(v), 0, 0)
    ink.restore()
  }
  ink.stroke()
}

function paint(ink) {
  if (!view.rulers) return
  ink.lineWidth = 1
  for (const guide of held ? [...guides.filter(g => g !== held.from), held.now] : guides) {
    const p = Math.round(spot(guide)) + .5
    ink.strokeStyle = LINE
    ink.beginPath()
    if (across(guide)) { ink.moveTo(p, 0); ink.lineTo(p, view.height) } else { ink.moveTo(0, p); ink.lineTo(view.width, p) }
    ink.stroke()
  }
  ink.font = '9px Inter, system-ui, sans-serif'
  ink.textAlign = 'center'
  ruler(ink, false)
  ruler(ink, true)
  ink.textAlign = 'start'
  ink.fillStyle = '#232228'
  ink.fillRect(0, 0, WIDE, WIDE)
  if (held) badge(show(held.now.offset), ...(across(held.now) ? [spot(held.now), WIDE + 12] : [WIDE + 24, spot(held.now)]), LINE)
}

const save = next => queue(() => ask('update_node', { id: state.page, set: { guides: next } }))
const drop = guide => guides.filter(g => g !== guide)

/** Take a guide, or pull a new one out of a ruler. Dropping it on a ruler takes it away. */
function grab(point) {
  if (!view.rulers) return null
  const [x, y] = point, fromTop = y < WIDE, fromSide = x < WIDE
  if (fromTop && fromSide) return null
  let from = null, axis = fromTop ? 'Y' : 'X'
  if (!fromTop && !fromSide) {
    from = grip(point) ? null : guides.findLast(g => Math.abs(spot(g) - (across(g) ? x : y)) < 4)
    if (!from) return null
    axis = from.axis
  }
  const place = point => ({ axis, offset: Math.round(toPage(...point)[axis === 'X' ? 0 : 1]) })
  return {
    cursor: axis === 'X' ? 'col-resize' : 'row-resize',
    move(point) { held = { from, now: place(point) }; redraw() },
    end(point, keep) {
      const moved = held
      held = null
      redraw()
      if (!moved || !keep) return
      const gone = axis === 'X' ? point[0] < WIDE : point[1] < WIDE
      if (gone && !from) return
      guides = gone ? drop(from) : [...drop(from), place(point)]
      save(guides)
    },
  }
}

async function refresh() {
  const mine = ++asked, page = await ask('get_node', { id: state.page })
  if (mine !== asked) return
  guides = page.guides ?? []
  redraw()
}

export const hasGuides = () => guides.length > 0
export const clearGuides = () => save([])
export function toggleRulers() {
  view.rulers = !view.rulers
  localStorage[KEPT] = view.rulers ? 'yes' : ''
  redraw()
}

export function startRulers() {
  view.rulers = localStorage[KEPT] === 'yes'
  addPainter(paint)
  grips.push(grab)
  onState((now, before) => { if (now.version !== before.version || now.page !== before.page) refresh().catch(console.warn) })
}
