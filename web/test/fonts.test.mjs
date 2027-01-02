import assert from 'node:assert/strict'
import test from 'node:test'
import { gzipSync } from 'node:zlib'
import { font, startPage } from './worker.mjs'

test('fonts for rare characters are loaded when one is written, shown or exported', async () => {
  const link = await startPage(), loaded = []
  const spare = name => () => { loaded.push(name); return new Uint8Array(gzipSync(font(name), { level: 1 })) }
  const spares = () => ['NotoSansSC-spare', 'NotoColorEmoji'].map(spare)
  link.keepSpares(spares())
  const { id } = await link.ask('create_node', { type: 'TEXT', characters: '주문 Order' })
  await link.ask('export', { args: { id, format: 'PNG' } })
  assert.deepEqual(loaded, [], 'ordinary text does not need them')

  // Written: the font is there before the text is measured.
  const { id: rare } = await link.ask('create_node', { type: 'TEXT', characters: '简体 🙂' })
  assert.deepEqual(loaded, ['NotoSansSC-spare', 'NotoColorEmoji'])
  const width = async id => (await link.ask('get_node', { id })).width
  const right = await width(rare)
  await link.ask('set_text', { id: rare, text: '简体 🙂!' })
  await link.ask('set_text', { id: rare, text: '简体 🙂' })
  assert.equal(await width(rare), right)

  // A letter nobody has is asked for once.
  const { id: none } = await link.ask('create_node', { type: 'TEXT', characters: 'ᚠᚢ' })
  await link.ask('export', { args: { id: none, format: 'PNG' } })
  assert.equal(loaded.length, 2)

  // A document that comes with such letters: the export waits for the fonts.
  const file = await link.ask('export', { args: { id: rare, format: 'PNG' } })
  await link.restartEngine()
  assert.equal(loaded.length, 2, 'a new engine gets the fonts that were loaded')
  const again = await link.ask('create_node', { type: 'TEXT', characters: '简体 🙂' })
  assert.deepEqual(Buffer.from(await link.ask('export', { args: { id: again.id, format: 'PNG' } })), Buffer.from(file))
})

test('a document opened with rare characters gets the fonts by itself', async () => {
  const link = await startPage(), loaded = []
  // Written before the spare fonts are known, as when a file is opened.
  const { id } = await link.ask('create_node', { type: 'TEXT', characters: '简体' })
  const poor = await link.ask('export', { args: { id, format: 'PNG' } })
  await link.addFont(font('PretendardVariable'))
  link.keepSpares([() => { loaded.push('han'); return font('NotoSansSC-spare') }])
  const rich = await link.ask('export', { args: { id, format: 'PNG' } })
  assert.deepEqual(loaded, ['han'])
  assert.notDeepEqual(Buffer.from(rich), Buffer.from(poor))
})

test('bundled Korean fonts stay packed across restart and script handoff', async () => {
  const { load } = await import('./modules.mjs')
  const { takeFont } = await load('dom')
  const link = await startPage()
  const raw = font('PretendardVariable')
  const packed = gzipSync(raw, { level: 1 })
  let removed = false
  const data = takeFont({ textContent: packed.toString('base64'), remove() { removed = true } })
  assert.ok(removed)
  assert.deepEqual(Buffer.from(data), packed)
  const render = async () => {
    const { id } = await link.ask('create_node', { type: 'TEXT', characters: '한글 가나다', fontFamily: 'Pretendard Variable' })
    return Buffer.from(await link.ask('export', { args: { id, format: 'PNG' } }))
  }
  const fallback = await render()
  await link.addFont(data)
  const before = await render()
  assert.notDeepEqual(before, fallback)
  await link.restartEngine()
  assert.deepEqual(Buffer.from((await link.fontsFor('한글')).at(-1)), packed)
  assert.deepEqual(await render(), before)
})
