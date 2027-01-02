import assert from 'node:assert/strict'
import test from 'node:test'
import { engine } from './engine.mjs'
import { load } from './modules.mjs'

const { stepOf } = await load('rulers')

test('the ruler counts in round numbers that leave room for each other', () => {
  assert.deepEqual([.01, .1, .5, 1, 2, 5.6, 8, 64, 256].map(zoom => stepOf(zoom)), [10000, 1000, 200, 100, 50, 10, 10, 1, 1])
})

test('guides of a page are changed as the ruler does and stay in the file', async () => {
  const e = await engine(), page = e.ask('state').page, kept = () => e.ask('get_node', { id: page }).guides
  const guides = [{ axis: 'X', offset: 120 }, { axis: 'Y', offset: -40 }]
  e.ask('update_node', { id: page, set: { guides } })
  assert.deepEqual(kept(), guides)
  e.open(e.save())
  assert.deepEqual(kept(), guides)
  e.ask('update_node', { id: page, set: { guides: [] } })
  assert.equal(kept(), undefined)
})
