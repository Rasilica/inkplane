// Small helpers for building the window.
import { explain } from './explain.js'

const words = globalThis.WORDS ?? {}
export const english = new URLSearchParams(globalThis.location?.search ?? '').get('lang') === 'en'

/** Korean is the text in the source; English comes from the list in en.json. */
export const t = (text, ...values) => (english ? words[text] ?? text : text).replace(/\{(\d)\}/g, (_, i) => values[i])

export const $ = id => document.getElementById(id)

/** Make an element: h('button.primary', { onclick }, 'text', child). */
export function h(tag, props = {}, ...children) {
  const [name, ...classes] = tag.split('.')
  const el = document.createElement(name)
  if (classes.length) el.className = classes.join(' ')
  if (props === null || typeof props !== 'object' || props instanceof Node || Array.isArray(props)) { children.unshift(props); props = {} }
  for (const [key, value] of Object.entries(props)) {
    if (value === undefined || value === null) continue
    if (key === 'style' && typeof value === 'object') Object.assign(el.style, value)
    else if (key in el && !key.startsWith('aria') && key !== 'list') el[key] = value
    else if (value !== false) el.setAttribute(key, value === true ? '' : value)
  }
  el.append(...children.flat(3).filter(child => child !== null && child !== undefined && child !== false))
  return el
}

const icons = globalThis.ICONS ?? {}
const drawn = new Map()

/** Lines of a Lucide icon, kept as points in a 240 grid. */
export function iconPath(name) {
  if (drawn.has(name)) return drawn.get(name)
  const data = atob(icons[name] ?? ''), lines = []
  let i = 0
  const at = () => ((data.charCodeAt(i++) - 6) / 10).toFixed(1)
  while (i < data.length) lines.push(Array.from({ length: data.charCodeAt(i++) }, () => at() + ' ' + at()).join('L'))
  const path = lines.map(line => 'M' + line).join('')
  drawn.set(name, path)
  return path
}

export function icon(name, size = 16) {
  const svg = document.createElementNS('http://www.w3.org/2000/svg', 'svg')
  for (const [key, value] of Object.entries({ viewBox: '0 0 24 24', width: size, height: size, fill: 'none', stroke: 'currentColor', 'stroke-width': 1.7, 'stroke-linecap': 'round', 'stroke-linejoin': 'round', 'aria-hidden': 'true' })) svg.setAttribute(key, value)
  const path = document.createElementNS('http://www.w3.org/2000/svg', 'path')
  path.setAttribute('d', iconPath(name))
  svg.append(path)
  return svg
}

export const iconButton = (name, label, onclick, props = {}) => h('button.icon', { type: 'button', title: label, 'aria-label': label, onclick, ...props }, icon(name))

let hiding
/** Say something for a moment. Errors stay longer. */
export function say(text, bad = false) {
  const el = $('notice')
  el.textContent = text
  el.classList.toggle('bad', bad)
  el.hidden = false
  // Shown again, it stands over a dialog that was opened since.
  el.popover = 'manual'
  el.hidePopover()
  el.showPopover()
  clearTimeout(hiding)
  hiding = setTimeout(unsay, bad ? 7000 : 2600)
}

/** Take away what was said last. */
export function unsay() {
  clearTimeout(hiding)
  const el = $('notice')
  if (!el.hidden) el.hidePopover()
  el.hidden = true
}

/** An error in the language of the window. */
export const why = error => english ? t(error.message) : explain(error.message)

/** Run something that may fail and show why. */
export async function attempt(work) {
  try { return await work() } catch (error) { console.warn(error); say(why(error), true) }
}

/** Where a menu or picker goes. Outside an open dialog it would be seen but could not be clicked. */
export const topmost = () => [...document.querySelectorAll('dialog[open]')].at(-1) ?? document.body

