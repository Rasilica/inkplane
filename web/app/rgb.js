// Colors as text and as numbers, and how this screen shows them.
import { state } from './link.js'

export const parse = hex => {
  const text = hex.replace('#', ''), long = text.length < 6 ? [...text].map(c => c + c).join('') : text
  return [0, 2, 4, 6].map(i => i < long.length ? parseInt(long.slice(i, i + 2), 16) / 255 : 1)
}
export const write = ([r, g, b, a = 1]) => '#' + [r, g, b, ...(a < 1 ? [a] : [])].map(v => Math.round(Math.min(1, Math.max(0, v)) * 255).toString(16).padStart(2, '0')).join('').toUpperCase()

/** A color of the document as CSS shows it. The numbers of a wide document mean Display P3. */
export function seen(color) {
  if (!state.wide || !/^#/.test(color ?? '')) return color
  const [r, g, b, a] = parse(color).map(v => Math.round(v * 1e4) / 1e4)
  return `color(display-p3 ${r} ${g} ${b}${a < 1 ? ' / ' + a : ''})`
}

/** The document's numbers for a color of the screen, which browsers give in sRGB. */
export function fromScreen(color) {
  if (!state.wide) return color
  const [r, g, b] = parse(color).map(v => v <= .04045 ? v / 12.92 : ((v + .055) / 1.055) ** 2.4)
  return write([[.82246, .17754, 0], [.03319, .96681, 0], [.01708, .0724, .91052]].map(row => row[0] * r + row[1] * g + row[2] * b).map(v => v <= .0031308 ? v * 12.92 : 1.055 * v ** (1 / 2.4) - .055))
}
