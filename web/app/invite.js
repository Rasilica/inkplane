// Editing together without a server: two windows connect directly after exchanging a code.
import { ask } from './link.js'
import { attempt, dialog, h, say, t } from './dom.js'
import { keepRoom, linkChannel, linkWithin } from './share.js'
import { begin, colorAt, leave, newNumber, ownName } from './live.js'
import { file, keepNow, mayLeave, settled } from './files.js'
import { gathered } from './rtc.js'

const LONGEST = 32000
let room = null, guests = 0

const pack = value => btoa(String.fromCharCode(...new TextEncoder().encode(JSON.stringify(value))))

function unpack(code, type) {
  let value
  try { value = JSON.parse(new TextDecoder().decode(Uint8Array.from(atob(code.trim()), c => c.charCodeAt(0)))) } catch { /* said below */ }
  // Only a data channel is ever offered, never sound or video.
  if (code.length > LONGEST || value?.type !== type || typeof value.sdp !== 'string' || /^m=(?!application )/m.test(value.sdp)) throw Error(t('올바른 코드가 아닙니다. 상대가 보낸 코드 전체를 붙여 넣어 주세요.'))
  return value
}

/** A connection that fails never closes its channel by itself. */
const onFailure = (peer, f) => peer.addEventListener('connectionstatechange', () => { if (peer.connectionState === 'failed') f() })

async function openRoom() {
  if (file.live) return
  const own = { client: newNumber(), epoch: newNumber() }
  await ask('share', { name: 'room_open', data: own })
  await ask('share', { name: 'start', data: own })
  room = keepRoom(ask)
  const peers = new Set()
  const live = await begin({ dial: () => linkWithin(room, { name: ownName() || t('주최자'), color: colorAt(0), canEdit: true }) })
  live.peers = peers
  live.left = () => { room = null; for (const peer of peers) peer.close() }
}

/** An invitation for one person, and a function that takes their answer. */
async function invite(canEdit) {
  const peer = new RTCPeerConnection({ iceServers: [] }), link = linkChannel(peer.createDataChannel('inkplane-room'))
  await openRoom()
  file.live.peers.add(peer)
  let member = null
  const early = []
  link.onopen = async () => {
    const door = await room.enter({ name: member.name, color: colorAt(++guests), canEdit }, bytes => link.send(bytes))
    const take = bytes => door.receive(bytes).catch(error => { console.warn(error.message); link.close() })
    link.onmessage = take
    link.onclose = () => { door.leave(); peer.close(); file.live?.peers?.delete(peer) }
    early.splice(0).forEach(take)
    say(t('{0} 님이 들어왔습니다.', member.name))
  }
  link.onmessage = bytes => early.push(bytes)
  link.onclose = () => { peer.close(); file.live?.peers?.delete(peer) }
  onFailure(peer, () => { say(t('연결하지 못했습니다.'), true); link.onclose() })
  await peer.setLocalDescription(await peer.createOffer())
  await gathered(peer)
  return {
    code: pack({ type: 'offer', sdp: peer.localDescription.sdp, name: file.name }),
    async accept(code) {
      const { sdp, name } = unpack(code, 'answer')
      member = { name: String(name || t('손님')).slice(0, 60) }
      await peer.setRemoteDescription({ type: 'answer', sdp })
    },
  }
}

/** Answer an invitation. The document of this window makes room for the shared one. */
async function answer(code) {
  const { sdp, name } = unpack(code, 'offer')
  if (!await mayLeave()) return null
  const peer = new RTCPeerConnection({ iceServers: [] })
  const arrived = new Promise((done, fail) => {
    let link = null
    peer.ondatachannel = ({ channel }) => done(link = linkChannel(channel))
    onFailure(peer, () => { if (link) link.onclose?.({ final: true }); else { peer.close(); fail(Error(t('연결하지 못했습니다.'))) } })
  })
  await peer.setRemoteDescription({ type: 'offer', sdp })
  await peer.setLocalDescription(await peer.createAnswer())
  await gathered(peer)
  const joined = arrived.then(async link => {
    await keepNow()
    await ask('blank')
    await ask('share', { name: 'start', data: { client: newNumber() } })
    const live = await begin({ dial: () => link, arrived: () => settled(String(name ?? t('함께 편집하는 문서')), { changed: true }) })
    live.left = () => peer.close()
  })
  return { code: pack({ type: 'answer', sdp: peer.localDescription.sdp, name: ownName() }), joined }
}

function area(props) { const el = h('textarea', { rows: 4, spellcheck: false, ...props }); return [h('label.field.text', el), el] }

function codeOut(label, code) {
  const [box, el] = area({ readOnly: true, value: code, 'aria-label': label })
  el.onfocus = () => el.select()
  return h('div.stack', h('h4', label), box, h('button.wide', { type: 'button', onclick: () => attempt(async () => { await navigator.clipboard.writeText(code); say(t('복사했습니다.')) }) }, t('코드 복사')))
}

function codeIn(label, button, take) {
  const [box, el] = area({ 'aria-label': label })
  const go = h('button.wide', { type: 'button', onclick: () => attempt(async () => { go.disabled = true; try { await take(el.value) } finally { go.disabled = false } }) }, button)
  return h('div.stack', h('h4', label), box, go)
}

export function openInvite() {
  const name = h('input', { value: ownName(), maxLength: 60, 'aria-label': t('내 이름'), placeholder: t('다른 사람에게 보일 이름'), onchange: () => localStorage.setItem('inkplane.name', name.value.trim()) })
  const canEdit = h('input', { type: 'checkbox', checked: true }), steps = h('div.stack')
  const make = () => attempt(async () => {
    const { code, accept } = await invite(canEdit.checked)
    steps.replaceChildren(codeOut(t('1. 이 초대 코드를 상대에게 보내세요.'), code), codeIn(t('2. 상대가 보낸 응답 코드를 붙여 넣으세요.'), t('연결'), async text => { await accept(text); box.close() }))
  })
  const join = codeIn(t('받은 초대 코드'), t('참여'), async text => {
    const got = await answer(text)
    if (!got) return
    steps.replaceChildren(codeOut(t('이 응답 코드를 초대한 사람에게 보내세요. 상대가 입력하면 문서가 열립니다.'), got.code))
    attempt(async () => { await got.joined; box.close() })
  })
  const box = dialog(t('함께 편집'), h('div.stack.invite',
    h('p.hint', t('같은 네트워크에 있는 사람과 서버 없이 연결합니다. 문서는 두 컴퓨터 사이에서만 오갑니다.')),
    h('label.field.text', name),
    file.live ? h('button.wide', { type: 'button', onclick: () => attempt(async () => { await leave(); box.close() }) }, t('함께 편집 끝내기')) : null,
    file.live && !room ? null : h('div.stack', h('h4', t('내 문서에 초대하기')), h('label.check', canEdit, t('편집 허용')), h('button.wide.primary', { type: 'button', onclick: make }, t('초대 코드 만들기'))),
    steps,
    file.live ? null : join))
}