/** A menu at a point or below an element. Items are [text, action, shortcut, off] or null for a line. */
export function menu(at, items) {
  document.querySelector('.menu')?.remove()
  const box = h('div.menu', { popover: 'auto', role: 'menu' })
  for (const item of items) {
    if (!item) { box.append(h('hr')); continue }
    const [text, action, shortcut, off] = item
    box.append(h('button', { type: 'button', role: 'menuitem', disabled: !!off, onclick: () => { box.remove(); action() } }, h('span', text), shortcut && h('kbd', shortcut)))
  }
  topmost().append(box)
  const area = at instanceof Element ? at.getBoundingClientRect() : { left: at[0], bottom: at[1], right: at[0], top: at[1] }
  box.showPopover()
  box.style.left = Math.max(4, Math.min(area.left, innerWidth - box.offsetWidth - 4)) + 'px'
  box.style.top = Math.max(4, area.bottom + 4 + box.offsetHeight > innerHeight ? Math.max(4, area.top - box.offsetHeight - 4) : area.bottom + 4) + 'px'
  box.addEventListener('toggle', event => { if (event.newState === 'closed') box.remove() })
  box.addEventListener('keydown', event => {
    const all = [...box.querySelectorAll('button:not(:disabled)')], now = all.indexOf(document.activeElement)
    const step = { ArrowDown: 1, ArrowUp: -1 }[event.key]
    if (step) { event.preventDefault(); all[(now + step + all.length) % all.length]?.focus() }
  })
  box.querySelector('button:not(:disabled)')?.focus({ focusVisible: false })
}

/** Bytes kept as base64. */
export const bytesOf = text => Uint8Array.fromBase64 ? Uint8Array.fromBase64(text) : Uint8Array.from(atob(text), c => c.charCodeAt(0))
export const base64 = bytes => bytes.toBase64?.() ?? btoa(Array.from(bytes, b => String.fromCharCode(b)).join(''))
export function unzip(data) {
  const stream = new ReadableStream({ start(controller) {
    controller.enqueue(new Uint8Array(data))
    controller.close()
  } })
  return new Response(stream.pipeThrough(new DecompressionStream('gzip')), { headers: { 'content-type': 'application/wasm' } })
}
// Keep the gzip bytes for engine restarts and scripts.
export function takePacked(el) {
  el.remove()
  let bytes = new Uint8Array(Number(el.dataset.size))
  let offset = 0
  for (const node of el.childNodes) {
    if (node.nodeType !== 3) continue
    // A browser can split a text node inside a base64 quartet.
    if (node.data.length % 4) {
      const whole = bytesOf(el.textContent)
      if (whole.length !== bytes.length) throw Error('Incomplete resource')
      bytes = whole
      offset = whole.length
      break
    }
    if (bytes.setFromBase64) {
      const { read, written } = bytes.subarray(offset).setFromBase64(node.data)
      if (read !== node.data.length) throw Error('Invalid resource size')
      offset += written
    } else {
      const chunk = bytesOf(node.data)
      bytes.set(chunk, offset)
      offset += chunk.length
    }
  }
  if (offset !== bytes.length) throw Error('Incomplete resource')
  el.replaceChildren()
  return bytes.buffer
}

/** Something kept packed in the page. */
export const unpack = el => unzip(bytesOf(el.textContent).buffer)

/** The licences of the works of others in this file. */
export async function openNotices() {
  dialog(t('오픈소스 고지'), h('pre.notices', { tabIndex: 0 }, await unpack($('notices')).text())).classList.add('large')
}

/** A dialog that is removed when closed. */
export function dialog(title, ...content) {
  const box = h('dialog', { 'aria-label': title }, h('header', h('h2', title), iconButton('x', t('닫기'), () => box.close())), ...content)
  box.addEventListener('close', () => box.remove())
  box.addEventListener('click', event => { if (event.target === box) box.close() })
  document.body.append(box)
  box.showModal()
  return box
}

export const isMac = /Mac|iPhone|iPad/.test(globalThis.navigator?.platform ?? '')
export const command = event => isMac ? event.metaKey : event.ctrlKey

const SIGNS = isMac ? { Mod: '⌘', Shift: '⇧', Alt: '⌥', Ctrl: '⌃', Backspace: '⌫', Enter: '↩' } : { Mod: 'Ctrl' }
/** A shortcut as this computer writes it. */
export const shownKeys = keys => keys.split('+').map(k => SIGNS[k] ?? k).join(isMac ? '' : '+')

export function debounce(f, wait) {
  let timer
  return (...args) => { clearTimeout(timer); timer = setTimeout(() => f(...args), wait) }
}
