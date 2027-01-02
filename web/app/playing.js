// Controls in the player: the keyboard, what someone types and where they are. The engine decides
// what a key or a text does. A text box nobody sees takes the typing, so that every input method works.
import { h, t } from './dom.js'

const MOVES = new Set(['ArrowUp', 'ArrowDown', 'ArrowLeft', 'ArrowRight', 'Home', 'End', 'PageUp', 'PageDown'])
const isButton = el => !!el.closest?.('button,select')

/**
 * `send(command, args)` asks the engine, shows what changed and gives the new state.
 * `leave(back)` moves the focus on to the buttons of the player.
 */
export function playControls({ box, stage, send, leave }) {
  const input = h('textarea.typing', { tabIndex: -1, 'aria-label': t('입력'), autocomplete: 'off', autocapitalize: 'off', spellcheck: false })
  const marks = h('div.marks', { 'aria-hidden': 'true' })
  let now = null, isComposing = false, isWaiting = false, isTurnedBack = false, isQuiet = false, drawn = ''
  box.append(input)
  /** Take the focus off a field or a button without going to the first control. */
  const rest = () => { isQuiet = true; stage.focus({ preventScroll: true }); isQuiet = false }

  /** Send the text and the caret as they are when it is their turn. */
  const typed = () => {
    if (isWaiting) return
    isWaiting = true
    send(() => {
      isWaiting = false
      return now?.focus?.text ? ['play_type', { text: input.value, start: input.selectionStart, end: input.selectionEnd }] : null
    })
  }
  input.addEventListener('input', typed)
  input.addEventListener('compositionstart', () => { isComposing = true })
  input.addEventListener('compositionend', () => { isComposing = false; typed() })
  const selected = () => {
    const text = now?.focus?.text
    if (text && document.activeElement === input && !isComposing && (input.selectionStart !== text.start || input.selectionEnd !== text.end)) typed()
  }
  document.addEventListener('selectionchange', selected)

  // The stage is the last stop of the window; the controls begin and end there.
  stage.addEventListener('focus', () => { if (!isQuiet && now?.stops && !now.focus) send('play_key', { key: 'Tab', back: isTurnedBack }) })
  stage.addEventListener('pointerdown', () => { if (document.activeElement !== input) rest() }, true)
  // The text box keeps the focus while someone clicks into a field.
  stage.addEventListener('mousedown', event => event.preventDefault())

  /** Whether the controls take a key. `otherwise` runs when it meant nothing to them. */
  function key(event, otherwise) {
    isTurnedBack = event.shiftKey
    if (!now || isButton(event.target) && event.key !== 'Escape') return false
    const { key } = event, text = now.focus?.text
    const isTaken = key === 'Tab' || key === 'Escape' && (now.focus || now.open) || now.focus && (text ? key === 'Enter' && !text.many || key.startsWith('Page') || now.focus.kind === 'NUMBER_FIELD' && /^Arrow(Up|Down)$/.test(key) : key === ' ' || key === 'Enter' || MOVES.has(key))
    if (!isTaken || event.isComposing) return !!text
    event.preventDefault()
    const { shiftKey } = event
    send('play_key', { key, back: shiftKey }, ({ handled }) => { if (handled) return; if (key === 'Tab') leave(shiftKey); else if (!text) otherwise() })
    return true
  }

  const at = ([x, y, width, height], scale, more = 0) => ({ left: x * scale - more + 'px', top: y * scale - more + 'px', width: width * scale + 2 * more + 'px', height: height * scale + 2 * more + 'px' })

  function draw(controls, screen, scale) {
    now = controls
    stage.style.cursor = now?.cursor ?? ''
    stage.tabIndex = now?.stops ? 0 : -1
    const focus = now?.focus, text = focus?.text
    const next = JSON.stringify([focus, scale])
    if (next !== drawn || marks.parentNode !== screen) paint(focus, screen, scale)
    drawn = next
    if (!text) {
      if (document.activeElement === input) rest()
      return
    }
    const place = screen.getBoundingClientRect(), [x, y, , height] = text.caret ?? focus.box
    Object.assign(input.style, { left: place.left + x * scale + 'px', top: place.top + y * scale + 'px', height: height * scale + 'px', fontSize: height * scale * .8 + 'px' })
    // What was typed since is newer than this answer.
    if (!isComposing && !isWaiting) {
      if (input.value !== text.value) input.value = text.value
      if (input.selectionStart !== text.start || input.selectionEnd !== text.end) input.setSelectionRange(text.start, text.end)
    }
    if (document.activeElement !== input) input.focus({ preventScroll: true })
  }

  function paint(focus, screen, scale) {
    const text = focus?.text
    marks.replaceChildren(...[
      focus?.seen && h('i.ring', { style: at(focus.box, scale, 3) }),
      ...(text?.covered ?? []).map(area => h('i.covered', { style: at(area, scale) })),
      text?.caret && text.start === text.end && h('i.caret', { style: { ...at(text.caret, scale), width: '2px' } }),
    ].filter(Boolean))
    screen.append(marks)
  }

  return { key, draw, isBusy: () => !!(now?.focus || now?.open), stop: () => document.removeEventListener('selectionchange', selected) }
}
