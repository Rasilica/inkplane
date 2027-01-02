// Team calls have a separate connection and never run in an invitation or a local file.
import { dialog, h, icon, iconButton, say, t } from './dom.js'
import { gathered } from './rtc.js'

export function callBar(path, mount) {
  const people = new Map()
  let socket = null, joined = false, waiting = false, mic = null, roster = null, deadline
  const join = iconButton('phone', t('음성 통화 참여'), open, { id: 'join-call' })
  const leave = iconButton('phone-off', t('통화 나가기'), end, { id: 'leave-call' })
  const audio = iconButton('volume-2', t('통화 소리 재생'), resume, { id: 'hear-call' })
  const input = iconButton('mic-off', t('마이크 켜기'), toggle, { id: 'call-mic' })
  const count = h('button', { type: 'button', id: 'call-people', onclick: list })
  const bar = h('span', { id: 'voice', hidden: true, role: 'group', 'aria-label': t('음성 통화'), style: { display: 'inline-flex', gap: '2px' } }, join, count, audio, input, leave)
  mount.prepend(bar)
  addEventListener('pagehide', end)
  document.addEventListener('freeze', end)
  render()
  return { online(on) { if (bar.hidden === on) bar.hidden = !on; if (!on && socket) end() } }

  function label(button, text) {
    button.title = text
    button.setAttribute('aria-label', text)
  }

  function render() {
    join.hidden = !!socket
    leave.hidden = !socket
    count.hidden = input.hidden = !joined
    input.disabled = waiting
    input.setAttribute('aria-pressed', String(!!mic))
    input.replaceChildren(icon(mic ? 'mic' : 'mic-off'))
    label(input, mic ? t('마이크 끄기') : t('마이크 켜기'))
    audio.hidden = ![...people.values()].some(p => p.blocked)
    if (!joined) { count.replaceChildren(); return }
    const total = people.size + 1
    count.replaceChildren(icon('headphones'), String(total))
    label(count, t('통화 참여자 {0}명', total))
    if (roster?.isConnected) showList()
  }

  function list() {
    roster = h('div', { 'aria-live': 'polite' })
    showList()
    dialog(t('통화 참여자'), roster)
  }

  function showList() {
    const names = [{ name: t('나'), muted: !mic }, ...people.values()]
    roster.replaceChildren(...names.map(p => {
      const state = p.failed ? t('연결 실패') : p.id && p.peer?.connectionState !== 'connected' ? t('연결 중…') : p.muted ? t('마이크 꺼짐') : t('마이크 켜짐')
      return h('div.row', {},
        icon(p.muted ? 'mic-off' : 'mic'),
        h('span.grow', { style: { overflowWrap: 'anywhere' } }, p.name),
        h('span', { style: { whiteSpace: 'nowrap', color: p.muted || p.failed ? 'var(--light)' : 'var(--part)' } }, state))
    }))
  }

  function send(note) {
    if (socket?.readyState === 1) socket.send(JSON.stringify(note))
  }

  function open() {
    if (socket || bar.hidden) return
    if (!globalThis.RTCPeerConnection) { say(t('이 브라우저에서는 음성 통화를 지원하지 않습니다.'), true); return }
    const url = new URL(path, location)
    url.protocol = url.protocol.replace('http', 'ws')
    const here = socket = new WebSocket(url)
    // Direct media can outlive a stalled server, so require fresh access checks.
    function arm() {
      clearTimeout(deadline)
      deadline = setTimeout(() => {
        if (here === socket) { end(); say(t('통화 연결이 끊겼습니다.'), true) }
      }, 30000)
    }
    arm()
    here.onmessage = event => {
      if (here !== socket) return
      try {
        const note = JSON.parse(event.data)
        if (note.type === 'alive') arm()
        else receive(note)
      } catch { end(); say(t('통화에 연결하지 못했습니다.'), true) }
    }
    here.onclose = event => {
      if (here !== socket) return
      end()
      say(event.code === 4008 ? t('통화에는 최대 6명까지 참여할 수 있습니다.') : t('통화 연결이 끊겼습니다.'), true)
    }
    render()
  }

  function end() {
    clearTimeout(deadline)
    const old = socket
    socket = null
    joined = waiting = false
    old?.close()
    stopMic()
    for (const person of people.values()) release(person)
    people.clear()
    roster?.closest('dialog')?.close()
    roster = null
    render()
  }

  function receive(note) {
    if (note.type === 'welcome' && !joined) {
      joined = true
      for (const person of note.people) {
        people.set(person.id, person)
        connect(person)
      }
    } else if (note.type === 'joined') {
      people.set(note.person.id, note.person)
    } else if (note.type === 'left') {
      const person = people.get(note.id)
      if (person) release(person)
      people.delete(note.id)
    } else if (note.type === 'mute') {
      const person = people.get(note.id)
      if (person) person.muted = note.muted
    } else {
      const person = people.get(note.from)
      if (person && note.type === 'offer' && !person.peer) connect(person, note.sdp)
      if (person?.peer && note.type === 'answer') {
        person.peer.setRemoteDescription({ type: 'answer', sdp: note.sdp }).catch(() => failed(person))
      }
    }
    render()
  }

  function release(person) {
    if (person.peer) {
      person.peer.ontrack = person.peer.onconnectionstatechange = null
      person.peer.close()
      person.peer = person.sender = null
    }
    if (person.sound) {
      person.sound.pause()
      person.sound.srcObject = null
      person.sound = null
    }
    person.blocked = false
  }

  function failed(person) {
    if (people.get(person.id) !== person || person.failed) return
    person.failed = true
    release(person)
    render()
    say(t('통화에 연결하지 못했습니다.'), true)
  }

  async function play(person) {
    const sound = person.sound
    try { await sound.play(); person.blocked = false }
    catch { if (person.sound === sound) person.blocked = true }
    if (person.sound === sound) render()
  }

  function resume() { for (const person of people.values()) if (person.blocked) play(person) }

  // Only the newcomer offers. One audio transceiver works before and after microphone permission.
  async function connect(person, offer) {
    try {
      const peer = person.peer = new RTCPeerConnection({ iceServers: [] })
      peer.onconnectionstatechange = () => {
        if (peer.connectionState === 'failed') failed(person)
        else render()
      }
      peer.ontrack = ({ track }) => {
        if (track.kind !== 'audio' || person.peer !== peer) return
        person.sound ??= new Audio()
        person.sound.srcObject = new MediaStream([track])
        play(person)
      }
      if (offer) await peer.setRemoteDescription({ type: 'offer', sdp: offer })
      if (person.peer !== peer) return
      const channel = offer ? peer.getTransceivers()[0] : peer.addTransceiver('audio', { direction: 'sendrecv' })
      channel.direction = 'sendrecv'
      person.sender = channel.sender
      if (mic) await person.sender.replaceTrack(mic)
      await peer.setLocalDescription(offer ? await peer.createAnswer() : await peer.createOffer())
      await gathered(peer)
      if (person.peer === peer) send({ type: peer.localDescription.type, to: person.id, sdp: peer.localDescription.sdp })
    } catch { failed(person) }
  }

  function replace(track) {
    for (const person of people.values()) person.sender?.replaceTrack(track).catch(() => failed(person))
    send({ type: 'mute', muted: !track })
  }

  function stopMic() {
    if (!mic) return
    mic.onended = null
    mic.enabled = false
    mic.stop()
    mic = null
  }

  async function toggle() {
    if (!joined || waiting) return
    if (mic) { stopMic(); replace(null); render(); return }
    const here = socket
    waiting = true
    render()
    try {
      const stream = await navigator.mediaDevices.getUserMedia({ audio: true, video: false })
      const [track] = stream.getAudioTracks()
      for (const other of stream.getTracks()) if (other !== track || here !== socket) other.stop()
      if (here !== socket) return
      if (!track || track.readyState === 'ended') throw Error()
      mic = track
      mic.onended = () => { if (mic === track) { stopMic(); replace(null); render() } }
      replace(track)
    } catch {
      if (here === socket) say(t('마이크를 켜지 못했습니다. 기기와 브라우저 권한을 확인해 주세요.'), true)
    } finally {
      if (here === socket) { waiting = false; render() }
    }
  }
}
