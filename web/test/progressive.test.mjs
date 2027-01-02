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
    setTimeout: fn => queue.push(fn), postMessage: msg => messages.push(msg),
    performance: { now: () => clock += 6 }, size: large ? 400 << 20 : 1024,
    engine: {
      memory: new WebAssembly.Memory({ initial: 16 }), out: () => 0, out_len: () => 0,
      lacks: () => false, margin: () => 0,
      draw: () => calls.push('full'), draw_draft: () => calls.push('draft'),
    },
  })
  vm.runInContext('wasm = engine; files = [{size}]; reset(); look({level:1,x0:0,y0:0,x1:1024,y1:512})', worker.inside)
  queue.shift()()
  if (large) {
    assert.deepEqual(calls, ['draft'])
    assert.equal(messages[0].done, 0)
    queue.shift()()
    assert.deepEqual(calls, ['draft', 'draft'])
    assert.equal(messages[1].done, 0)
    queue.shift()()
  }
  queue.shift()()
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
        input: () => 0, image_job: () => 1,
        decode_job: () => events.push('local'), accept_job: i => events.push(i),
      },
      helper: {
        postMessage() {
          events.push('remote')
          queueMicrotask(() => {
            if (cancel) vm.runInContext('reset()', inside)
            this.onmessage?.({ data: new Uint8Array([1]) })
          })
        },
        terminate() { events.push('stop') },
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
    Worker: class { constructor() { throw Error('blocked') } }, URL, Blob,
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
