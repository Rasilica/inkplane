// Inputs of the panels.
import { h, icon, t } from './dom.js'
import { setLive } from './edits.js'

export const MIXED = Symbol('mixed')

/** Work out what someone typed into a number field: `12`, `10+4*2`, `50%`. Null when it is no number. */
export function calculate(text, scale = 1) {
  const parts = text.replace(/,/g, '.').match(/\d*\.?\d+(?:e-?\d+)?|[-+*/()%]/gi)
  if (!parts || parts.join('') !== text.replace(/,/g, '.').replace(/\s|°|px/g, '')) return null
  let i = 0
  const one = () => {
    const part = parts[i++]
    if (part === '-') return -one()
    if (part === '+') return one()
    let value = part === '(' ? sum() : Number(part)
    if (part === '(' && parts[i++] !== ')') return NaN
    if (parts[i] === '%') { i++; value = value / 100 * scale }
    return value
  }
  const product = () => { let v = one(); while (parts[i] === '*' || parts[i] === '/') v = parts[i++] === '*' ? v * one() : v / one(); return v }
  const sum = () => { let v = product(); while (parts[i] === '+' || parts[i] === '-') v = parts[i++] === '+' ? v + product() : v - product(); return v }
  const value = sum()
  return i === parts.length && Number.isFinite(value) ? value : null
}

const tidy = value => String(Math.round(value * 100) / 100)

/**
 * A number with a label that can be dragged. `set(value)` stores it; `live()` returns an object
 * with `set` and `end` for changes while dragging.
 */
export function numberField({ label, mark, value, set, live, min = -Infinity, max = Infinity, step = 1, suffix = '', key, empty, disabled }) {
  const shown = () => value === MIXED ? '' : value === undefined || value === null ? '' : tidy(value) + suffix
  const input = h('input', { type: 'text', inputMode: 'decimal', value: shown(), placeholder: value === MIXED ? t('혼합') : empty ?? '', 'aria-label': label, 'data-key': key ?? label, disabled: !!disabled, spellcheck: false, autocomplete: 'off' })
  const clamp = v => Math.min(max, Math.max(min, v))
  const commit = () => {
    if (input.value === shown()) return
    const next = input.value.trim() === '' && empty !== undefined ? null : calculate(input.value.replace(suffix, ''), 100)
    if (next === null && !(empty !== undefined && input.value.trim() === '')) { input.value = shown(); return }
    value = next === null ? null : clamp(next)
    input.value = shown()
    set(value)
  }
  input.addEventListener('focus', () => input.select())
  input.addEventListener('blur', commit)
  input.addEventListener('keydown', event => {
    event.stopPropagation()
    if (event.key === 'Enter') { commit(); input.select() }
    if (event.key === 'Escape') { input.value = shown(); input.blur() }
    const by = { ArrowUp: 1, ArrowDown: -1 }[event.key]
    if (!by || event.isComposing) return
    event.preventDefault()
    const now = calculate(input.value.replace(suffix, ''), 100)
    if (now === null) return
    value = clamp(Math.round((now + by * step * (event.shiftKey ? 10 : event.altKey ? .1 : 1)) * 1000) / 1000)
    input.value = shown()
    set(value)
  })
  const handle = h('span.mark', { title: label }, typeof mark === 'string' && mark.length > 2 ? icon(mark, 14) : mark ?? label)
  handle.addEventListener('pointerdown', event => {
    if (disabled || typeof value !== 'number') { input.focus(); return }
    event.preventDefault()
    handle.setPointerCapture(event.pointerId)
    const from = value, x = event.clientX
    let session = null
    handle.onpointermove = move => {
      const by = Math.round((move.clientX - x) / 2) * step * (move.shiftKey ? 10 : 1)
      if (!session && Math.abs(move.clientX - x) < 3) return
      if (!session) { session = live?.() ?? { set() {}, end() { set(value) } }; setLive(true) }
      value = clamp(Math.round((from + by) * 1000) / 1000)
      input.value = shown()
      session.set(value)
    }
    handle.onpointerup = handle.onpointercancel = end => {
      handle.onpointermove = handle.onpointerup = handle.onpointercancel = null
      setLive(false)
      if (session) session.end(end.type === 'pointerup'); else input.focus()
    }
  })
  return h('label.field', { 'aria-disabled': disabled ? 'true' : undefined }, handle, input)
}

/** A list of choices: [[value, label], ...]. */
export function selectField({ label, value, options, set, key, mark }) {
  const select = h('select', { 'aria-label': label, 'data-key': key ?? label, title: label })
  if (value === MIXED || !options.some(([v]) => v === value)) select.append(h('option', { value: '', disabled: true }, value === MIXED ? t('혼합') : String(value ?? '')))
  for (const [v, name] of options) select.append(h('option', { value: String(v) }, name))
  select.value = value === MIXED || value === undefined || value === null ? '' : String(value)
  if (select.selectedIndex < 0) select.selectedIndex = 0
  select.addEventListener('change', () => set(options.find(([v]) => String(v) === select.value)[0]))
  return h('label.field.choice', mark && h('span.mark', typeof mark === 'string' && mark.length > 2 ? icon(mark, 14) : mark), select)
}

/** Buttons of which one is on: [[value, icon, label], ...]. */
export function segments({ label, value, options, set }) {
  return h('div.segments', { role: 'radiogroup', 'aria-label': label }, options.map(([v, name, title]) =>
    h('button', { type: 'button', role: 'radio', title, 'aria-label': title, 'aria-checked': String(value === v), onclick: () => set(v) }, name.length > 2 ? icon(name, 15) : name)))
}

export function check(label, value, set) {
  const input = h('input', { type: 'checkbox', checked: value === true, indeterminate: value === MIXED })
  input.addEventListener('change', () => set(input.checked))
  return h('label.check', input, label)
}

export function textField({ label, value, set, key, placeholder, area }) {
  const input = h(area ? 'textarea' : 'input', { value: value === MIXED ? '' : value ?? '', placeholder: value === MIXED ? t('혼합') : placeholder ?? '', 'aria-label': label, 'data-key': key ?? label, spellcheck: false })
  const was = input.value
  input.addEventListener('keydown', event => { event.stopPropagation(); if (event.key === 'Enter' && !area && !event.isComposing) input.blur(); if (event.key === 'Escape') { input.value = was; input.blur() } })
  input.addEventListener('blur', () => { if (input.value !== was) set(input.value) })
  return h('label.field.text', input)
}

export const section = (title, actions, ...content) => h('section', title && h('div.title', h('h3', title), actions), ...content)
export const row = (...content) => h('div.row', ...content)
