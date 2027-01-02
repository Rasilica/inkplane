// Runs the engine beside the page: answers commands and draws tiles.
const TILE = 512
// Most tiles drawn as one picture, along each side.
const BLOCK = 4
// Milliseconds of drawing before messages are looked at again.
const SLICE = 10
// A new zoom level is drawn once the zoom has rested this long, unless nothing is shown yet.
const REST = 70
// Avoid a second pass for small documents.
const DRAFT_BYTES = 64 * 1024 * 1024

let wasm, files = [], crash = '', saved = []
// Whether the page knows that a character is in none of its fonts.
let told = false
// A file is a File, or an object with all of its `data` from a page whose worker reads none.
const cut = (file, from, to) => file.data
  ? new Uint8Array(file.data, from, to - from)
  : new Uint8Array(new FileReaderSync().readAsArrayBuffer(file.slice(from, to)))
// Files of the documents in other tabs. The engine reads only for the one in sight.
const parked = new Map()
// Files of libraries, which stay open beside the document. The engine counts them from 2.
const books = []
const encoder = new TextEncoder(), decoder = new TextDecoder()
// Addresses above 2 GB arrive as negative numbers.
const bytes = (at, length) => new Uint8Array(wasm.memory.buffer, at >>> 0, length)

const host = {
  read(file, offset, at, length) {
    try {
      const part = cut(file < 2 ? files[file] : books[file - 2], offset, offset + length)
      if (part.byteLength !== length) return 0
      bytes(at, length).set(part)
      return 1
    } catch { return 0 }
  },
  write(at, length) { saved.push(new Blob([bytes(at, length).slice()])) },
  crashed(at, length) { crash = decoder.decode(bytes(at, length)) },
}

function give(data) {
  const at = wasm.input(data.length)
  bytes(at, data.length).set(data)
}

function result(status) {
  const data = bytes(wasm.out(), wasm.out_len())
  if (!status) throw Error(decoder.decode(data))
  return data
}

function ask(name, args) {
  give(encoder.encode(name + '\n' + (args === undefined ? '' : JSON.stringify(args))))
  return JSON.parse(decoder.decode(result(wasm.ask())))
}

/** Tell the page once when something shown needs another font. */
function lack() {
  if (told || !wasm?.lacks()) return
  told = true
  postMessage({ type: 'lacks' })
}

// ── Tiles ────────────────────────────────────────────────────────────────

// Tiles the page holds, by key. The oldest come first.
const held = new Map()
let page = '', view = null, wanted = [], level = 0, restless = 0, pumping = false
let brush, brushInk, drafting = false
// What the numbers of the document's colors mean, as a canvas calls it.
let colorSpace = 'srgb'

function key(level, i, j) { return level + '/' + i + '/' + j }

function paint(x, y, width, height, draw = wasm.draw) {
  result(draw(level, x / level, y / level, width, height))
  const pixels = new ImageData(new Uint8ClampedArray(wasm.memory.buffer, wasm.out() >>> 0, width * height * 4).slice(), width, height, { colorSpace })
  if (!brush || brush.width !== width || brush.height !== height) {
    brush = new OffscreenCanvas(width, height)
    brushInk = brush.getContext('2d', { colorSpace })
  }
  brushInk.putImageData(pixels, 0, 0)
  return brush.transferToImageBitmap()
}

function visible(i, j) {
  return i * TILE < view.x1 && (i + 1) * TILE > view.x0 && j * TILE < view.y1 && (j + 1) * TILE > view.y0
}

function plan() {
  generation++
  warming = false
  if (!view || !level) return
  drafting = !held.size && files.some(file => file.size >= DRAFT_BYTES) && !!wasm.draw_draft
  const middle = [(view.x0 + view.x1) / 2 / TILE - .5, (view.y0 + view.y1) / 2 / TILE - .5]
  wanted = []
  for (let j = Math.floor(view.y0 / TILE); j * TILE < view.y1; j++)
    for (let i = Math.floor(view.x0 / TILE); i * TILE < view.x1; i++)
      if (held.get(key(level, i, j)) !== true) wanted.push([i, j, Math.hypot(i - middle[0], j - middle[1])])
  wanted.sort((a, b) => b[2] - a[2])
  pump()
}

