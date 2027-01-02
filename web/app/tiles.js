// Pictures of the page in squares. They are drawn here, so moving the view never waits for the
// engine.
export const TILE = 512
/** Canvases show every color the screen has. */
export const colorSpace = globalThis.matchMedia?.('(color-gamut: p3)').matches ? 'display-p3' : 'srgb'

const tiles = new Map()
let shown = 0, changed = () => {}

export const onTiles = f => { changed = f }

export function takeTiles({ tiles: list, drop, done }) {
  for (const { level, i, j, x, y, bitmap } of list) {
    const key = level + '/' + i + '/' + j
    let tile = tiles.get(key)
    if (!tile) {
      const canvas = new OffscreenCanvas(TILE, TILE)
      const alpha = x > 0 || y > 0 || x + bitmap.width < TILE || y + bitmap.height < TILE
      tiles.set(key, tile = { level, i, j, canvas, ink: canvas.getContext('2d', { alpha, colorSpace }) })
    }
    tile.ink.drawImage(bitmap, x, y)
  }
  // Tiles may share a picture.
  for (const { bitmap } of list) bitmap.close()
  if (done) shown = done
  for (const key of drop) tiles.delete(key)
  changed()
}

export function dropTiles() { tiles.clear(); shown = 0 }

/** Draw the page at `level` device pixels for each unit, with `x`, `y` in the corner. */
export function drawTiles(ink, width, height, level, x, y, paper) {
  ink.fillStyle = paper
  ink.fillRect(0, 0, width, height)
  const put = tile => {
    const by = level / tile.level, side = TILE * by
    const left = tile.i * side - x, top = tile.j * side - y
    if (left < width && top < height && left + side > 0 && top + side > 0) ink.drawImage(tile.canvas, left, top, side, side)
  }
  ink.imageSmoothingEnabled = true
  // The last complete level lies below the one being drawn.
  if (shown !== level) for (const tile of tiles.values()) if (tile.level === shown) put(tile)
  for (const tile of tiles.values()) if (tile.level === level) put(tile)
}
