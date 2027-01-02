// A document without pixels: elements, events and the little of CSS selectors the window uses.
// It shows that the code of the window runs, not how the window looks.

const FLAGS = ['hidden', 'disabled', 'checked', 'draggable', 'selected', 'open', 'readOnly', 'spellcheck']
const TEXTS = ['type', 'title', 'id', 'className', 'placeholder', 'src', 'alt', 'name', 'min', 'max', 'step', 'pattern', 'inputMode', 'autocomplete', 'popover', 'href', 'download', 'accept', 'htmlFor', 'color', 'dir', 'lang']
const NUMBERS = ['tabIndex', 'width', 'height', 'maxLength', 'rows', 'colSpan', 'scrollTop', 'scrollLeft', 'multiple']
const HANDLERS = 'click dblclick contextmenu input change focus blur keydown keyup pointerdown pointermove pointerup pointercancel pointerenter pointerleave mouseenter mouseleave wheel dragstart dragover dragleave dragend drop toggle close load error scroll'.split(' ')
const ALIKE = { button: 'button', a: 'a', canvas: 'canvas' }
const camel = name => name.replace(/-(\w)/g, (_, c) => c.toUpperCase())

export class FakeEvent {
  constructor(type, init = {}) { Object.assign(this, { type, bubbles: true, defaultPrevented: false, isStopped: false, detail: 1, button: 0, clientX: 0, clientY: 0, timeStamp: performance.now(), key: '', code: '' }, init) }
  preventDefault() { this.defaultPrevented = true }
  stopPropagation() { this.isStopped = true }
}

class Target {
  listeners = {}
  addEventListener(type, f) { (this.listeners[type] ??= []).push(f) }
  removeEventListener(type, f) { this.listeners[type] = (this.listeners[type] ?? []).filter(g => g !== f) }
  dispatchEvent(event) {
    if (!(event instanceof FakeEvent)) event = new FakeEvent(event.type)
    event.target ??= this
    for (let at = this; at && !event.isStopped; at = event.bubbles ? at.parentNode ?? (at === globalThis.document ? globalThis.view : null) : null) {
      event.currentTarget = at
      at['on' + event.type]?.(event)
      for (const f of [...(at.listeners[event.type] ?? [])]) f.call(at, event)
    }
    return !event.defaultPrevented
  }
}

class Text extends Target { nodeType = 3; constructor(text) { super(); this.data = String(text) } get textContent() { return this.data } remove() { drop(this) } }
const drop = node => { const { parentNode: parent } = node; if (parent) { parent.childNodes = parent.childNodes.filter(n => n !== node); node.parentNode = null } }

const ink = new Proxy({}, { get: (own, key) => key === 'measureText' ? text => ({ width: text.length * 6 }) : key in own ? own[key] : /^create|^get/.test(key) ? () => ({ addColorStop() {}, data: new Uint8ClampedArray(4) }) : () => {} })