// Only the compiled code and one compressed picture cross the worker boundary.
function decoderThread() {
  let instance
  onmessage = async ({ data }) => {
    if (data.module) {
      const host = { read: () => 0, write() {}, crashed() {} }
      instance = WebAssembly.instantiate(data.module, { host }).catch(() => null)
      return
    }
    const api = (await instance)?.exports
    if (!api) return postMessage(null)
    const at = api.input(data.length)
    new Uint8Array(api.memory.buffer, at >>> 0, data.length).set(data)
    if (!api.decode_job()) return postMessage(null)
    const pixels = new Uint8Array(api.memory.buffer, api.out() >>> 0, api.out_len()).slice()
    postMessage(pixels, [pixels.buffer])
  }
}

let compiled, generation = 0, warming = false

async function decodePairs(helper, count) {
  const current = generation
  let timer
  try {
    for (let i = 0; i < count && current === generation; i += 2) {
      const data = result(wasm.image_job(i)).slice()
      const remote = new Promise((resolve, reject) => {
        timer = setTimeout(() => reject(Error('image timeout')), 1500)
        helper.onerror = event => { event.preventDefault(); reject(Error('image worker')) }
        helper.onmessage = event => resolve(event.data)
        helper.postMessage(data, [data.buffer])
      })
      if (i + 1 < count) {
        give(result(wasm.image_job(i + 1)).slice())
        give(result(wasm.decode_job()).slice())
        result(wasm.accept_job(i + 1))
      }
      const pixels = await remote
      clearTimeout(timer)
      if (current !== generation) break
      if (!pixels) throw Error('image decoder unavailable')
      give(pixels)
      result(wasm.accept_job(i))
    }
  } finally {
    clearTimeout(timer)
    helper.terminate()
  }
}

async function warmImages() {
  const width = Math.ceil(view.x1 - view.x0), height = Math.ceil(view.y1 - view.y0)
  if (globalThis.navigator?.hardwareConcurrency < 2 || globalThis.navigator?.deviceMemory <= 2) return
  if (width * height > 4000000 || width > 4096 || height > 4096) return
  const count = wasm.plan_images(level, view.x0 / level, view.y0 / level, width, height)
  if (count < 8) return
  const url = URL.createObjectURL(new Blob(['(' + decoderThread.toString() + ')()'], { type: 'text/javascript' }))
  try {
    const helper = new Worker(url)
    try { helper.postMessage({ module: compiled }) }
    catch (error) { helper.terminate(); throw error }
    await decodePairs(helper, count)
  } finally { URL.revokeObjectURL(url) }
}

function pump() {
  if (pumping) return
  pumping = true
  setTimeout(async () => {
    if (warming) {
      warming = false
      try { await warmImages() }
      catch { console.warn('Parallel image loading unavailable, continuing on the editor worker') }
    }
    pumping = false
    const start = performance.now()
    const wait = restless - start
    if (wait > 0) { setTimeout(pump, wait); return }
    const tiles = [], shift = []
    while (wanted.length && performance.now() - start < SLICE) {
      const { i, j, w, h, part } = block()
      const bitmap = paint(i * TILE, j * TILE, w * TILE, h * TILE, drafting ? wasm.draw_draft : wasm.draw)
      shift.push(bitmap)
      for (const [x, y] of part) {
        const name = key(level, x, y)
        tiles.push({ level, i: x, j: y, x: (i - x) * TILE, y: (j - y) * TILE, bitmap })
        held.delete(name)
        held.set(name, !drafting)
      }
    }
    // Draft tiles remain dirty. Yield to the window before decoding the full pictures.
    if (drafting && !wanted.length && tiles.length) {
      plan()
      warming = typeof Worker === 'function' && !!wasm.plan_images
    }
    lack()
    if (tiles.length) postMessage({ type: 'tiles', tiles, drop: evict(), done: wanted.length ? 0 : level }, shift)
    if (wanted.length) pump()
  })
}

