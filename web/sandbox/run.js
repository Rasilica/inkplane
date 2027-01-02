// Runs one script beside the window. This worker belongs to a page without an origin: it has no
// network, no storage and nothing of the window but what the first message brings.
import { figmaApi, fire, waits } from './figma.js'
import { textOf } from './say.js'
import { call, enter, world } from './world.js'

const LINES = 2000
const encoder = new TextEncoder(), decoder = new TextDecoder()
let wasm, file, crash = ''
// Addresses above 2 GB arrive as negative numbers.
const memory = (at, length) => new Uint8Array(wasm.memory.buffer, at >>> 0, length)

const host = {
  dispatch: () => false,
  read(number, offset, at, length) {
    if (offset + length > file.byteLength) return 0
    memory(at, length).set(new Uint8Array(file, offset, length))
    return 1
  },
  write() {},
  crashed(at, length) { crash = decoder.decode(memory(at, length)) },
}

function enters(name, data, ...args) {
  const bytes = typeof data === 'string' ? encoder.encode(data) : data, at = wasm.input(bytes.length)
  memory(at, bytes.length).set(bytes)
  let isFine
  try { isFine = wasm[name](...args) } catch (error) { throw Error(crash || String(error)) }
  const out = memory(wasm.out(), wasm.out_len()).slice()
  if (!isFine) throw Error(decoder.decode(out))
  return out
}

async function open({ engine, fonts, document, lent }) {
  file = document
  wasm = (await WebAssembly.instantiate(engine, { host })).instance.exports
  enters('start', 'script')
  for (const font of fonts) enters('font', new Uint8Array(font))
  enters('open', '', document.byteLength, 0)
  enters('script', 'begin\n' + lent)
}

// ── Time ─────────────────────────────────────────────────────────────────

const { setTimeout: later, clearTimeout: never, setInterval: often } = globalThis, timers = new Set()
function keepTime() {
  Object.assign(globalThis, {
    setTimeout(f, time, ...args) { const id = later(() => { timers.delete(id); f(...args) }, time); timers.add(id); return id },
    setInterval(f, time, ...args) { const id = often(f, time, ...args); timers.add(id); return id },
    clearTimeout(id) { timers.delete(id); never(id) },
    clearInterval(id) { timers.delete(id); never(id) },
  })
}

/** Wait until nothing is left that could still happen. */
async function rest() {
  for (let quiet = 0; quiet < 3 && !waits.closed; quiet = timers.size ? 0 : quiet + 1) await new Promise(done => later(done, timers.size ? 10 : 0))
}

// ── The script ───────────────────────────────────────────────────────────

let url = ''
/** Line of the script where an error came up. */
function lineOf(error) {
  const at = String(error?.stack ?? '').split(url + ':')[1]
  return at ? parseInt(at, 10) : undefined
}
const fail = error => postMessage({ type: 'failed', message: error instanceof Error ? error.message : textOf(error), kind: error?.name, line: lineOf(error) })

function speak() {
  let count = 0
  world.say = (level, parts) => {
    if (count++ < LINES) postMessage({ type: 'say', level, text: parts.map(textOf).join(' ') })
    else if (count === LINES + 2) postMessage({ type: 'say', level: 'warn', text: `only the first ${LINES} lines are shown` })
  }
  return Object.fromEntries(['log', 'info', 'debug', 'warn', 'error'].map(level => [level, (...parts) => world.say(level === 'info' || level === 'debug' ? 'log' : level, parts)]))
}

async function run({ code, page, selection, view }) {
  enter({ ask: (name, args) => JSON.parse(decoder.decode(enters('ask', name + '\n' + (args === undefined ? '' : JSON.stringify(args))))), picture: hash => enters('image', hash), page, selection, view })
  const console = speak(), figma = figmaApi()
  keepTime()
  // The first line of the script is the first line of its file, so numbers of lines are right.
  url = URL.createObjectURL(new Blob(['globalThis.script = async (figma, inkplane, console, __html__) => {"use strict";' + code + '\n}'], { type: 'text/javascript' }))
  // Loading outside of a promise makes a mistake in the script an error event, which has its line.
  await new Promise(done => later(() => { importScripts(url); done() }))
  const value = await globalThis.script(figma, Object.freeze({ call }), console, '')
  await fire('run', { command: '' })
  await rest()
  await fire('close')
  const shown = value === undefined ? undefined : textOf(value), selected = figma.currentPage.selection.map(node => node.id)
  const changes = enters('script', 'changes\n'), { view: seen } = world
  postMessage({ type: 'done', value: shown, message: waits.message, changes, page: world.page, selection: selected, shows: world.shows, view: seen.isSet ? seen : null }, [changes.buffer])
}

onmessage = async ({ data }) => {
  addEventListener('unhandledrejection', event => { event.preventDefault(); fail(event.reason) })
  try { await open(data); await run(data) } catch (error) { fail(error) }
}
