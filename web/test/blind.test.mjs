// The window on a page whose workers may not read files, as WebKit has it for a page on disk.
import assert from 'node:assert/strict'
import test from 'node:test'
import { load } from './modules.mjs'
import { openWindow } from './page.mjs'
import { disk, MemoryFile } from './worker.mjs'

disk.isBlind = true
const w = await openWindow(), { ask } = w
const files = await load('files')
const layers = async () => (await ask('get_document')).pages[0].layerCount

test('documents and drawings are opened from bytes that the page reads', async () => {
  await ask('create_node', { type: 'RECTANGLE', width: 10, height: 10 })
  const saved = new MemoryFile([await (await files.pack()).arrayBuffer()], '시안.inkplane')
  await files.newDocument()
  await files.openFile(new MemoryFile(['<p>web</p>'], 'page.html'))
  assert.equal((await ask('query_nodes', { type: 'TEXT' })).total, 1)
  // What is asked while a file is read comes after it.
  const [, , count] = await Promise.all([ask('open', { from: saved }), ask('create_node', { type: 'ELLIPSE', width: 5, height: 5 }), layers()])
  assert.equal(count, 2)
  assert.deepEqual(w.errors, [])
})

test('a file that cannot be read is told, and the next one opens', async () => {
  const gone = new MemoryFile(['x'], 'gone.inkplane')
  gone.arrayBuffer = () => Promise.reject(Error('NotReadableError'))
  await assert.rejects(ask('open', { from: gone }), /NotReadable/)
  assert.equal(await layers(), 2)
})

test('the worker receives ownership of file bytes without detaching the original file', async () => {
  const file = new MemoryFile([await (await files.pack()).arrayBuffer()], 'copy.inkplane')
  const expected = await layers()
  const thread = Worker.last
  const send = thread.postMessage
  let transferred = false
  thread.postMessage = function (message, transfer) {
    if (message.name !== 'open') return send.call(this, message, transfer)
    const copy = structuredClone(message, { transfer })
    transferred = message.args.from.data.byteLength === 0
    return send.call(this, copy)
  }
  try {
    await ask('open', { from: file })
    assert.equal(transferred, true)
    assert.equal((await file.arrayBuffer()).byteLength, file.size)
    assert.equal(await layers(), expected)
  } finally { thread.postMessage = send }
})

test('reading an image range borrows the transferred bytes', async () => {
  const { runInContext } = await import('node:vm')
  const inside = Worker.last.inside
  const data = new ArrayBuffer(8)
  const range = runInContext('cut', inside)({ data }, 1, 4)
  assert.equal(range.buffer, data)
  assert.equal(range.byteOffset, 1)
  assert.equal(range.byteLength, 3)
})

test('keeping an autosave does not read a second copy of an already transferred base', async () => {
  const base = new MemoryFile([await files.pack()], 'large.inkplane')
  await ask('open', { from: base })
  const before = await layers()
  let reads = 0
  const read = base.arrayBuffer.bind(base)
  base.arrayBuffer = () => { reads++; return read() }
  await ask('own', { from: base })
  assert.equal(reads, 0)
  await ask('open', { from: await files.pack() })
  assert.equal(await layers(), before)
})

test('a range-capable worker gets a large file without a whole-file read', async () => {
  const link = await load('link')
  const thread = Worker.last
  const send = thread.postMessage
  const file = new MemoryFile(['x'], 'large.fig')
  Object.defineProperty(file, 'size', { value: 408 * 1024 * 1024 })
  file.arrayBuffer = () => { throw Error('whole file read') }
  thread.postMessage = function (message, transfer) {
    if (message.name === 'start') return this.onmessage({ data: { id: message.id, value: { readsFiles: false, ranges: true } } })
    if (message.name === 'open') {
      assert.equal(message.args.from, file)
      return this.onmessage({ data: { id: message.id } })
    }
    return send.call(this, message, transfer)
  }
  const Original = globalThis.Worker
  globalThis.Worker = class { constructor() { return thread } }
  try {
    await link.startEngine('', null, [])
    await link.ask('open', { from: file })
  } finally { thread.postMessage = send; globalThis.Worker = Original }
})

