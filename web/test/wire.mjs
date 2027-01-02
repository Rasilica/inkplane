// Two processes that connect as two browsers would with WebRTC. Only the network is made up:
// codes, channels and the room are those of the window.
export function wire(port) {
  const peers = []
  class Channel {
    readyState = 'connecting'; bufferedAmount = 0
    constructor(peer) { this.peer = peer }
    send(data) { if (this.readyState !== 'open') throw Error('InvalidStateError'); port.send({ wire: 'data', data: Buffer.from(data.buffer ?? data, data.byteOffset ?? 0, data.byteLength).toString('base64') }) }
    open() { this.readyState = 'open'; this.onopen?.() }
    close() { if (this.readyState === 'closed') return; port.send({ wire: 'close' }); this.shut() }
    shut() { if (this.readyState === 'closed') return; this.readyState = 'closed'; setTimeout(() => this.onclose?.()) }
  }
  globalThis.RTCPeerConnection = class {
    iceGatheringState = 'complete'; connectionState = 'new'; listeners = []
    constructor() { peers.push(this) }
    addEventListener(type, f) { this.listeners.push([type, f]) }
    createDataChannel() { return this.channel = new Channel(this) }
    async createOffer() { return { type: 'offer', sdp: 'v=0\r\nm=application 9 UDP/DTLS/SCTP webrtc-datachannel\r\n' } }
    async createAnswer() { return { type: 'answer', sdp: 'v=0\r\nm=application 9 UDP/DTLS/SCTP webrtc-datachannel\r\n' } }
    async setLocalDescription(one) { this.localDescription = one }
    async setRemoteDescription({ type }) { if (type === 'answer') { port.send({ wire: 'open' }); this.channel.open() } }
    fail() { this.connectionState = 'failed'; for (const [type, f] of this.listeners) if (type === 'connectionstatechange') f() }
    close() { this.channel?.close() }
  }
  port.on('message', ({ wire, data }) => {
    const peer = peers.at(-1)
    // As in a browser, the channel of the guest is open when it is handed over.
    if (wire === 'open') { peer.channel = new Channel(peer); peer.ondatachannel({ channel: peer.channel }); peer.channel.open() }
    if (wire === 'data') { const bytes = Buffer.from(data, 'base64'); peer.channel.onmessage({ data: bytes.buffer.slice(bytes.byteOffset, bytes.byteOffset + bytes.length) }) }
    if (wire === 'close') peer.channel.shut()
  })
  return peers
}