// Take the next tiles to draw as one picture. Glass has to be worked out again for each picture
// and needs what lies around it, so tiles that show some are drawn together.
function block() {
  const [i, j] = wanted.at(-1)
  if (!wasm.margin(level, i * TILE / level, j * TILE / level, TILE, TILE)) return { i, j, w: 1, h: 1, part: [wanted.pop()] }
  const left = Math.floor(i / BLOCK) * BLOCK, top = Math.floor(j / BLOCK) * BLOCK
  const inside = ([x, y]) => x >= left && x < left + BLOCK && y >= top && y < top + BLOCK
  const part = wanted.filter(inside), xs = part.map(p => p[0]), ys = part.map(p => p[1])
  wanted = wanted.filter(p => !inside(p))
  const x = Math.min(...xs), y = Math.min(...ys)
  return { i: x, j: y, w: Math.max(...xs) - x + 1, h: Math.max(...ys) - y + 1, part }
}

// Forget the oldest tiles that are out of sight.
function evict() {
  const drop = [], most = 3 * Math.ceil((view.x1 - view.x0) / TILE + 1) * Math.ceil((view.y1 - view.y0) / TILE + 1)
  for (const name of held.keys()) {
    if (held.size <= most) break
    const [at, i, j] = name.split('/').map(Number)
    if (at === level && visible(i, j)) continue
    held.delete(name)
    drop.push(name)
  }
  // Once a level is complete the others are not needed.
  if (!wanted.length) for (const name of held.keys()) if (Number(name.split('/')[0]) !== level) { held.delete(name); drop.push(name) }
  return drop
}

// Draw what an edit changed right away, so outlines and pixels move together.
function repair(boxes) {
  if (!level || !view) return []
  if (boxes === 'all') {
    for (const name of held.keys()) held.set(name, false)
    plan()
    return []
  }
  if (!boxes.length) return []
  const parts = [], start = performance.now()
  for (const [name, fresh] of held) {
    const [at, i, j] = name.split('/').map(Number)
    let x0 = TILE, y0 = TILE, x1 = 0, y1 = 0
    for (const [x, y, w, h] of boxes) {
      const left = Math.max(0, Math.floor(x * at - i * TILE)), right = Math.min(TILE, Math.ceil((x + w) * at - i * TILE))
      const top = Math.max(0, Math.floor(y * at - j * TILE)), bottom = Math.min(TILE, Math.ceil((y + h) * at - j * TILE))
      if (left >= right || top >= bottom) continue
      x0 = Math.min(x0, left); x1 = Math.max(x1, right); y0 = Math.min(y0, top); y1 = Math.max(y1, bottom)
    }
    if (x0 >= x1) continue
    if (!fresh || at !== level || !visible(i, j) || performance.now() - start > 60) { held.set(name, false); continue }
    parts.push({ level, i, j, x: x0, y: y0, bitmap: paint(i * TILE + x0, j * TILE + y0, x1 - x0, y1 - y0) })
  }
  plan()
  return parts
}

// ── Messages ─────────────────────────────────────────────────────────────

const READS = new Set(['commands', 'pick', 'boxes', 'labels', 'links', 'rows', 'reveal', 'open', 'caret', 'caret_at', 'caret_step', 'state', 'page_box', 'siblings', 'play', 'play_pointer', 'play_scroll', 'play_delay', 'play_back', 'play_stop'])
const OPENS = new Set(['switch_tab', 'open', 'open_design', 'open_svg', 'open_drawing', 'blank', 'share_load'])
// Actions after which the document can look different.
const CHANGES = new Set([...OPENS, 'font', 'share_receive', 'share_resume', 'script_take'])
const isRead = name => READS.has(name) || /^(get|query|inspect|render|export|copy)_/.test(name)

