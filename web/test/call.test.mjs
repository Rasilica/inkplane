// No media devices, no network and no speakers. The page owns every track it starts.
import assert from 'node:assert/strict'
import test from 'node:test'
import { setImmediate as tick } from 'node:timers/promises'
import { FakeEvent, openPage } from './dom.mjs'
import { load } from './modules.mjs'

const { callBar } = await load('call')
const $ = id => document.getElementById(id)
const path = '/design/8/call'
const sdp = 'v=0\r\nm=audio 9 UDP/TLS/RTP/SAVPF 111\r\n'
const person = { id: 1, name: '가나 <script>', muted: true }

function room() {
  openPage('<div id="actions"></div><div id="notice"></div>', { location: new URL('http://127.0.0.1:3000/design/8') })
  const sockets = [], peers = [], sounds = [], tracks = []
  const stream = () => {
    const track = { kind: 'audio', enabled: true, stop() { this.stopped = true } }
    tracks.push(track)
    return { getTracks: () => [track], getAudioTracks: () => [track] }
  }
  navigator.mediaDevices = { getUserMedia: async settings => {
    assert.deepEqual(settings, { audio: true, video: false })
    return stream()
  } }
  globalThis.WebSocket = class {
    constructor(url) { this.url = String(url); this.readyState = 1; this.sent = []; sockets.push(this) }
    send(text) { this.sent.push(JSON.parse(text)) }
    hear(note) { this.onmessage?.({ data: JSON.stringify(note) }) }
    close() { this.closed = true; this.readyState = 3 }
  }
  globalThis.Audio = class {
    constructor() { sounds.push(this) }
    async play() { if (this.blocked) throw Error('gesture needed'); this.playing = true }
    pause() { this.playing = false }
  }
  globalThis.MediaStream = class { constructor(tracks) { this.tracks = tracks } }
  globalThis.RTCPeerConnection = class extends EventTarget {
    constructor(config) {
      super()
      assert.deepEqual(config.iceServers, [])
      this.iceGatheringState = 'complete'
      this.connectionState = 'new'
      this.sender = { async replaceTrack(track) { this.track = track } }
      this.transceiver = { sender: this.sender, direction: 'recvonly' }
      peers.push(this)
    }
    addTransceiver(kind, options) { assert.equal(kind, 'audio'); this.transceiver.direction = options.direction; return this.transceiver }
    getTransceivers() { return [this.transceiver] }
    async createOffer() { return { type: 'offer', sdp } }
    async createAnswer() { return { type: 'answer', sdp } }
    async setLocalDescription(desc) { this.localDescription = desc }
    async setRemoteDescription(desc) { this.remoteDescription = desc }
    close() { this.closed = true }
  }
  const bar = callBar(path, $('actions'))
  function join(people = []) {
    bar.online(true)
    $('join-call').click()
    const socket = sockets.at(-1)
    socket.hear({ type: 'welcome', you: 2, people })
    return socket
  }
  return { bar, sockets, peers, sounds, tracks, stream, join }
}

test('a team call is opt-in, audio only and starts muted, even after reconnecting', async () => {
  const { bar, sockets, peers, tracks, join } = room()
  assert.equal($('voice').hidden, true)
  bar.online(true)
  assert.equal(sockets.length, 0)
  const socket = join([person])
  await tick()
  assert.equal(socket.url, 'ws://127.0.0.1:3000' + path)
  assert.equal(tracks.length, 0)
  assert.equal($('call-mic').getAttribute('aria-pressed'), 'false')
  assert.equal(peers[0].transceiver.direction, 'sendrecv')
  assert.deepEqual(socket.sent, [{ type: 'offer', to: 1, sdp }])
  socket.hear({ type: 'answer', from: 1, sdp })
  await tick()
  assert.deepEqual(peers[0].remoteDescription, { type: 'answer', sdp })
  $('call-mic').click()
  await tick()
  assert.equal(peers[0].sender.track, tracks[0])
  assert.equal($('call-mic').getAttribute('aria-pressed'), 'true')
  assert.deepEqual(socket.sent.at(-1), { type: 'mute', muted: false })
  socket.hear({ type: 'joined', person: { ...person, id: 3 } })
  socket.hear({ type: 'offer', from: 3, sdp })
  await tick()
  assert.equal(peers[1].transceiver.direction, 'sendrecv')
  assert.equal(peers[1].sender.track, tracks[0])
  assert.deepEqual(socket.sent.at(-1), { type: 'answer', to: 3, sdp })
  socket.hear({ type: 'mute', id: 1, muted: false })
  $('call-people').click()
  assert.match(document.querySelector('dialog').textContent, /가나 <script>/)
  assert.equal(document.querySelector('script'), null)
  document.querySelector('dialog').close()
  $('call-mic').click()
  await tick()
  assert.ok(tracks[0].stopped)
  assert.equal(peers[0].sender.track, null)
  assert.deepEqual(socket.sent.at(-1), { type: 'mute', muted: true })
  $('call-mic').click()
  await tick()
  bar.online(false)
  assert.ok(socket.closed && peers.every(p => p.closed) && tracks.every(t => t.stopped))
  assert.equal($('voice').hidden, true)
  bar.online(true)
  assert.equal(sockets.length, 1)
  join()
  assert.equal(tracks.length, 2)
  assert.equal($('call-mic').getAttribute('aria-pressed'), 'false')
  $('leave-call').click()
  assert.ok(sockets[1].closed)
})

