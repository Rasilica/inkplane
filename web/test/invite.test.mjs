// Inviting somebody without a server: the codes, the shared document and how it ends.
import assert from 'node:assert/strict'
import { fork } from 'node:child_process'
import test from 'node:test'
import { handsOf } from './hands.mjs'
import { load } from './modules.mjs'
import { openWindow, wait } from './page.mjs'
import { until } from './window.mjs'
import { wire } from './wire.mjs'

const child = fork(new URL('guest.mjs', import.meta.url), { stdio: ['ignore', 'inherit', 'inherit', 'ipc'] }), waiting = new Map()
child.on('message', ({ turn, answer }) => { if (!turn) return; waiting.get(turn)?.(answer); waiting.delete(turn) })
const isReady = new Promise(done => waiting.set(-1, done))
let turn = 0
const guest = async (name, arg) => { const mine = ++turn, answer = await new Promise(done => { waiting.set(mine, done); child.send({ turn: mine, name, arg }) }); if (answer?.error) throw Error(answer.error); return answer }
test.after(() => { child.kill(); setTimeout(() => process.exit(process.exitCode ?? 0), 50) })

const w = await openWindow({}), { $, ask, page, state } = w
const peers = wire(child), { button, calm, settle } = await handsOf(w), { openInvite } = await load('invite'), { file } = await load('files')
const names = async () => (await ask('query_nodes', { type: 'RECTANGLE' })).nodes.map(n => n.name)
const draw = name => ask('create_node', { type: 'RECTANGLE', name, width: 10, height: 10 })
const box = () => page.querySelector('dialog')

test('a guest joins with two codes, both edit, and each keeps the document afterwards', async () => {
  await ask('state')
  await isReady
  await draw('주최자의 상자')
  openInvite()
  button('초대 코드 만들기', box()).click()
  await until(() => box().querySelectorAll('textarea').some(t => t.readOnly), 'there is a code')
  const code = box().querySelectorAll('textarea').find(t => t.readOnly).value
  const field = () => box().querySelectorAll('textarea').find(t => t.getAttribute('aria-label')?.startsWith('2.'))

  // Something else than the answer is refused and can be corrected.
  field().value = code
  button('연결', box()).click()
  await until(() => w.said.some(text => /올바른 코드가 아닙니다/.test(text)), 'it says so')
  field().value = await guest('answer', code)
  button('연결', box()).click()
  await until(async () => (await guest('look')).names.includes('주최자의 상자'), 'the document arrives')
  assert.equal(box(), null)
  await until(() => file.live.now.people.length === 1, 'the host sees the guest')
  assert.equal(file.live.now.people[0].name, '손님 하나')
  assert.ok(w.said.includes('손님 하나 님이 들어왔습니다.'))
  await guest('draw', '손님의 상자')
  await until(async () => (await names()).includes('손님의 상자'), 'the host has it')
  await draw('마지막')
  await until(async () => (await guest('look')).names.length === 3, 'the guest has it')
  assert.deepEqual((await guest('look')).errors, [])

  openInvite()
  button('함께 편집 끝내기', box()).click()
  const told = []
  await until(async () => { const now = await guest('look'); told.push(...now.said); return now.people === null && told.some(text => /연결을 종료했습니다/.test(text)) }, 'the guest is told')
  assert.equal((await guest('look')).names.length, 3)
  await settle()
  assert.equal(file.live, null)
  w.errors.splice(0)
  calm('inviting')
})

test('a connection that is never made is told and leaves nothing behind', async () => {
  openInvite()
  button('초대 코드 만들기', box()).click()
  await until(() => box().querySelectorAll('textarea').some(t => t.readOnly), 'there is a code')
  peers.at(-1).fail()
  await until(() => w.said.includes('연결하지 못했습니다.'), 'it says so')
  assert.equal(file.live.peers.size, 0)
  button('초대 코드 만들기', box()).click()
  await wait(50)
  assert.equal(file.live.peers.size, 1, 'another try is possible')
  await draw('계속')
  assert.ok((await names()).includes('계속'))
  w.errors.splice(0)
  calm('failing')
})
