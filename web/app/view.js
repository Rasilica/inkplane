// Where the page is seen from.
import { sendView } from './link.js'

export const view = { x: 0, y: 0, zoom: 1, width: 0, height: 0, ratio: 1, rulers: false, grids: true }
export const MIN = 0.01, MAX = 256

const listeners = new Set()
let asked = false

export const onView = f => listeners.add(f)

/** Pixels of the screen for one unit of the page, as the tiles are drawn. */
export const level = () => view.zoom * view.ratio
/** The corner of the view in those pixels. Whole numbers keep the tiles sharp. */
export const corner = () => [Math.round(view.x * level()), Math.round(view.y * level())]

export const toPage = (x, y) => [x / view.zoom + corner()[0] / level(), y / view.zoom + corner()[1] / level()]
export const toScreen = (x, y) => [(x - corner()[0] / level()) * view.zoom, (y - corner()[1] / level()) * view.zoom]
export const seen = () => [...toPage(0, 0), view.width / view.zoom, view.height / view.zoom]

export function setView(next) {
  Object.assign(view, next)
  view.zoom = Math.min(MAX, Math.max(MIN, view.zoom))
  for (const f of listeners) f()
  if (asked) return
  asked = true
  requestAnimationFrame(() => { asked = false; resend() })
}

export function resend() {
  const [x0, y0] = corner()
  sendView({ level: level(), x0, y0, x1: x0 + view.width * view.ratio, y1: y0 + view.height * view.ratio })
}

/** Zoom so that the page stays put under a point of the screen. */
export function zoomAt(x, y, zoom) {
  zoom = Math.min(MAX, Math.max(MIN, zoom))
  const [px, py] = toPage(x, y)
  setView({ zoom, x: px - x / zoom, y: py - y / zoom })
}

export function fit([x, y, w, h], margin = 64, most = 1) {
  const zoom = Math.min(most, (view.width - 2 * margin) / Math.max(w, 1), (view.height - 2 * margin) / Math.max(h, 1))
  const kept = Math.min(MAX, Math.max(MIN, zoom))
  setView({ zoom: kept, x: x + w / 2 - view.width / 2 / kept, y: y + h / 2 - view.height / 2 / kept })
}
