// Typing in a text. A hidden field takes the keys, so input methods, dictation and the
// system's own shortcuts work; the engine says where the caret stands.
import { ask, latest, onState, state } from './link.js'
import { command, isMac, say, why } from './dom.js'
import { ACCENT, addPainter, marks, redraw } from './overlay.js'
import { toScreen, view } from './view.js'
import { addTopic } from './board.js'

let field, now = null, blink = 0, blinking, chain = Promise.resolve()

/** The text being typed in: { id, start, end }, or null. */
export const typing = () => now
const listeners = new Set()
export const onTyping = f => listeners.add(f)
const tell = () => { for (const f of listeners) f(now) }

const fail = error => { console.warn(error); say(why(error), true) }

function push(work) {
  chain = chain.then(work).catch(fail)
  return chain
}

/**
 * Type in a text. `owner` is the note, topic or line it belongs to: { id, kind, keeps }, where
 * `keeps` says that it stays without a text too.
 */
export async function beginText(id, { at, fresh, owner } = {}) {
  if (now) await endText()
  const node = await ask('get_node', { id })
  // Drawing the text began the step already.
  if (!fresh) await ask('gesture')
  now = { id, text: node.characters ?? '', start: 0, end: 0, backward: false, column: undefined, boxes: [], fresh, owner, paused: 0 }
  field.value = now.text
  field.focus({ preventScroll: true })
  if (at) {
    const { index } = await ask('caret_at', { id, at })
    field.setSelectionRange(index, index)
  } else field.setSelectionRange(0, now.text.length)
  marks.label = ''
  select()
  tell()
}

/** Write on a note, shape, topic or line, which is selected again in the end. */
export async function writeOn(id, { at, fresh = false, keeps } = {}) {
  const { text, kind, made } = await ask('write_on', { id })
  await ask('set_selection', { ids: [text] })
  await beginText(text, { at: made ? undefined : at, fresh: fresh || made, owner: { id, kind, keeps: keeps ?? kind !== 'CONNECTOR' } })
}

function releaseField() {
  now = null
  clearInterval(blinking)
  blinking = undefined
  clearTimeout(pause)
  field.blur()
}

/** Finish typing. A text left empty is taken away. */
export async function endText() {
  if (!now) return
  const { id, fresh, owner } = now, keeps = owner?.keeps
  releaseField()
  await chain
  marks.label = null
  const { characters } = await ask('get_node', { id }).catch(() => ({}))
  if (!characters && fresh && !keeps) await ask('gesture_end', { keep: false })
  else {
    await ask('gesture_end', { keep: true })
    // A topic goes with its words.
    if (characters === '' && !keeps) await ask('delete_node', { id: owner?.kind === 'TOPIC' ? owner.id : id })
  }
  if (owner && (!state.selection.length || state.selection.includes(id))) await ask('set_selection', { ids: [owner.id] }).catch(() => {})
  redraw()
  tell()
}

let pause
/** A rest in typing begins a new step of the history. */
function rest() {
  clearTimeout(pause)
  pause = setTimeout(() => { if (now && !field.composing) push(async () => { await ask('gesture_end', { keep: true }); await ask('gesture'); if (now) now.fresh = false }) }, 1200)
}

function input() {
  if (!now) return
  const old = now.text, next = field.value.replace(/\r\n?/g, '\n')
  let head = 0, tail = 0
  while (head < old.length && head < next.length && old[head] === next[head]) head++
  while (tail < old.length - head && tail < next.length - head && old[old.length - 1 - tail] === next[next.length - 1 - tail]) tail++
  // Never cut a character outside the basic plane in two.
  if (head && /[\ud800-\udbff]/.test(next[head - 1] ?? '')) head--
  if (tail && /[\udc00-\udfff]/.test(next[next.length - tail] ?? '')) tail--
  now.text = next
  const { id, style } = now, start = head, end = old.length - tail, text = next.slice(head, next.length - tail)
  if (start !== end || text) push(async () => {
    await ask('type_text', { id, start, end, text })
    if (style && text) await ask('type_text', { id, start, end: start + text.length, style })
  })
  now.style = undefined
  now.column = undefined
  rest()
  select()
}

