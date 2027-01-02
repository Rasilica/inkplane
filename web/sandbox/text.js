// Text layers: the whole text, and parts of it between two offsets.
import { mix } from './nodes.js'
import { call, read, write } from './world.js'
import { lengthIn, lineHeightOut, mixed, paintsIn, paintsOut, same, spacingOut } from './values.js'

// What a part of a text can have of its own: the engine's words for it, and the value both ways.
const fontOut = s => ({ family: s.fontFamily, style: s.fontStyle })
const fontIn = font => { if (!font?.family || !font.style) throw TypeError('a font has to be {family, style}'); return { fontFamily: font.family, fontStyle: font.style } }
const WEIGHTS = { thin: 100, hairline: 100, extralight: 200, ultralight: 200, light: 300, regular: 400, normal: 400, medium: 500, semibold: 600, demibold: 600, bold: 700, extrabold: 800, ultrabold: 800, black: 900, heavy: 900 }
const weightOf = style => WEIGHTS[style.toLowerCase().replace(/italic|oblique|[\s-]/g, '')] ?? 400
const same1 = (key, or) => [s => s[key] ?? or, value => ({ [key]: value })]
const PARTS = {
  fontSize: same1('fontSize', 12), fontName: [fontOut, fontIn], textCase: same1('textCase', 'ORIGINAL'), textDecoration: same1('textDecoration', 'NONE'),
  lineHeight: [s => lineHeightOut(s.lineHeight), value => ({ lineHeight: lengthIn(value) })], letterSpacing: [s => spacingOut(s.letterSpacing), value => ({ letterSpacing: lengthIn(value) })],
  fills: [s => paintsOut(s.fills), value => ({ fills: paintsIn(value) })],
  hyperlink: [s => s.hyperlink ? { type: 'URL', value: s.hyperlink } : null, link => ({ hyperlink: link ? link.value : null })],
}
const ONLY_READ = { fontWeight: s => weightOf(s.fontStyle), textStyleId: s => s.textStyle ?? '', fillStyleId: s => s.fillStyle ?? '', listOptions: null, indentation: null }
const upper = name => name[0].toUpperCase() + name.slice(1)

/** Pieces of a text that look the same all through, with everything they have. */
function pieces(id, from = 0, to = Infinity) {
  const { characters, styledRanges = [], ...base } = read(id), end = Math.min(to, characters.length), out = []
  const add = (start, stop, style) => { const a = Math.max(start, from), b = Math.min(stop, end); if (a < b) out.push({ start: a, end: b, style }) }
  let at = 0
  for (const { start, end: stop, ...own } of styledRanges) { add(at, start, base); add(start, stop, { ...base, ...own }); at = stop }
  add(at, characters.length, base)
  return out.length ? out : [{ start: from, end: from, style: base }]
}

function common(id, name, from, to) {
  const values = pieces(id, from, to).map(({ style }) => (PARTS[name]?.[0] ?? ONLY_READ[name])(style))
  return values.every(value => same(value, values[0])) ? values[0] : mixed
}

function range(node, start, end) {
  const { length } = node.characters
  if (!Number.isInteger(start) || !Number.isInteger(end) || start < 0 || end > length || start >= end) throw RangeError(`the range ${start} to ${end} is not within the ${length} characters`)
}

const all = {}
for (const [name, [, into]] of Object.entries(PARTS)) {
  // The fills of a layer are known with its strokes.
  if (name !== 'fills') Object.defineProperty(all, name, { get() { return common(this.id, name) }, set(value) { write(this.id, into(value)) }, enumerable: true, configurable: true })
  all[`getRange${upper(name)}`] = function (start, end) { range(this, start, end); return common(this.id, name, start, end) }
  all[`setRange${upper(name)}`] = function (start, end, value) { range(this, start, end); call('set_text', { id: this.id, start, end, style: into(value) }) }
}
mix('text', all)

