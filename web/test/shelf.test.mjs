import assert from 'node:assert/strict'
import { mkdirSync, writeFileSync } from 'node:fs'
import { test } from 'node:test'
import { engine } from './engine.mjs'
import { load } from './modules.mjs'

const { LOOKS, shelf } = await load('shelf')
const e = await engine()
// SHOTS=folder keeps the pictures.
const folder = process.env.SHOTS
if (folder) mkdirSync(folder, { recursive: true })

test('every part, screen and template can be drawn and placed', () => {
  const { packs } = shelf(0)
  assert.deepEqual(packs.map(p => p.items.length), [50, 50, 50, 50, 100, 15])
  let count = 0
  for (const [i, pack] of packs.entries()) for (const [j, item] of pack.items.entries()) {
    const png = e.call('preview', JSON.stringify(item.shot()), i === 5 ? 1200 : 260)
    assert.ok(png.length > 300, item.name)
    if (folder) writeFileSync(`${folder}/${i}-${String(j).padStart(3, '0')}.png`, png)
    const made = e.ask('import_design', { document: item.design(), name: item.name, x: count % 20 * 500, y: Math.floor(count / 20) * 1200 })
    assert.equal(made.ids.length, 1, item.name)
    assert.equal(e.ask('get_node', { id: made.ids[0] }).name, item.name)
    count += 1
  }
})

test('every look draws its own version', () => {
  const seen = new Set()
  for (const [i, name] of LOOKS.entries()) {
    const item = shelf(i).packs[1].items[1], png = Buffer.from(e.call('preview', JSON.stringify(item.shot()), 260)).toString('base64')
    if (folder) writeFileSync(`${folder}/look-${String(i).padStart(2, '0')}.png`, Buffer.from(png, 'base64'))
    assert.ok(!seen.has(png), name)
    seen.add(png)
  }
})