test('adjacent reads share a bounded slice and a short response never reaches Rust', async () => {
  const { runInContext } = await import('node:vm')
  const { inside } = new Worker()
  const requests = []
  Object.assign(inside, {
    MessageChannel, clearTimeout, engine: { memory: new WebAssembly.Memory({ initial: 2 }) },
    source: new Blob([new Uint8Array(3 << 20).fill(42)]),
    postMessage({ port, blob }) {
      requests.push(blob.size)
      blob.arrayBuffer().then(data => { port.postMessage(requests.length === 1 ? data : data.slice(1)); port.close() })
    },
  })
  const read = runInContext('files = [source]; wasm = engine; readRange', inside)
  assert.equal(await read(0, 0, 0, 65536), 1)
  assert.equal(await read(0, 65536, 0, 65536), 1)
  assert.deepEqual(requests, [512 * 1024])
  assert.equal(await read(0, 2 << 20, 65536, 65536), 0)
  assert.equal(new Uint8Array(inside.engine.memory.buffer)[65536], 0)
})

test('while Rust waits for a slice, a queued command cannot overwrite its input', async () => {
  const { runInContext } = await import('node:vm')
  const { inside } = new Worker()
  const serial = runInContext('ranges = true; serial', inside)
  const order = []
  const gate = Promise.withResolvers()
  const first = serial(async () => { order.push('read'); await gate.promise; order.push('resume') })
  const second = serial(() => order.push('edit'))
  await Promise.resolve()
  assert.deepEqual(order, ['read'])
  gate.resolve()
  await Promise.all([first, second])
  assert.deepEqual(order, ['read', 'resume', 'edit'])
})

test('ranged reads keep one window and release it on replacement and reset', async () => {
  const { runInContext } = await import('node:vm')
  const { inside } = new Worker()
  let requests = 0
  Object.assign(inside, {
    MessageChannel, clearTimeout, engine: { memory: new WebAssembly.Memory({ initial: 1 }) },
    source: new Blob([new Uint8Array(2 << 20).fill(42, 122)]),
    other: new Blob([new Uint8Array(2 << 20).fill(19)]),
    postMessage({ port, blob }) {
      requests++
      blob.arrayBuffer().then(data => { port.postMessage(data, [data]); port.close() })
    },
  })
  const read = runInContext('files = [source, other]; wasm = engine; readRange', inside)
  assert.equal(await read(0, 0, 0, 65536), 1)
  const first = runInContext('activeSlice.part', inside)
  assert.equal(await read(0, 122, 0, 65536), 1)
  assert.equal(new Uint8Array(inside.engine.memory.buffer)[0], 42)
  assert.equal(requests, 1)
  assert.equal(await read(1, 0, 0, 65536), 1)
  assert.equal(new Uint8Array(inside.engine.memory.buffer)[0], 19)
  assert.equal(first.byteLength, 0)
  const second = runInContext('activeSlice.part', inside)
  runInContext('reset()', inside)
  assert.equal(second.byteLength, 0)
  assert.equal(await read(1, 0, 0, 65536), 1)
  assert.equal(requests, 3)
  inside.engine.memory.grow(15)
  assert.equal(await read(0, 0, 0, 1 << 20), 1)
  assert.equal(runInContext('activeSlice', inside), undefined)
  assert.equal(new Uint8Array(inside.engine.memory.buffer)[(1 << 20) - 1], 42)
})

test('disk ranges skip the extra planning pass on engines without streaming', async () => {
  const { runInContext } = await import('node:vm')
  const { inside } = new Worker()
  let plans = 0
  inside.engine = { plan_images() { plans++; return 0 } }
  await runInContext('ranges = true; files = [{size: 400 << 20}]; wasm = engine; view = {x0:0,y0:0,x1:800,y1:600}; warmImages()', inside)
  assert.equal(plans, 0)
})

for (const action of ['save', 'share_keep']) {
  test(action + ' releases partial output on error and snapshots reused memory on retry', async () => {
    const { runInContext } = await import('node:vm')
    const { inside } = new Worker()
    const memory = new WebAssembly.Memory({ initial: 1 })
    const data = new Uint8Array(memory.buffer)
    const write = runInContext('host.write', inside)
    let fail = true
    function save() {
      data[0] = 42
      write(0, 1)
      data[0] = 19
      return fail ? 0 : 1
    }
    inside.engine = { memory, input: () => 0, out: () => 0, out_len: () => 0, share: () => 1, save, save_shared: save }
    const run = runInContext('wasm = engine; actions.' + action, inside)
    await assert.rejects(run({}))
    assert.equal(runInContext('saved.length', inside), 0)
    fail = false
    const result = await run({})
    assert.deepEqual([...new Uint8Array(await (result.file ?? result).arrayBuffer())], [42])
    assert.equal(runInContext('saved.length', inside), 0)
  })
}
