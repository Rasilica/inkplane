import assert from 'node:assert/strict'
import test from 'node:test'
import { engine } from './engine.mjs'
import { load } from './modules.mjs'

const { modern, readPlugin } = await load('plugins')

test('presets of the first Inkplane change what they used to change', async () => {
  const e = await engine()
  const make = args => e.ask('create_node', { width: 100, height: 60, ...args }).id
  const wear = (id, set) => { e.ask('update_node', { id, set: modern(set, e.ask('get_node', { id })) }); return e.ask('get_node', { id }) }

  const box = make({ type: 'RECTANGLE', fills: '#FF0000', effects: [{ type: 'INNER_SHADOW', radius: 3, color: '#000000' }] })
  const lagoon = wear(box, { color: '#008877', shadow: 12 })
  assert.equal(lagoon.fills[0].color, '#008877')
  assert.deepEqual(lagoon.effects.map(f => [f.type, f.radius]), [['INNER_SHADOW', 3], ['DROP_SHADOW', 12]])
  const outline = wear(box, { stroke: 4, color: '#5146cc', shadow: 0 })
  assert.deepEqual([outline.fills, outline.strokes[0].color, outline.strokeWeight, outline.effects.length], [undefined, '#5146CC', 4, 1])
  assert.equal(wear(box, { color: '#112233' }).strokes[0].color, '#112233', 'an outline keeps being one')
  const back = wear(box, { stroke: 0, opacity: 50, gradient: '#FFFFFF' })
  assert.deepEqual([back.strokes, back.opacity, back.fills[0].stops.map(s => s.color)], [undefined, .5, ['#112233', '#FFFFFF']])
  const middle = n => { const [x, y] = e.ask('get_layout', { id: n.id }).box ?? []; return [x, y] }
  const before = middle(back), turned = wear(box, { flipX: true, rotation: 0 })
  assert.deepEqual([turned.flipped, Math.abs(turned.rotation)], [true, 180])
  assert.deepEqual(middle(turned), before, 'mirroring leaves it where it is')

  const words = wear(make({ type: 'TEXT', characters: '글', fills: '#FF0000' }), { font: 'sans-serif', fontSize: 30, leading: 150, tracking: 2, alignText: 'center', stroke: 0 })
  assert.deepEqual([words.fontFamily, words.fontSize, words.lineHeight, words.letterSpacing, words.textAlignHorizontal, words.fills[0].color], ['Inter', 30, '150%', 2, 'CENTER', '#FF0000'])
})

test('files of others are only taken when they hold a look', () => {
  assert.equal(readPlugin({ version: 1, name: 'Teal', set: { color: '#008877', stroke: 0 } }).name, 'Teal')
  assert.deepEqual(readPlugin({ version: 2, name: 'New', set: { opacity: .4, isText: false } }).set, { opacity: .4, isText: false })
  for (const bad of [null, [], {}, { version: 1, name: 'x', set: { hyperlink: 'x' } }, { version: 2, name: 'x', set: { characters: 'x' } }, { version: 2, name: 'x', set: {} }, { version: 2, name: ' ', set: { opacity: 1 } }, { version: 3, name: 'x', set: { opacity: 1 } }]) assert.throws(() => readPlugin(bad), JSON.stringify(bad))
})

test('a library file of the first Inkplane opens as a library', async () => {
  const { fromEntries } = await load('libraries'), e = await engine()
  const layer = { kind: 'rect', x: 9, y: 9, w: 120, h: 40, color: '#224466', style: { radius: 8 } }
  const entries = [{ mode: 'color', name: 'Ink', value: '#101820' }, { mode: 'color', name: 'Text', value: { ref: 'Ink' } }, { mode: 'component', name: 'Button / Default', value: layer }]
  e.call('open_library', 'old\n' + JSON.stringify(fromEntries(entries)))
  const { components } = e.ask('get_components', { library: 'old' })
  assert.deepEqual(components.map(c => c.name), ['Button / Default'])
  const { variables } = e.ask('get_variables', { library: 'old' }).collections[0]
  assert.deepEqual(variables.map(v => v.name).sort(), ['Ink', 'Text'])
  assert.match(JSON.stringify(variables.find(v => v.name === 'Text')), /#101820/)
  const copy = e.ask('create_instance', { library: 'old', component: components[0].id })
  assert.equal(e.ask('get_node', { id: copy.id }).width, 120)
})
