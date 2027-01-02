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