// Lists belong to whole lines.
function lines(id) {
  const { characters, lists } = read(id)
  let at = 0
  return characters.split('\n').map((text, i) => { const start = at; at += text.length + 1; return { start, end: at, ...lists?.[i] ?? { type: 'NONE', indent: 0 } } })
}
const reached = (id, start, end) => lines(id).filter(line => line.start < end && line.end > start)
function setLines(id, start, end, change) {
  write(id, { lists: lines(id).map(line => line.start < end && line.end > start ? change(line) : { type: line.type, indent: line.indent }) })
}
const commonOf = values => values.every(value => same(value, values[0])) ? values[0] : mixed

mix('text', {
  get fontWeight() { return common(this.id, 'fontWeight') },
  get hasMissingFont() { const used = new Set(pieces(this.id).map(({ style }) => style.fontFamily)); return call('get_fonts').used.some(font => font.missing && used.has(font.family)) },
  get textStyleId() { return read(this.id).textStyle ?? '' },
  set textStyleId(id) { write(this.id, { textStyle: id || null }) },
  async setTextStyleIdAsync(id) { this.textStyleId = id },
  insertCharacters(start, text) { call('set_text', { id: this.id, start, end: start, text }) },
  deleteCharacters(start, end) { range(this, start, end); call('set_text', { id: this.id, start, end, text: '' }) },
  getRangeAllFontNames(start, end) { range(this, start, end); return distinct(pieces(this.id, start, end).map(({ style }) => fontOut(style))) },
  getRangeFontWeight(start, end) { range(this, start, end); return common(this.id, 'fontWeight', start, end) },
  getRangeListOptions(start, end) { range(this, start, end); return commonOf(reached(this.id, start, end).map(({ type }) => ({ type }))) },
  setRangeListOptions(start, end, { type }) { range(this, start, end); setLines(this.id, start, end, line => ({ type, indent: type === 'NONE' ? 0 : Math.max(1, line.indent) })) },
  getRangeIndentation(start, end) { range(this, start, end); return commonOf(reached(this.id, start, end).map(({ indent }) => indent)) },
  setRangeIndentation(start, end, indent) { range(this, start, end); setLines(this.id, start, end, line => ({ type: line.type, indent })) },
  /** The text in pieces that have the same of everything in `fields`. */
  getStyledTextSegments(fields, start = 0, end = Infinity) {
    const { id, characters } = this, out = []
    const unknown = fields.find(name => !(name in PARTS) && !(name in ONLY_READ))
    if (unknown) throw Error(`a text has no segments of ${unknown}`)
    const cuts = lines(id).map(line => line.end), byLine = fields.some(name => ONLY_READ[name] === null)
    const parts = pieces(id, start, end).flatMap(piece => byLine ? split(piece, cuts) : [piece])
    for (const { start, end, style } of parts.filter(piece => piece.start < piece.end)) {
      const line = byLine && lines(id).find(line => line.start <= start && start < line.end)
      const has = Object.fromEntries(fields.map(name => [name, name === 'listOptions' ? { type: line.type } : name === 'indentation' ? line.indent : (PARTS[name]?.[0] ?? ONLY_READ[name])(style)]))
      const last = out.at(-1)
      if (last && fields.every(name => same(last[name], has[name]))) last.end = end
      else out.push({ start, end, ...has })
    }
    return out.map(({ start, end, ...has }) => ({ characters: characters.slice(start, end), start, end, ...has }))
  },
}, { characters: '', textAlignHorizontal: 'LEFT', textAlignVertical: 'TOP', textAutoResize: 'NONE', paragraphSpacing: 0, paragraphIndent: 0, textTruncation: 'DISABLED', maxLines: null, leadingTrim: 'NONE' })

const distinct = values => values.filter((value, i) => values.findIndex(other => same(other, value)) === i)
function split({ start, end, style }, cuts) {
  const inside = [start, ...cuts.filter(cut => cut > start && cut < end), end]
  return inside.slice(1).map((stop, i) => ({ start: inside[i], end: stop, style }))
}
