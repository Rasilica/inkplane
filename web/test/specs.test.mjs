// Statuses of frames, and Markdown as layers and back.
import assert from 'node:assert/strict'
import test from 'node:test'
import { handsOf } from './hands.mjs'
import { load } from './modules.mjs'
import { openWindow, send, wait } from './page.mjs'
import { MemoryFile } from './worker.mjs'

const saved = [], w = await openWindow({ confirm: () => true }), { $, ask, page, state } = w
const { settle, button, choose, type, node, pickItem, calm } = await handsOf(w)
const panel = $('panel'), box = () => page.querySelector('dialog'), field = (label, within) => within.querySelectorAll('input,textarea').find(el => el.getAttribute('aria-label') === label)
const { blob } = URL.createObjectURL ? { blob: URL.createObjectURL } : {}
URL.createObjectURL = one => { saved.push(one); return blob ? blob.call(URL, one) : 'blob:0' }
let frame, inner

test('a frame gets a status, which its name shows', async () => {
  frame = (await ask('create_node', { type: 'FRAME', name: '화면', width: 300, height: 200, children: [{ type: 'FRAME', name: '안쪽', width: 50, height: 50 }] })).id
  inner = (await ask('get_node', { id: frame, depth: 1 })).children[0].id
  await ask('set_selection', { ids: [inner] })
  await settle()
  assert.equal(panel.querySelector('[data-key="status"]'), null)
  await ask('set_selection', { ids: [frame] })
  await settle()
  await choose('개발 상태', 'ready', panel)
  assert.equal((await node(frame)).status, 'ready')
  const { frameLabels, statusName } = await load('overlay')
  await wait(100)
  assert.equal(statusName(frameLabels()[0].status.name), '개발 준비')
  calm('a status')
})

test('statuses are renamed, added, put in order and removed with a place for their layers', async () => {
  button('상태 편집…', panel).click()
  await settle()
  await type(field('상태 이름', box()), '넘길 준비')
  button('상태 추가', box()).click()
  await settle()
  const all = async () => structuredClone((await ask('get_statuses')).statuses).map(s => s.id + ' ' + s.name)
  assert.deepEqual(await all(), ['ready 넘길 준비', 'done Completed', 'status-1 새 상태'])
  button('새 상태 앞으로', box()).click()
  await settle()
  assert.deepEqual((await all()).map(s => s.split(' ')[0]), ['ready', 'status-1', 'done'])
  button('넘길 준비 지우기', box()).click()
  await pickItem('레이어를 ‘새 상태’(으)로 바꾸기')
  assert.deepEqual([(await all()).length, (await node(frame)).status], [2, 'status-1'])
  await ask('set_selection', { ids: [] })
  button('화면', box()).click()
  await settle()
  assert.deepEqual([[...state.selection], box()], [[frame], null])
  calm('the list')
})

test('a text becomes layers, is changed on both sides and saved', async () => {
  const { openSpec } = await load('specs')
  await openSpec()
  const input = field('Markdown', box())
  input.value = '# 버튼\n\n설명 글\n\n- 하나\n- 둘\n\n::instance{component="없는 것"}\n'
  button('만들기', box()).click()
  await settle()
  assert.match($('notice').textContent, /없는 것/)
  const [id] = state.selection, made = await ask('get_node', { id, depth: 1 }), text = made.children[1]
  assert.deepEqual([made.name, made.x >= 380, text.characters], ['버튼', true, '설명 글'])
  await ask('update_node', { ids: [text.id], set: { characters: '고친 글' } })
  await settle()
  button('Markdown 편집…', panel).click()
  await settle()
  const again = field('Markdown', box())
  assert.match(again.value, /^# 버튼\n\n고친 글\n\n- 하나/)
  again.value = again.value.replace('# 버튼', '# 단추')
  send(again, 'keydown', { key: 'Enter', metaKey: true })
  await settle()
  const now = await ask('get_node', { id, depth: 1 })
  assert.deepEqual([now.name, now.children[1].id], ['단추', text.id])
  button('Markdown으로 저장', panel).click()
  await settle()
  await wait(50)
  assert.match(await saved.at(-1).text(), /^# 단추\n\n고친 글/)
  calm('a spec')
})

test('a Markdown file opens as a document', async () => {
  const { openFile } = await load('files')
  await openFile(new MemoryFile(['---\ntitle: x\n---\n\n# 회의\n\n| 가 | 나 |\n| -- | -- |\n| 1 | 2 |\n'], '메모.md'))
  await settle()
  const { nodes } = await ask('query_nodes', { type: 'FRAME', name: '회의' })
  assert.equal(nodes.length, 1)
  assert.match((await ask('get_markdown', { id: nodes[0].id })).markdown, /^---\ntitle: x\n---\n\n# 회의\n\n\| 가 \| 나 \|/)
  calm('a file')
})

test.after(() => setTimeout(() => process.exit(process.exitCode ?? 0), 50))