test('denied and late permissions never enable a microphone in another call', async () => {
  const { join, stream, tracks } = room()
  const socket = join()
  navigator.mediaDevices.getUserMedia = async () => { throw Error('denied') }
  $('call-mic').click()
  await tick()
  assert.equal($('call-mic').disabled, false)
  assert.equal($('call-mic').getAttribute('aria-pressed'), 'false')
  assert.match($('notice').textContent, /마이크/)
  let grant
  navigator.mediaDevices.getUserMedia = () => new Promise(resolve => { grant = resolve })
  $('call-mic').click()
  assert.equal($('call-mic').disabled, true)
  $('leave-call').click()
  const again = join()
  grant(stream())
  await tick()
  assert.ok(tracks[0].stopped)
  assert.deepEqual(socket.sent, [])
  assert.deepEqual(again.sent, [])
  again.onclose({ code: 4003 })
  assert.equal($('join-call').hidden, false)
})

test('blocked playback offers a retry, leaving releases media, and pagehide stops capture', async () => {
  const { join, peers, sounds, tracks } = room()
  const socket = join([person])
  await tick()
  const peer = peers[0]
  const play = Audio.prototype.play
  Audio.prototype.play = async () => { throw Error('blocked') }
  peer.ontrack({ track: { kind: 'audio' } })
  await tick()
  assert.equal($('hear-call').hidden, false)
  Audio.prototype.play = play
  $('hear-call').click()
  await tick()
  assert.ok(sounds[0].playing)
  assert.equal($('hear-call').hidden, true)
  socket.hear({ type: 'left', id: 1 })
  assert.ok(!sounds[0].playing && peer.closed)
  assert.equal(sounds[0].srcObject, null)
  $('call-mic').click()
  await tick()
  tracks[0].onended()
  assert.equal($('call-mic').getAttribute('aria-pressed'), 'false')
  $('call-mic').click()
  await tick()
  view.dispatchEvent(new FakeEvent('pagehide'))
  assert.ok(socket.closed && tracks[1].stopped)
})

test('a full room, a lost server or a failed peer never auto-redials', async () => {
  const { bar, sockets, peers, join, tracks } = room()
  bar.online(true)
  $('join-call').click()
  sockets[0].onclose({ code: 4008 })
  assert.match($('notice').textContent, /6/)
  const socket = join([person])
  await tick()
  peers[0].connectionState = 'failed'
  peers[0].onconnectionstatechange()
  assert.ok(peers[0].closed)
  $('call-mic').click()
  await tick()
  socket.onclose({ code: 1006 })
  assert.ok(tracks[0].stopped)
  assert.equal(sockets.length, 2)
  assert.equal($('join-call').hidden, false)
})

test('ICE waits for the local description and releases its handler on completion or timeout', async t => {
  const { gathered } = await load('rtc')
  const peer = Object.assign(new EventTarget(), { iceGatheringState: 'gathering' })
  t.mock.timers.enable({ apis: ['setTimeout'] })
  let ran = 0
  const first = gathered(peer).then(() => ran++)
  peer.dispatchEvent(new Event('icegatheringstatechange'))
  await Promise.resolve()
  assert.equal(ran, 0)
  peer.iceGatheringState = 'complete'
  peer.dispatchEvent(new Event('icegatheringstatechange'))
  await first
  assert.equal(ran, 1)
  peer.iceGatheringState = 'gathering'
  const again = gathered(peer).then(() => ran++)
  t.mock.timers.tick(4000)
  await again
  assert.equal(ran, 2)
})

test('no WebRTC or invalid signaling does not open a microphone', () => {
  const { bar, sockets, tracks } = room()
  const Peer = globalThis.RTCPeerConnection
  bar.online(true)
  globalThis.RTCPeerConnection = undefined
  $('join-call').click()
  assert.match($('notice').textContent, /지원하지/)
  assert.equal(sockets.length, 0)
  globalThis.RTCPeerConnection = Peer
  $('join-call').click()
  sockets[0].onmessage({ data: 'broken' })
  assert.equal(sockets[0].closed, true)
  assert.equal(tracks.length, 0)
  assert.equal($('join-call').hidden, false)
})

test('leaving while a peer is being set up never sends an offer in a later call', async () => {
  const { join, peers } = room()
  const first = join([person])
  $('leave-call').click()
  const second = join()
  await tick()
  assert.ok(peers[0].closed)
  assert.equal(first.sent.length, 0)
  assert.equal(second.sent.length, 0)
  $('leave-call').click()
})

test('direct audio ends when document access can no longer be checked, even without a close event', async t => {
  t.mock.timers.enable({ apis: ['setTimeout'] })
  const { join, tracks, peers, sockets } = room()
  const socket = join([person])
  $('call-mic').click()
  await tick()
  for (let step = 0; step < 4; step++) {
    t.mock.timers.tick(10000)
    socket.hear({ type: 'alive' })
  }
  assert.ok(!socket.closed && tracks[0].enabled)
  t.mock.timers.tick(31000)
  assert.equal(socket.closed, true)
  assert.ok(peers[0].closed && tracks[0].stopped)
  assert.equal($('join-call').hidden, false)
  assert.equal($('call-people').textContent, '')
  assert.equal(sockets.length, 1)
})
