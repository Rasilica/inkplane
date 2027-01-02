// The page's side of the engine worker.
import { dropTiles, takeTiles } from './tiles.js'

let worker, decoder, next = 0, waiting = new Map(), parts = null
// Fonts for characters the others lack, as functions that give them. They are large and rarely needed.
let spares = [], fills = 0
// WebKit lets no worker of a page on disk read files. The page reads them first, and nothing may overtake that.
let isBlind = false, ranges = false, line = Promise.resolve()
// Commands that write text, and characters only the spare fonts may have.
const WRITES = new Set(['type_text', 'set_text', 'create_node', 'update_node', 'import_design', 'apply_transaction', 'paste_nodes'])
const RARE = /\p{Script=Han}|\p{Emoji_Presentation}|\ufe0f/u
const listeners = new Set(), deaths = new Set()

export const state = { version: 0, page: '', selection: [], outlines: [], box: null, undo: 0, redo: 0, frozen: false, wide: false }

/** Call `f(state, before, cause)` after every change of the document or selection, with the name of what was asked. */
export function onState(f) { listeners.add(f); return () => listeners.delete(f) }
/** Call `f(reason)` when the engine crashed. It has to start a new one. */
export function onDeath(f) { deaths.add(f) }

function receive({ data }) {
  if (data.type === 'range') {
    data.blob.arrayBuffer().then(buffer => data.port.postMessage(buffer, [buffer]),
      () => data.port.postMessage(null)).finally(() => data.port.close())
    return
  }
  if (data.type === 'decoder') {
    decoder?.terminate()
    try {
      decoder = new Worker(parts.url)
      decoder.postMessage({ ...data, module: parts.module }, [data.port])
    } catch {
      decoder?.terminate()
      data.port.postMessage(null)
    }
    return
  }
  if (data.type === 'tiles') { takeTiles(data); return }
  if (data.type === 'lacks') { fill(); return }
  const call = waiting.get(data.id)
  waiting.delete(data.id)
  if (data.fresh) dropTiles()
  if (data.tiles?.length) takeTiles({ tiles: data.tiles, drop: [], done: 0 })
  if (data.state) {
    const before = { ...state }
    Object.assign(state, data.state)
    for (const f of listeners) f(state, before, call?.name)
  }
  if (data.error !== undefined) call?.reject(Object.assign(Error(data.error), { dead: data.dead }))
  else call?.resolve(data.value)
  if (data.dead) die(data.error)
}

function die(reason) {
  decoder?.terminate()
  worker?.terminate()
  worker = null
  for (const call of waiting.values()) call.reject(Error(reason))
  waiting = new Map()
  for (const f of deaths) f(reason)
}

export async function startEngine(source, module, fonts) {
  decoder?.terminate()
  if (parts) URL.revokeObjectURL(parts.url)
  const url = URL.createObjectURL(new Blob([source], { type: 'text/javascript' }))
  parts = { source, module, fonts, url }
  dropTiles()
  worker = new Worker(url)
  worker.onmessage = receive
  worker.onerror = event => die(event.message || 'worker')
  isBlind = false
  const capabilities = await ask('start', { module, token: crypto.randomUUID() })
  isBlind = capabilities?.readsFiles === false
  ranges = !!capabilities?.ranges
  for (const data of fonts) await ask('font', { data })
}

export const restartEngine = () => startEngine(parts.source, parts.module, parts.fonts)

/** Fonts are kept for an engine started later, unless they turn out not to be any. */
export async function addFont(data) {
  const added = await ask('font', { data })
  parts.fonts = [...parts.fonts, data]
  return added
}

export function keepSpares(list) { spares = list }

/** The fonts an engine beside this one needs for a text. */
export async function fontsFor(text) {
  if (RARE.test(text)) for (const font of spares.splice(0)) await addFont(font())
  return parts.fonts
}

function fill() {
  if (spares.length) fills++
  for (const font of spares.splice(0)) addFont(font()).catch(error => console.warn(error.message))
}

/** Ask the engine something, or run a command. */
export function ask(name, args, transfer = []) {
  if (!worker) return Promise.reject(Error('the engine is not running'))
  // A worker without file access already owns an immutable snapshot of the base.
  if (isBlind && name === 'own' && !ranged(args.from)) return Promise.resolve()
  // Fonts that come first give the text its right size.
  if (spares.length && WRITES.has(name) && RARE.test(JSON.stringify(args))) fill()
  const before = fills
  const answer = post(name, args, transfer)
  // A file made while a font was lacking is made again with it.
  return name === 'export' ? answer.then(value => before === fills ? value : ask(name, args)) : answer
}

function post(name, args, transfer) {
  const id = ++next
  return new Promise((resolve, reject) => {
    waiting.set(id, { name, resolve, reject })
    if (!isBlind) { worker.postMessage({ id, name, args }, transfer); return }
    const to = worker
    line = line.then(async () => {
      const files = await readFiles(args)
      const payload = files.length ? { ...args, ...Object.fromEntries(files) } : args
      to.postMessage({ id, name, args: payload }, [...transfer, ...files.map(([, file]) => file.data)])
    }).catch(error => { waiting.delete(id); reject(error) })
  })
}

const ranged = file => ranges && file.size > 24 * 1024 * 1024

async function readFiles(args) {
  return Promise.all(Object.entries(args ?? {}).filter(([, value]) => value instanceof Blob && !ranged(value))
    .map(async ([key, file]) => [key, { data: await file.arrayBuffer(), size: file.size, name: file.name, lastModified: file.lastModified }]))
}

export function sendView(view) { worker?.postMessage({ type: 'view', view }) }

/**
 * Send only the latest of a stream of questions, such as pointer moves. A question asked while
 * another is on its way replaces the one that waits.
 */
export function latest(send) {
  let busy = false, waits = null
  const run = async args => {
    busy = true
    try { await send(...args) } catch (error) { console.warn(error.message) }
    busy = false
    if (waits) { const args = waits; waits = null; run(args) } else settle.splice(0).forEach(f => f())
  }
  const settle = []
  const push = (...args) => { if (busy) waits = args; else run(args) }
  /** Wait until everything asked so far is answered. */
  push.rest = () => busy ? new Promise(done => settle.push(done)) : Promise.resolve()
  push.clear = () => { waits = null }
  return push
}
