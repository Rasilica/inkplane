// The CSS size can stay put when the window moves to another display.
import assert from 'node:assert/strict'
import test from 'node:test'
import { openPage } from './dom.mjs'
import { load } from './modules.mjs'

test('a change of display density resizes the backing store once and preserves the view', async () => {
  const canvas = openPage('<canvas id="canvas"></canvas>').getElementById('canvas')
  const screens = new Map()
  globalThis.matchMedia = query => {
    const media = new EventTarget()
    screens.set(query, media)
    return media
  }
  let resize, count = 0
  globalThis.ResizeObserver = class {
    constructor(f) { resize = f }
    observe() { resize() }
  }
  canvas.addEventListener('resized', () => count++)
  const { startOverlay, draw } = await load('overlay'), { view, setView } = await load('view')
  startOverlay(canvas)
  setView({ zoom: 1.25, x: -20, y: 60 })
  assert.deepEqual([canvas.width, canvas.height, count], [900, 700, 1])
  for (const [dpr, width, height] of [[2, 1800, 1400], [1.5, 1350, 1050], [1, 900, 700]]) {
    const was = count, screen = screens.get(`(resolution: ${devicePixelRatio}dppx)`)
    globalThis.devicePixelRatio = dpr
    screen?.dispatchEvent(new Event('change'))
    assert.deepEqual([canvas.width, canvas.height, view.ratio], [width, height, dpr])
    resize()
    assert.equal(count, was + 1)
    assert.deepEqual([view.x, view.y, view.zoom, view.width, view.height], [-20, 60, 1.25, 900, 700])
  }
  // Some display changes deliver neither a resize nor a media event.
  globalThis.devicePixelRatio = 1.25
  draw()
  draw()
  assert.deepEqual([canvas.width, canvas.height, view.ratio, count], [1125, 875, 1.25, 5])
})