const caret = latest(async () => {
  if (!now) return
  await chain
  const { id, start, end, backward } = now
  const shown = await ask('caret', { id, start, end, atStart: backward })
  if (!now) return
  Object.assign(now, { matrix: shown.matrix, caret: shown.caret, boxes: shown.boxes })
  // Candidate windows open beside the field, so it stands where the caret is.
  const [x, top, height] = shown.caret, [px, py] = project(shown.matrix, x, top + height)
  field.style.transform = `translate(${Math.round(Math.max(0, Math.min(px, view.width - 4)))}px, ${Math.round(Math.max(0, Math.min(py, view.height)) - 16)}px)`
  redraw()
})

function select() {
  if (!now) return
  now.start = field.selectionStart
  now.end = field.selectionEnd
  now.backward = field.selectionDirection === 'backward'
  blink = performance.now()
  if (now.start === now.end) blinking ??= setInterval(redraw, 265)
  else { clearInterval(blinking); blinking = undefined }
  caret()
  tell()
}

const project = ([a, b, c, d, e, f], x, y) => toScreen(a * x + c * y + e, b * x + d * y + f)

function paint(ink) {
  if (!now?.matrix) return
  const { matrix } = now
  ink.fillStyle = ACCENT + '55'
  for (const [x, y, w, h] of now.boxes) {
    ink.beginPath()
    for (const [px, py] of [[x, y], [x + w, y], [x + w, y + h], [x, y + h]]) ink.lineTo(...project(matrix, px, py))
    ink.fill()
  }
  if (now.start === now.end && (performance.now() - blink) % 1060 < 530) {
    const [x, top, height] = now.caret
    ink.strokeStyle = ACCENT
    ink.lineWidth = 1.5
    ink.beginPath()
    ink.moveTo(...project(matrix, x, top))
    ink.lineTo(...project(matrix, x, top + height))
    ink.stroke()
  }
}

// ── Keys and pointer ─────────────────────────────────────────────────────

function place(index, extend) {
  if (!now) return
  const anchor = extend ? (now.backward ? now.end : now.start) : index
  field.setSelectionRange(Math.min(anchor, index), Math.max(anchor, index), index < anchor ? 'backward' : 'forward')
  select()
}

function keydown(event) {
  // Saving is the one shortcut of the window that works while typing.
  if (!(command(event) && event.code === 'KeyS')) event.stopPropagation()
  if (!now || event.isComposing || event.keyCode === 229) return
  const step = { ArrowUp: 'UP', ArrowDown: 'DOWN', Home: 'LINE_START', End: 'LINE_END' }[event.key] ?? (isMac && event.metaKey ? { ArrowLeft: 'LINE_START', ArrowRight: 'LINE_END' }[event.key] : null)
  if (step && !(event.altKey || (event.metaKey && step.length < 5))) {
    event.preventDefault()
    push(async () => {
      if (!now) return
      const { index, x } = await ask('caret_step', { id: now.id, index: now.backward ? now.start : now.end, to: step, ...(now.column === undefined ? {} : { x: now.column }) })
      place(index, event.shiftKey)
      now.column = step.length < 5 ? x : undefined
    })
    return
  }
  if (event.key === 'Escape') { event.preventDefault(); endText(); return }
  const topic = now.owner?.kind === 'TOPIC' && !event.shiftKey && !command(event) && now.owner.id
  if (topic && (event.key === 'Enter' || event.key === 'Tab')) {
    event.preventDefault()
    const goesOn = event.key === 'Tab' && now.text.trim()
    endText().then(() => goesOn && addTopic({ to: topic })).catch(fail)
    return
  }
  // The place of a key counts, so that shortcuts work with the Hangul layout on.
  if (command(event) && /^Key[ZY]$/.test(event.code)) {
    event.preventDefault()
    push(async () => {
      const redo = event.code === 'KeyY' || event.shiftKey, { id } = now
      await ask(redo ? 'redo' : 'undo')
      const node = await ask('get_node', { id }).catch(() => null)
      if (!node) { releaseField(); marks.label = null; tell(); return }
      await ask('gesture')
      const at = Math.min(field.selectionEnd, node.characters?.length ?? 0)
      field.value = now.text = node.characters ?? ''
      field.setSelectionRange(at, at)
      select()
    })
    return
  }
  const kind = command(event) && { KeyB: 'bold', KeyI: 'italic', KeyU: 'underline' }[event.code]
  // It adds to the chain itself, so it waits for it outside.
  if (kind) { event.preventDefault(); chain.then(() => now && toggleStyle(kind)).catch(fail) }
  now.column = undefined
}