// Sharing: a step answers with a note and messages for the room.
function sent(data) {
  const parts = [], lengths = new DataView(data.buffer, data.byteOffset)
  for (let at = 0; at < data.length;) {
    const length = lengths.getUint32(at, true)
    parts.push(data.slice(at + 4, at + 4 + length))
    at += 4 + length
  }
  return { note: JSON.parse(decoder.decode(parts[0])), messages: parts.slice(1) }
}

function step(name, data = new Uint8Array()) {
  const head = encoder.encode(name + '\n'), all = new Uint8Array(head.length + data.length)
  all.set(head)
  all.set(data, head.length)
  give(all)
  return result(wasm.share())
}

/** The answer of opening a file. Most of what can be wrong with one means nothing to a person. */
function opened(status) {
  try { return result(status) } catch (error) { throw Error('cannot open the file: ' + error.message) }
}

// WASM reads pictures lazily by file number, including after a failed reload.
function readDocument({ from, over }, open) {
  const old = files
  files = over ? [over, from] : [from]
  try {
    const value = open(files[0].size, over ? from.size : 0)
    reset()
    return value
  } catch (error) { files = old; throw error }
}

const actions = {
  async start({ module, token }) {
    compiled = module
    wasm = (await WebAssembly.instantiate(module, { host })).exports
    give(encoder.encode(token))
    result(wasm.start())
    try { cut(new Blob(['a']), 0, 1) } catch { return { readsFiles: false } }
  },
  font({ data }) { give(new Uint8Array(data)); result(wasm.font()); told = false; return { changed: true } },
  /** Put the document in sight away as tab `from` and show the one of tab `to`, or an empty one. */
  switch_tab({ from, to }) {
    result(wasm.switch_tab(from, to))
    parked.set(from, files)
    files = parked.get(to) ?? []
    parked.delete(to)
    reset()
  },
  close_tab({ key }) { result(wasm.close_tab(key)); parked.delete(key) },
  blank() { result(wasm.blank()); files = []; reset() },
  open_svg({ from, name }) {
    give(encoder.encode(name))
    readDocument({ from }, size => opened(wasm.open_svg(size)))
    files = []
  },
  /** Open a file of another program. Gives what could not be kept. */
  open_drawing({ from, name }) {
    give(encoder.encode(name))
    const lost = readDocument({ from }, size => JSON.parse(decoder.decode(opened(wasm.open_drawing(size)))))
    files = []
    return lost
  },
  /** Open a document of the first Inkplane. */
  open_design({ document }) { give(encoder.encode(document)); opened(wasm.open_design()); files = []; reset() },
  /** Open a file. `over` holds only what changed since `from`. */
  open(source) { readDocument(source, (size, base) => opened(wasm.open(size, base))) },
  /** Read from this copy of the file that is open, which stays as it is when the one on disk changes. */
  own({ from }) {
    const now = files.at(-1)
    if (now?.size === from.size && now.name === from.name && now.lastModified === from.lastModified) files = [...files.slice(0, -1), from]
  },
  save({ thumbnail, light }) {
    saved = []
    give(new Uint8Array(thumbnail ?? 0))
    result(wasm.save(light ? 1 : 0))
    const parts = saved
    saved = []
    return new Blob(parts, { type: 'application/zip' })
  },
  /** Open a library from a file or a document of the first Inkplane. */
  open_library({ name, from, document }) {
    give(encoder.encode(from ? name : name + '\n' + document))
    if (from) books.push(from)
    opened(wasm.open_library(books.length + 1, from?.size ?? 0, 0))
  },
  close_library({ name }) { give(encoder.encode(name)); result(wasm.close_library()) },
  thumbnail({ id, side, library }) { give(encoder.encode(library ? id + '\n' + library : id)); return new Blob([result(wasm.thumbnail(side)).slice()], { type: 'image/png' }) },
  /** What a design of the first Inkplane looks like. */
  preview({ document, side }) { give(encoder.encode(document)); return new Blob([result(wasm.preview(side)).slice()], { type: 'image/png' }) },
  image({ hash }) { give(encoder.encode(hash)); return new Blob([result(wasm.image()).slice()]) },
  take_image({ data }) { give(new Uint8Array(data)); return JSON.parse(decoder.decode(result(wasm.take_image()))) },
  export({ args }) { give(encoder.encode(JSON.stringify(args))); return result(wasm.export()).slice().buffer },
  play_picture({ layer, zoom, t, seconds = -1 }) {
    const data = result(wasm.play_picture(layer, zoom, t, seconds)), [width, height] = new Uint32Array(data.slice(0, 8).buffer)
    return { width, height, pixels: data.slice(8).buffer }
  },
  /** One step of sharing, with JSON or bytes. */
  share({ name, data }) { return sent(step(name, data instanceof Uint8Array ? data : encoder.encode(JSON.stringify(data ?? null)))) },
  /** Take messages of the room, in their order. */
  share_receive({ messages }) {
    const all = { note: {}, messages: [] }
    for (const message of messages) {
      const { note, messages } = sent(step('receive', message))
      all.note = { ...all.note, ...note, events: [...(all.note.events ?? []), ...note.events] }
      all.messages.push(...messages)
    }
    return all
  },
  share_load(source) {
    return readDocument(source, (size, base) => sent(result(wasm.share_load(size, base, source.seq))))
  },
  /** The document as the room has it, and the changes the room does not have. */
  share_keep({ light }) {
    const pending = step('store').slice()
    saved = []
    result(wasm.save_shared(light ? 1 : 0))
    const file = new Blob(saved, { type: 'application/zip' })
    saved = []
    return { pending, file }
  },
  share_resume({ pending }) { return sent(step('resume', pending)) },
  /** What a copy of the document needs to make layers that fit into this one. */
  script_lend() { give(encoder.encode('lend\n')); return decoder.decode(result(wasm.script())) },
  /** Take what a script changed in such a copy, as one step. */
  script_take({ label, changes }) {
    const head = encoder.encode('take\n' + label.replaceAll('\n', ' ') + '\n'), all = new Uint8Array(head.length + changes.length)
    all.set(head)
    all.set(changes, head.length)
    give(all)
    return JSON.parse(decoder.decode(result(wasm.script())))
  },
  memory() { return wasm.memory.buffer.byteLength },
}

