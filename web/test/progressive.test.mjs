import test from 'node:test'
import assert from 'node:assert/strict'
import vm from 'node:vm'
import { startPage } from './worker.mjs'

for (const large of [true, false]) test(`first tiles for a ${large ? 'large' : 'small'} file`, async () => {
  const Worker = await startPage(true)
  const worker = new Worker()
  const queue = [], messages = [], calls = []
  let clock = 0
  Object.assign(worker.inside, {
    ImageData: class {
      constructor(data, width, height) {
        assert.equal(data.buffer === worker.inside.engine.memory.buffer, true, 'reuse the draw buffer')
        assert.equal(data.length, width * height * 4)
      }
    },
    setTimeout: fn => queue.push(fn), postMessage: msg => messages.push(msg),
    performance: { now: () => clock += 6 }, size: large ? 400 << 20 : 1024,
    engine: {
      memory: new WebAssembly.Memory({ initial: 16 }), out: () => 0, out_len: () => 0,
      lacks: () => false, margin: () => 0,
      draw: () => calls.push('full'), draw_draft: () => calls.push('draft'),
    },
  })
  vm.runInContext('wasm = engine; files = [{size}]; reset(); look({level:1,x0:0,y0:0,x1:1024,y1:512})', worker.inside)
  await queue.shift()()
  if (large) {
    assert.deepEqual(calls, ['draft'])
    assert.equal(messages[0].done, 0)
    await queue.shift()()
    assert.deepEqual(calls, ['draft', 'draft'])
    assert.equal(messages[1].done, 0)
    await queue.shift()()
  }
  await queue.shift()()
  assert.deepEqual(calls, large ? ['draft', 'draft', 'full', 'full'] : ['full', 'full'])
  assert.equal(messages.at(-1).done, 1)
  assert.deepEqual(messages.map(m => m.tiles[0].i), large ? [1, 0, 1, 0] : [1, 0])
  assert.equal(queue.length, 0)
})

test('a second decoder overlaps local work and drops late results after a reset', async () => {
  const Worker = await startPage(true)
  for (const cancel of [false, true]) {
    const { inside } = new Worker()
    const events = []
    Object.assign(inside, {
      events, cancel, setTimeout, clearTimeout,
      engine: {
        memory: new WebAssembly.Memory({ initial: 1 }), out: () => 0, out_len: () => 1,
        input: () => 0, image_job: i => { assert.equal(i, 0); return 1 },
        local_job: i => events.push('local', i), accept_job: i => events.push(i),
      },
      helper: {
        postMessage(data) {
          if (!data) return
          events.push('remote')
          queueMicrotask(() => {
            if (cancel) vm.runInContext('reset()', inside)
            this.onmessage?.({ data: new Uint8Array([1]) })
          })
        },
        close() { events.push('stop') },
      },
    })
    await vm.runInContext('wasm = engine; decodePairs(helper, 2)', inside)
    assert.deepEqual(events, cancel ? ['remote', 'local', 1, 'stop'] : ['remote', 'local', 1, 0, 'stop'])
  }
})

test('blocked helper falls back to the full draw after the preview', async () => {
  const Worker = await startPage(true)
  const { inside } = new Worker()
  const queue = [], messages = []
  Object.assign(inside, {
    setTimeout: fn => queue.push(fn), postMessage: msg => messages.push(msg),
    MessageChannel: class { constructor() { throw Error('blocked') } },
    console: { warn() {} }, performance: { now: () => 0 },
    engine: {
      memory: new WebAssembly.Memory({ initial: 16 }), out: () => 0, out_len: () => 0,
      lacks: () => false, margin: () => 0, plan_images: () => 8, draw: () => 1, draw_draft: () => 1,
    },
  })
  vm.runInContext('wasm = engine; files = [{size: 1 << 27}]; look({level:1,x0:0,y0:0,x1:512,y1:512})', inside)
  await queue.shift()()
  await queue.shift()()
  assert.deepEqual(messages.map(m => m.done), [0, 1])
})

test('the window can start a sibling decoder without nested Worker support', async () => {
  const Thread = await startPage(true)
  const { inside } = new Thread()
  const calls = []
  Object.assign(inside, {
    MessageChannel, setTimeout, clearTimeout,
    postMessage({ type, port }) {
      assert.equal(type, 'decoder')
      port.onmessage = ({ data }) => {
        if (!data) { port.close(); return }
        calls.push('remote')
        port.postMessage(new Uint8Array([1]))
      }
    },
    engine: {
      memory: new WebAssembly.Memory({ initial: 1 }), out: () => 0, out_len: () => 1,
      input: () => 0, image_job: () => 1, plan_images: () => 8,
      local_job: i => calls.push(i), accept_job: i => calls.push(i),
    },
  })
  await vm.runInContext('wasm = engine; view = {x0:0,y0:0,x1:512,y1:512}; warmImages()', inside)
  assert.deepEqual(calls, [1, 'remote', 0, 3, 'remote', 2, 5, 'remote', 4, 7, 'remote', 6])
})

async function edgeWorker(margin) {
  const Thread = await startPage(true)
  const { inside } = new Thread()
  const queue = [], messages = [], calls = []
  Object.assign(inside, {
    setTimeout: fn => queue.push(fn), postMessage: msg => messages.push(msg),
    performance: { now: () => 0 },
    engine: {
      memory: new WebAssembly.Memory({ initial: 16 }), out: () => 0, out_len: () => 0,
      lacks: () => false, margin: () => margin, draw_draft: () => 1,
      draw: (...args) => calls.push(args),
    },
  })
  return { inside, queue, messages, calls }
}