/** Make the selected characters bold, italic or underlined, or plain again. */
export async function toggleStyle(kind) {
  const { id, start } = now, node = await ask('get_node', { id }), found = { ...node, ...node.styledRanges?.find(r => r.start <= start && r.end > start) }
  if (kind === 'underline') return styleText({ textDecoration: found.textDecoration === 'UNDERLINE' ? 'NONE' : 'UNDERLINE' })
  if (kind === 'bold') return styleText({ fontWeight: /Bold|Black|Heavy/.test(found.fontStyle) ? 400 : 700 })
  const style = found.fontStyle ?? 'Regular'
  return styleText({ fontStyle: /Italic/.test(style) ? style.replace(/ ?Italic/, '') || 'Regular' : (style === 'Regular' ? '' : style + ' ') + 'Italic' })
}

/** Set the style of the selected characters, or of the ones typed next. */
export function styleText(style) {
  if (!now) return Promise.resolve()
  const { id, start, end } = now
  if (start === end && now.text) { now.style = { ...now.style, ...style }; field.focus({ preventScroll: true }); return Promise.resolve() }
  return push(async () => { await ask('type_text', { id, start, end: end || 0, style }); select() })
}

let clicks = 0, last = 0, dragging = null

/** Take a press on the text. Returns whether it was on it. */
export function textDown(event, point) {
  const item = state.outlines.find(o => o.id === now.id)
  if (!item) return false
  const [a, b, c, d, e, f] = item.matrix, det = a * d - b * c, x = point[0] - e, y = point[1] - f
  const u = (d * x - c * y) / det, v = (a * y - b * x) / det, slack = 6 / view.zoom
  if (u < -slack || v < -slack || u > item.size[0] + slack || v > item.size[1] + slack) return false
  event.preventDefault()
  clicks = event.timeStamp - last < 400 ? clicks + 1 : 1
  last = event.timeStamp
  field.focus({ preventScroll: true })
  dragging = null
  push(async () => {
    const { index } = await ask('caret_at', { id: now.id, at: point })
    if (clicks === 1) { place(index, event.shiftKey); dragging = event.shiftKey ? now.start : index; return }
    const [from, to] = clicks === 2 ? wordAt(now.text, index) : lineAt(now.text, index)
    field.setSelectionRange(from, to)
    select()
  })
  return true
}

export const textMove = latest(async point => {
  if (!now || dragging === null) return
  const { index } = await ask('caret_at', { id: now.id, at: point })
  if (!now || dragging === null) return
  field.setSelectionRange(Math.min(dragging, index), Math.max(dragging, index), index < dragging ? 'backward' : 'forward')
  select()
})

export function textUp() { textMove.rest().then(() => { dragging = null }) }

/** The word around an offset, as the language splits it. */
export function wordAt(text, index) {
  for (const { segment, index: at } of new Intl.Segmenter(undefined, { granularity: 'word' }).segment(text)) if (at + segment.length > index) return [at, at + segment.length]
  return [index, index]
}

export function lineAt(text, index) {
  const end = text.indexOf('\n', index)
  return [text.lastIndexOf('\n', index - 1) + 1, end < 0 ? text.length : end]
}

export function startText(element) {
  field = element
  addPainter(paint)
  field.addEventListener('input', input)
  field.addEventListener('compositionstart', () => { field.composing = true })
  field.addEventListener('compositionend', () => { field.composing = false; rest() })
  field.addEventListener('keydown', keydown)
  document.addEventListener('selectionchange', () => { if (now && document.activeElement === field && (field.selectionStart !== now.start || field.selectionEnd !== now.end)) select() })
  onState((next, before) => { if (now && next.version !== before.version) caret() })
}