export class Element extends Target {
  childNodes = []; parentNode = null; attributes = {}; dataset = {}; isConnected = false
  style = { setProperty(key, value) { this[key] = value }, removeProperty(key) { delete this[key] } }
  constructor(tag) {
    super()
    this.tagName = tag.toUpperCase()
    for (const key of FLAGS) { let value = false; Object.defineProperty(this, key, { get: () => value, set: next => { value = !!next }, enumerable: true }) }
    for (const key of TEXTS) this[key] = ''
    for (const key of NUMBERS) this[key] = 0
    for (const type of HANDLERS) this['on' + type] = null
    this.localName = ALIKE[tag] ?? tag
    if (tag === 'canvas') this.getContext = () => ink
    if (tag === 'input' || tag === 'textarea') { this.value = ''; this.selectionStart = this.selectionEnd = 0 }
  }
  get value() { return this.tagName === 'SELECT' ? this.held ?? this.options[this.selectedIndex]?.value : this.held }
  set value(next) { this.held = this.tagName === 'OPTION' || this.tagName === 'SELECT' || next === null ? next ?? '' : String(next) }
  get options() { return this.querySelectorAll('option') }
  get selectedIndex() { return Math.max(0, this.held !== undefined ? this.options.findIndex(o => String(o.value) === String(this.held)) : this.options.findIndex(o => o.selected)) }
  get children() { return this.childNodes.filter(n => n instanceof Element) }
  get firstChild() { return this.childNodes[0] ?? null }
  get lastChild() { return this.childNodes.at(-1) ?? null }
  get firstElementChild() { return this.children[0] ?? null }
  get lastElementChild() { return this.children.at(-1) ?? null }
  get parentElement() { return this.parentNode }
  get textContent() { return this.childNodes.map(n => n.textContent).join('') }
  set textContent(text) { this.replaceChildren(...(text === '' ? [] : [text])) }
  get classList() {
    const el = this, all = () => el.className.split(' ').filter(Boolean)
    return { contains: name => all().includes(name), add(...names) { el.className = [...new Set([...all(), ...names])].join(' ') }, remove(...names) { el.className = all().filter(n => !names.includes(n)).join(' ') }, toggle(name, on = !all().includes(name)) { this[on ? 'add' : 'remove'](name); return on } }
  }
  #place(nodes, index = this.childNodes.length) {
    const added = nodes.map(n => n instanceof Target ? n : new Text(n))
    added.forEach(drop)
    this.childNodes = this.childNodes.toSpliced(index, 0, ...added)
    for (const node of added) { node.parentNode = this; if (this.isConnected) connect(node, true) }
  }
  append(...nodes) { this.#place(nodes) }
  prepend(...nodes) { this.#place(nodes, 0) }
  replaceChildren(...nodes) { for (const n of this.childNodes) { n.parentNode = null; connect(n, false) } this.childNodes = []; this.#place(nodes) }
  after(...nodes) { const { parentNode: parent } = this; parent.#place(nodes, parent.childNodes.indexOf(this) + 1) }
  replaceWith(...nodes) { const { parentNode: parent } = this, at = parent.childNodes.indexOf(this); drop(this); connect(this, false); parent.#place(nodes, at) }
  remove() { drop(this); connect(this, false) }
  contains(node) { for (let at = node; at; at = at.parentNode) if (at === this) return true; return false }
  setAttribute(key, value) {
    this.attributes[key] = String(value)
    if (key.startsWith('data-')) this.dataset[camel(key.slice(5))] = String(value)
    else if (key === 'class') this.className = value
    else if (FLAGS.includes(key)) this[key] = true
    else if (TEXTS.includes(key) || key === 'value') this[key] = value
  }
  getAttribute(key) { return this.attributes[key] ?? null }
  removeAttribute(key) { delete this.attributes[key]; if (key.startsWith('data-')) delete this.dataset[camel(key.slice(5))] }
  matches(selector) { return selector.split(/,\s*/).some(one => fits(this, one.trim().split(/\s+/))) }
  closest(selector) { for (let at = this; at instanceof Element; at = at.parentNode) if (at.matches(selector)) return at; return null }
  querySelectorAll(selector) { return this.children.flatMap(el => [...(el.matches(selector) ? [el] : []), ...el.querySelectorAll(selector)]) }
  querySelector(selector) { return this.querySelectorAll(selector)[0] ?? null }
  focus() { if (document.activeElement === this) return; document.activeElement?.blur?.(); document.activeElement = this; this.dispatchEvent(new FakeEvent('focus', { bubbles: false })) }
  blur() { if (document.activeElement !== this) return; document.activeElement = document.body; this.dispatchEvent(new FakeEvent('blur', { bubbles: false })) }
  select() { this.focus(); this.setSelectionRange(0, (this.value ?? '').length) }
  setSelectionRange(start, end, way = 'none') { Object.assign(this, { selectionStart: start, selectionEnd: end, selectionDirection: way }) }
  click() {
    // What is outside an open modal dialog cannot be clicked.
    const modal = document.querySelectorAll('dialog[open]').findLast(el => el.isModal)
    if (this.disabled || (modal && this.isConnected && !modal.contains(this))) return
    if (this.type !== 'file') { this.dispatchEvent(new FakeEvent('click')); return }
    if (!this.isConnected) throw new Error('WebKit loses the answer of a file input outside the page')
    this.files = asked.files?.(this.accept) ?? []
    this.dispatchEvent(new FakeEvent(this.files.length ? 'change' : 'cancel'))
  }
  getBoundingClientRect() { return { left: 0, top: 0, right: this.clientWidth, bottom: this.clientHeight, width: this.clientWidth, height: this.clientHeight, x: 0, y: 0 } }
  get clientWidth() { return 900 } get clientHeight() { return 700 } get offsetWidth() { return 200 } get offsetHeight() { return 28 } get offsetTop() { return 0 }
  setPointerCapture() {} releasePointerCapture() {} scrollIntoView() {} scrollTo() {}
  animate() { return { finished: Promise.resolve(), cancel() {} } }
  showPopover() { this.isShown = true } hidePopover() { this.isShown = false }
  showModal() { this.show(); this.isModal = true } show() { this.open = true; this.setAttribute('open', '') }
  close() { if (!this.open) return; this.open = this.isModal = false; this.removeAttribute('open'); this.dispatchEvent(new FakeEvent('close', { bubbles: false })) }
}

function connect(node, on) { if (!(node instanceof Element)) return; node.isConnected = on; node.onConnected?.(on); if (!on && globalThis.document?.activeElement === node) document.activeElement = document.body; for (const child of node.childNodes) connect(child, on) }

/** Compound selectors with a tag, #id, .class, [name="value"], :popover-open and :not(:disabled), and what they stand in. */
function fits(el, parts) {
  const [tag, id, classes, attributes, isOn] = [parts.at(-1).match(/^[\w-]+/)?.[0], parts.at(-1).match(/#([\w-]+)/)?.[1], [...parts.at(-1).replace(/\[[^\]]*\]/g, '').matchAll(/\.([\w-]+)/g)].map(m => m[1]), [...parts.at(-1).matchAll(/\[([\w-]+)(?:="([^"]*)")?\]/g)], parts.at(-1).includes(':not(:disabled)')]
  const has = ([, key, value]) => { const own = key.startsWith('data-') ? el.dataset[camel(key.slice(5))] : el.attributes[key]; return own !== undefined && (value === undefined || own === value.replace(/\\/g, '')) }
  if ((tag && tag !== el.localName) || (id && el.id !== id) || !classes.every(c => el.classList.contains(c)) || !attributes.every(has) || (isOn && el.disabled) || (parts.at(-1).includes(':popover-open') && !el.isShown)) return false
  if (parts.length < 2) return true
  for (let at = el.parentNode; at instanceof Element; at = at.parentNode) if (fits(at, parts.slice(0, -1))) return true
  return false
}

let asked = {}
const EMPTY = new Set(['meta', 'link', 'input', 'br', 'hr', 'img', 'path'])
/** The elements of a page written by hand. */
function parse(html, root) {
  let at = root
  for (const [, comment, closing, tag, rest, text] of html.matchAll(/(<!--[\s\S]*?-->|<!doctype[^>]*>)|<(\/?)([\w-]+)((?:\s+[\w-]+(?:=(?:"[^"]*"|[^\s>]+))?)*)\s*\/?>|([^<]+)/gi)) {
    if (comment) continue
    if (text !== undefined) { if (text.trim()) at.append(text); continue }
    if (closing) { while (at !== root && at.localName !== tag) at = at.parentNode; at = at === root ? root : at.parentNode; continue }
    if (tag === 'html' || tag === 'body') continue
    const el = new Element(tag)
    for (const [, key, quoted, plain] of rest.matchAll(/([\w-]+)(?:=(?:"([^"]*)"|([^\s>]+)))?/g)) el.setAttribute(key, quoted ?? plain ?? '')
    at.append(el)
    if (!EMPTY.has(tag)) at = el
  }
}

/** Put a page into the globals the window uses. `answers` are what the user says to confirm, prompt and files. */
export function openPage(html, answers = {}) {
  asked = answers
  const view = globalThis.view = new Target(), body = new Element('body'), root = new Element('html')
  root.isConnected = true
  root.append(body)
  parse(html, body)
  const document = Object.assign(new Target(), {
    documentElement: root, body, activeElement: body, hidden: false, title: '', parentNode: null,
    createElement: tag => new Element(tag), createElementNS: (_, tag) => new Element(tag),
    getElementById: id => root.querySelector('#' + id), querySelector: s => root.querySelector(s), querySelectorAll: s => root.querySelectorAll(s),
  })
  root.parentNode = document
  const storage = () => { const store = {}; return Object.defineProperties(store, { getItem: { value: key => store[key] ?? null }, setItem: { value: (key, value) => { store[key] = String(value) } }, removeItem: { value: key => { delete store[key] } } }) }
  const given = {
    document, Node: Target, Element, CustomEvent: FakeEvent, localStorage: storage(), sessionStorage: storage(), innerWidth: 1280, innerHeight: 800, devicePixelRatio: 1,
    location: answers.location ?? { href: 'file:///Inkplane.html', search: '', origin: 'null' }, CSS: { escape: text => text }, matchMedia: () => ({ matches: false }),
    requestAnimationFrame: f => setTimeout(() => f(performance.now()), 4), cancelAnimationFrame: clearTimeout, getSelection: () => ({ anchorNode: null, removeAllRanges() {} }),
    addEventListener: (type, f) => view.addEventListener(type, f), removeEventListener: (type, f) => view.removeEventListener(type, f),
    ResizeObserver: class { constructor(f) { this.f = f } observe() { setTimeout(() => this.f([])) } disconnect() {} },
    IntersectionObserver: class { constructor(f) { this.f = f } observe(target) { setTimeout(() => this.f([{ target, isIntersecting: true }])) } unobserve() {} disconnect() {} },
    ClipboardItem: class { constructor(items) { this.items = items; this.types = Object.keys(items) } async getType(type) { return this.items[type] } },
    confirm: answers.confirm ?? (() => true), prompt: answers.prompt ?? ((_, value) => value),
    OffscreenCanvas: class { constructor(width, height) { Object.assign(this, { width, height }) } getContext() { return ink } },
    ImageData: class { constructor(data, width, height) { Object.assign(this, { data, width, height }) } },
  }
  for (const [key, value] of Object.entries(given)) Object.defineProperty(globalThis, key, { value, configurable: true, writable: true })
  let held = []
  Object.defineProperty(globalThis, 'navigator', { configurable: true, value: { platform: answers.platform ?? 'MacIntel', clipboard: { write: async items => { held = items }, read: async () => held, writeText: async text => { held = [new given.ClipboardItem({ 'text/plain': new Blob([text]) })] } } } })
  return document
}