test('returning to the same view redraws current pixels without a second draft', async () => {
  const { inside, queue, messages, calls } = await edgeWorker(0)
  vm.runInContext("wasm = engine; files = [{size: 1 << 27}]", inside)
  async function visit(next, right = 120) {
    messages.length = 0
    inside.next = next
    inside.right = right
    vm.runInContext('reset(next); look({level:1,x0:10,y0:0,x1:right,y1:100})', inside)
    while (queue.length) await queue.shift()()
    return messages.map(m => m.done)
  }
  assert.deepEqual(await visit('a'), [0, 1])
  assert.deepEqual(await visit('b'), [0, 1])
  assert.deepEqual(await visit('a'), [1])
  assert.equal(calls.length, 3)
  assert.deepEqual(calls.at(-1), [1, 10, 0, 110, 100])
  assert.deepEqual(await visit('b', 140), [0, 1])
  vm.runInContext('reset()', inside)
  assert.deepEqual(await visit('a'), [0, 1])
})

test('large documents draw only visible edges and fill newly exposed pixels on pan', async () => {
  const { inside, queue, messages, calls } = await edgeWorker(0)
  vm.runInContext('wasm = engine; files = [{size: 1 << 27}]; look({level:2,x0:-100,y0:40,x1:0,y1:240})', inside)
  while (queue.length) await queue.shift()()
  assert.deepEqual(calls, [[2, -50, 20, 100, 200]])
  const tile = messages.at(-1).tiles[0]
  assert.deepEqual([tile.i, tile.j, tile.x, tile.y], [-1, 0, 412, 40])
  vm.runInContext('plan()', inside)
  while (queue.length) await queue.shift()()
  assert.equal(calls.length, 1)
  vm.runInContext('look({level:2,x0:-150,y0:40,x1:-50,y1:240})', inside)
  while (queue.length) await queue.shift()()
  assert.equal(calls.length, 2)
  assert.ok(calls[1][3] <= 228 && calls[1][4] <= 328)
  vm.runInContext('look({level:2,x0:-151,y0:40,x1:-51,y1:240})', inside)
  while (queue.length) await queue.shift()()
  assert.equal(calls.length, 2)
  assert.ok(calls[1][1] <= -75 && calls[1][1] + calls[1][3] / 2 >= -25)
})

test('unpainted edges show the paper while a pan waits for tiles', async () => {
  const { load } = await import('./modules.mjs')
  const { takeTiles, dropTiles } = await load('tiles')
  const original = globalThis.OffscreenCanvas
  const alpha = []
  globalThis.OffscreenCanvas = class {
    getContext(_, options) { alpha.push(options.alpha); return { drawImage() {} } }
  }
  try {
    const tiles = [100, 512].map((width, i) => ({
      level: 1, i, j: 0, x: 0, y: 0, bitmap: { width, height: 512, close() {} },
    }))
    takeTiles({ tiles, drop: [], done: 1 })
    assert.deepEqual(alpha, [true, false])
  } finally { dropTiles(); globalThis.OffscreenCanvas = original }
})

test('a shared glass bitmap keeps both tile origins when the view cuts through it', async () => {
  const { inside, queue, messages, calls } = await edgeWorker(1)
  vm.runInContext('wasm = engine; files = [{size: 1 << 27}]; look({level:1,x0:450,y0:0,x1:450,y1:90})', inside)
  assert.equal(queue.length, 0)
  vm.runInContext('look({level:1,x0:450,y0:0,x1:600.5,y1:90.5})', inside)
  while (queue.length) await queue.shift()()
  assert.deepEqual(calls, [[1, 450, 0, 151, 91]])
  const [a, b] = messages.at(-1).tiles
  assert.equal(a.bitmap, b.bitmap)
  for (const tile of [a, b]) assert.equal(tile.i * 512 + tile.x, 450)
})

test('streamed images copy input once, bound work and accept only completed replies', async () => {
  const Worker = await startPage(true)
  const { inside } = new Worker()
  const accepted = []
  Object.assign(inside, {
    setTimeout, clearTimeout,
    MessageChannel: class {
      port1 = {
        postMessage(data) {
          if (!data) return
          assert.deepEqual([...data], [2, 0, 7])
          queueMicrotask(() => this.onmessage({ data: new Uint8Array([9]) }))
        },
        close() {},
      }
    },
    postMessage() {},
    engine: {
      memory: new WebAssembly.Memory({ initial: 1 }), input: () => 0,
      out: () => 0, out_len: () => 1, accept_job: i => accepted.push(i),
      decode_stream() {},
      plan_images() {
        vm.runInContext('bytes(0,1)[0]=7', inside)
        assert.equal(vm.runInContext('host.dispatch(3,2,0,0,1)', inside), true)
        assert.equal(vm.runInContext('host.dispatch(4,2,0,0,1)', inside), false)
        return 5
      },
    },
  })
  await vm.runInContext('ranges=true; files=[{size:400<<20}]; wasm=engine; view={x0:0,y0:0,x1:800,y1:600}; warmImages()', inside)
  assert.deepEqual(accepted, [3])
})

test('a blocked decoder channel leaves the Rust image pass usable', async () => {
  const Worker = await startPage(true)
  const { inside } = new Worker()
  Object.assign(inside, {
    clearTimeout, MessageChannel: class { constructor() { throw Error('blocked') } },
    engine: { plan_images() {
      assert.equal(vm.runInContext('host.dispatch(0,1,0,0,1)', inside), false)
    } },
  })
  await vm.runInContext('wasm=engine; view={x0:0,y0:0}; streamImages(100,100)', inside)
})
