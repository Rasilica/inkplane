// The window of variables.
import assert from 'node:assert/strict'
import test from 'node:test'
import { handsOf } from './hands.mjs'
import { load } from './modules.mjs'
import { openWindow } from './page.mjs'

const w = await openWindow({}), { ask, page } = w
const { settle, pickItem, type, calm } = await handsOf(w)
const { openVariables } = await load('tokens')
const cells = name => [...page.querySelectorAll('.tokens tr')].find(row => row.querySelector('input')?.value === name).querySelectorAll('td')
const values = async name => structuredClone((await ask('get_variables')).collections[0].variables.find(v => v.name === name).values)

test('a value is worked out from other variables', async () => {
  const { id: collection } = await ask('create_collection', { name: 'Sizes', modes: ['Wide', 'Narrow'] })
  await ask('create_variable', { collection, name: 'space', type: 'FLOAT', values: { Wide: 16, Narrow: 8 } })
  await ask('create_variable', { collection, name: 'gap', type: 'FLOAT', value: 4 })
  await openVariables()
  await settle()
  await type(cells('gap')[1].querySelector('input'), '={space} * 2')
  assert.deepEqual((await values('gap')).Wide, { formula: '{space} * 2', value: 32 })
  assert.match(cells('gap')[1].textContent, /32/)
  // From the menu, and with a mistake that changes nothing.
  cells('gap')[2].querySelector('button').click()
  await pickItem('수식으로 정하기')
  const input = cells('gap')[2].querySelector('input')
  await type(input, '= {space} *')
  assert.equal((await values('gap')).Narrow, 4)
  assert.equal(input.value, '= {space} *', 'what was written stays to be mended')
  await type(input, '= if({space} > 10, 1, 2)')
  assert.deepEqual((await values('gap')).Narrow, { formula: 'if({space} > 10, 1, 2)', value: 2 })
  await type(cells('gap')[2].querySelector('input'), '')
  assert.equal((await values('gap')).Narrow, 2, 'the result stays without the formula')
  await type(cells('gap')[1].querySelector('input'), '10 / 4')
  assert.equal((await values('gap')).Wide, 2.5)
  calm('formulas')
})
