// Windows around a room, with the real engine and the code of the page.
import assert from 'node:assert/strict'
import test from 'node:test'
import { until, windowOf } from './window.mjs'
import { keepRoom, linkChannel, linkWithin, share } from '../app/share.js'

test('the loaded event identifies the accepted base file', async () => {
  const line = { close() {}, send() {} }
  const from = new Blob(['base']), over = new Blob(['changes'])
  const ask = async (name, data) => {
    if (name === 'share_load') {
      assert.equal(data.from, from)
      assert.equal(data.over, over)
      return { note: { events: [{ kind: 'loaded' }] }, messages: [] }
    }
    return { note: { events: [{ kind: 'reload' }] }, messages: [] }
  }
  const seen = []
  const live = share({ ask, dial: () => line, load: async () => ({ from, over, seq: 7 }),
    tell(event, base) { if (event.kind === 'loaded') seen.push(base) } })
  live.open()
  line.onopen()
  await until(() => seen.length, 'the replacement was accepted')
  live.close()
  assert.equal(seen[0], from)
})

test('people edit together, lose the connection and find each other again', async () => {
  const host = await windowOf(), guest = await windowOf()
  const { id: box } = await host('create_node', { type: 'RECTANGLE', name: 'Box', width: 100, height: 50 })
  await host('share', { name: 'room_open', data: { client: 1, epoch: 5 } })
  await host('share', { name: 'start', data: { client: 1, epoch: 5 } })
  await guest('share', { name: 'start', data: { client: 2 } })
  const room = keepRoom(host)
  let line
  const open = (ask, name) => share({ ask, dial: () => line = linkWithin(room, { name, color: '#ff0000', canEdit: true }), tell() {} })
  const mine = open(host, 'Host')
  mine.open()
  await until(() => mine.now.isJoined, 'the host is in its room')
  const theirs = open(guest, 'Guest')
  theirs.open()
  await until(() => theirs.now.isJoined && mine.now.people.length === 1, 'the guest is in')
  assert.equal(mine.now.people[0].name, 'Guest')

  const edit = async (ask, side, set) => { await ask('update_node', { id: box, set }); side.changed() }
  const look = async ask => (await ask('query_nodes', { name: 'Box', full: true })).nodes[0]
  await edit(guest, theirs, { x: 40 })
  await until(async () => (await look(host)).x === 40, 'the host sees the move')

  // Both go on while the line is cut.
  line.close()
  await until(() => !theirs.now.isOnline, 'the line is cut')
  await edit(guest, theirs, { y: 25 })
  await edit(host, mine, { opacity: .5 })
  assert.equal(theirs.now.isSettled, false)
  await until(() => theirs.now.isJoined && theirs.now.isSettled, 'the guest is back')
  await until(async () => (await look(host)).y === 25 && (await look(guest)).opacity === .5, 'both have both changes')

  theirs.here({ page: '0:1', x: 3, y: 4, selection: [box] })
  await until(() => mine.now.people[0]?.state.includes('"x":3'), 'the host sees the pointer')
  theirs.close()
  await until(() => !mine.now.people.length, 'the guest has left')
  mine.close()
})

test('a data channel carries large messages in pieces', async () => {
  const ends = [{ readyState: 'open', bufferedAmount: 0 }, { readyState: 'open', bufferedAmount: 0 }]
  const links = ends.map((end, i) => { end.send = data => ends[1 - i].onmessage({ data: data.buffer.slice(data.byteOffset, data.byteOffset + data.byteLength) }); return linkChannel(end) })
  const got = []
  links[1].onmessage = bytes => got.push(bytes)
  const large = Uint8Array.from({ length: 200000 }, (_, i) => i % 251)
  links[0].send(large)
  links[0].send(new Uint8Array())
  links[0].send(Uint8Array.of(1, 2, 3, 4))
  assert.deepEqual(got.map(b => b.length), [200000, 0, 4])
  assert.deepEqual(got[0], large)
})

test('a guest whose channel opened before the window was ready still joins', async () => {
  const host = await windowOf(), guest = await windowOf()
  await host('create_node', { type: 'RECTANGLE', name: 'Box', width: 100, height: 50 })
  await host('share', { name: 'room_open', data: { client: 1, epoch: 5 } })
  await host('share', { name: 'start', data: { client: 1, epoch: 5 } })
  await guest('share', { name: 'start', data: { client: 2 } })
  const room = keepRoom(host), ends = [{ readyState: 'open', bufferedAmount: 0 }, { readyState: 'open', bufferedAmount: 0 }]
  ends.forEach((end, i) => {
    end.send = data => ends[1 - i].onmessage({ data: data.buffer.slice(data.byteOffset, data.byteOffset + data.byteLength) })
    end.close = () => { end.readyState = 'closed'; end.onclose() }
  })
  const [near, theirs] = ends.map(linkChannel)
  const door = room.enter({ name: 'Guest', color: '#ff0000', canEdit: true }, bytes => near.send(bytes))
  near.onmessage = async bytes => (await door).receive(bytes)
  near.onclose = () => {}
  // The browser says so once, while the guest still makes room for the document.
  for (const end of ends) end.onopen()
  const joined = share({ ask: guest, dial: () => theirs, tell() {} })
  joined.open()
  await until(async () => joined.now.isJoined && (await guest('query_nodes', { name: 'Box' })).nodes.length === 1, 'the document is here')
  joined.close()
})