// The page drops its tiles by itself when it asks for another document.
function reset() {
  generation++
  warming = false
  held.clear()
  wanted = []
}

function look(next) {
  const was = level
  view = next
  level = next.level
  if (was && was !== level) restless = performance.now() + REST
  plan()
}

onmessage = async ({ data }) => {
  if (data.type === 'view') { look(data.view); return }
  const { id, name, args } = data
  try {
    const action = actions[name]
    const value = action ? await action.call(actions, args ?? {}) : ask(name, args)
    const answer = { type: 'answer', id, value }
    if (action ? CHANGES.has(name) : !isRead(name)) {
      answer.fresh = OPENS.has(name)
      const boxes = ask('damage')
      answer.state = ask('state')
      // Another page: nothing drawn so far can stay.
      if (answer.state.page !== page) { page = answer.state.page; reset(); plan(); answer.fresh = true }
      const space = answer.state.wide ? 'display-p3' : 'srgb', isOther = space !== colorSpace
      if (isOther) { colorSpace = space; brush = null }
      answer.tiles = repair(isOther ? 'all' : boxes)
    }
    // After a font the page may add the next one by itself, so it hears of the font first.
    if (name !== 'font') lack()
    postMessage(answer, (answer.tiles ?? []).map(t => t.bitmap))
    lack()
  } catch (error) {
    // A trap leaves the engine unusable; the page starts another one.
    const dead = error instanceof WebAssembly.RuntimeError
    postMessage({ type: 'answer', id, error: dead ? crash || String(error) : error.message, dead })
  }
}
