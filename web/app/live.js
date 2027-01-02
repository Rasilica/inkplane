// People in the same document: joining, who is here, and where they point.
import { ask, onState, state } from './link.js'
import { $, debounce, h, say, t, why } from './dom.js'
import { addPainter, badge, corners, redraw, refreshLabels } from './overlay.js'
import { fit, MAX, resend, seen, toPage, toScreen } from './view.js'
import { linkSocket, share } from './share.js'
import { file, settled, tell } from './files.js'
import { followPaper } from './page.js'
import { forgetKept, keepPending, kept, LARGE, pendingSlot } from './copies.js'
import { setTab } from './panel.js'
import { goTo } from './parts.js'
import { callBar } from './call.js'

const COLORS = ['#e5484d', '#0091ff', '#30a46c', '#f76808', '#8e4ec6', '#e93d82', '#12a594', '#ad7f58']
const PLACE = 50, KEEP = 2000

/** What the server that sent this page said about its document, or null for a page on its own. */
export const hosted = JSON.parse($('hosted')?.textContent || 'null')
export const colorAt = i => COLORS[i % COLORS.length]
export const newNumber = () => Math.floor(Math.random() * 2 ** 48) + 1
export const ownName = () => localStorage.getItem('inkplane.name') ?? ''

let voice
let boxes = new Map(), pointer = null, waiting = 0, followed = 0, told = 0

const places = () => (file.live?.now.people ?? []).map(one => {
  let at = {}
  try { at = JSON.parse(one.state || '{}') } catch { /* a page of another version */ }
  return { ...one, at }
})

// ── Joining ──────────────────────────────────────────────────────────────

/** Begin to share what the engine holds. Settles when the document is there. */
export function begin(options) {
  return new Promise((done, fail) => {
    let isFirst = true
    const live = share({
      ask,
      ...options,
      async tell(event, base) {
        if (file.live !== live) return
        if (event.kind === 'loaded') file.base = base ?? null
        if (event.kind === 'loaded' || (event.kind === 'joined' && isFirst)) {
          if (isFirst) { isFirst = false; await options.arrived?.(); done(live) } else { await followPaper(); await refreshLabels(); resend() }
        }
        if (event.kind === 'people' || event.kind === 'changed') { drawPeople(); lookAround() }
        if (event.kind === 'refused') say(t('보기 권한만 있어서 변경을 적용하지 않았습니다.'), true)
        if (event.kind === 'overlap' && Date.now() - told > 15000) { told = Date.now(); say(t('다른 사람이 같은 값을 바꾸고 있습니다. 나중에 바꾼 값이 남습니다.')) }
        if (event.kind === 'ended') { await leave(); if (isFirst) fail(Error(event.reason || t('연결하지 못했습니다.'))); else say(event.reason ? why(Error(event.reason)) : t('연결을 종료했습니다. 문서를 파일로 저장해 주세요.'), true) }
        if (event.kind === 'now') showState()
      },
    })
    file.live = live
    live.hosted = !!options.hosted
    live.saves = !!hosted?.saves && live.hosted
    if (options.slot) {
      live.slot = options.slot
      live.keep = () => {
        clearTimeout(live.timer)
        live.timer = 0
        return live.writing = (live.writing ?? Promise.resolve()).then(() => remember(live))
      }
    }
    live.open()
  })
}

/** Stop sharing. The document stays open here. */
export async function leave() {
  const { live } = file
  if (!live) return
  voice?.online(false)
  file.live = null
  live.close()
  clearTimeout(live.timer)
  await live.writing
  live.slot?.release()
  live.left?.()
  await ask('share', { name: 'stop' }).catch(() => {})
  boxes = new Map()
  drawPeople()
  showState()
  $('kept').textContent = ''
  redraw()
}

async function answered(url, options) {
  const answer = await fetch(url, options)
  if (!answer.ok) throw Error(t('문서를 받지 못했습니다. ({0})', answer.status))
  return answer
}

async function fetchDocument() {
  const answer = await answered(hosted.file, { cache: 'no-store' })
  const base = answer.headers.get('x-base'), seq = Number(answer.headers.get('x-seq')), body = await answer.blob()
  const from = base ? await (await answered(base)).blob() : body
  return base ? { from, over: body, seq } : { from, seq }
}

/** Open the document of the server, with changes that did not reach it the last time. */
export async function joinHosted() {
  const client = newNumber()
  let slot
  try {
    slot = await pendingSlot(hosted.room, client)
    const left = await kept(slot.key)
    if (left) {
      await ask('open', { from: left.base ?? left.file, over: left.base ? left.file : undefined })
      await ask('share_resume', { pending: left.pending })
      file.base = left.base ?? left.file
      slot.hasCopy = true
      slot.base = left.base
    }
  } catch {
    slot?.release()
    slot = { key: hosted.room + '::' + client, release() {} }
    say(t('이 브라우저의 변경을 복구하지 못해 서버 문서를 엽니다.'), true)
  }
  if (!slot.hasCopy) {
    file.base = null
    await ask('blank')
    await ask('share', { name: 'start', data: { client } })
  }
  const url = new URL(hosted.socket, location)
  url.protocol = url.protocol.replace('http', 'ws')
  if (ownName()) url.searchParams.set('name', ownName())
  if (hosted.disk) url.searchParams.set('disk', '1')
  await begin({ hosted: true, slot, disk: hosted.disk, dial: () => linkSocket(url), load: hosted.file && fetchDocument, arrived: () => settled(hosted.name, { id: slot.key, base: file.base }) })
}

/** Keep changes the server does not have yet in the browser. */
async function remember(live) {
  if (live !== file.live) return false
  const { slot } = live, version = state.version
  try {
    if (!live.isSaved) {
      const base = file.base?.size > LARGE ? file.base : null
      live.flush()
      const copy = await ask('share_keep', { light: !!base })
      await keepPending(slot.key, { ...copy, base: base === slot.base ? undefined : base })
      slot.hasCopy = true
      slot.base = base
    }
    if (live === file.live && live.isSaved && live.now.isJoined && slot.hasCopy) {
      await forgetKept(slot.key)
      slot.hasCopy = false
      slot.base = null
    }
    live.now.copyFailed = false
    return version === state.version
  } catch (error) {
    console.error(error)
    live.now.copyFailed = !live.isSaved
    return false
  } finally {
    if (live === file.live) showState(false)
  }
}

function showState(schedule = true) {
  const { live } = file, el = $('kept')
  voice?.online(!!live?.hosted && live.now.isJoined && live.now.isOnline)
  const isViewing = !!live && !live.now.canEdit
  if (document.body.classList.contains('viewing') !== isViewing) {
    document.body.classList.toggle('viewing', isViewing)
    setTab(isViewing ? 'inspect' : 'design')
  }
  if (!live?.hosted) return
  const { isOnline, saveFailed, copyFailed, canEdit } = live.now
  const failed = saveFailed || (copyFailed && !live.isSaved)
  el.dataset.state = !isOnline || failed ? 'failed' : live.isSaved ? 'done' : 'waiting'
  el.textContent = failed ? t('자동 저장 실패') : !isOnline ? t('연결이 끊겼습니다. 다시 연결하는 중…') : !canEdit ? t('보기 전용') : !hosted.saves ? t('함께 편집 중') : live.isSaved ? t('저장됨') : t('저장하는 중…')
  el.title = failed ? t('파일 메뉴에서 다른 이름으로 저장해 주세요.') : !isOnline && live.slot?.hasCopy ? t('그동안의 변경은 이 브라우저에 보관하고 연결되면 보냅니다.') : ''
  if (schedule && live.keep && (!live.isSaved || live.slot.hasCopy)) live.timer ||= setTimeout(live.keep, KEEP)
  tell()
}

// ── Who is here ──────────────────────────────────────────────────────────

function drawPeople() {
  const people = places()
  if (!people.some(one => one.id === followed)) followed = 0
  $('people').replaceChildren(...people.map(one => {
    const label = one.name + (one.canEdit ? '' : ` (${t('보기 전용')})`)
    return h('button.face', { type: 'button', title: label, 'aria-label': t('{0} 따라가기', label), 'aria-pressed': String(followed === one.id), style: { background: one.color }, onclick: () => { followed = followed === one.id ? 0 : one.id; drawPeople() } }, [...one.name][0]?.toUpperCase() ?? '?')
  }))
  const lead = people.find(one => one.id === followed)
  if (lead) follow(lead.at)
  redraw()
}

async function follow({ page, seen: area }) {
  if (!Array.isArray(area)) return
  if (page && page !== state.page) await ask('set_page', { id: page }).catch(() => {})
  fit(area, 0, MAX)
}

/** Find the layers others have selected. */
const lookAround = debounce(async () => {
  const here = places().filter(one => one.at.page === state.page && one.at.selection?.length)
  const found = await Promise.all(here.map(async one => [one.id, await ask('boxes', { ids: one.at.selection })])).catch(() => [])
  boxes = new Map(found)
  redraw()
}, 40)

function paint(ink) {
  for (const { id, name, color, at } of places()) {
    if (at.page !== state.page) continue
    ink.strokeStyle = color
    ink.lineWidth = 1.5
    for (const box of boxes.get(id) ?? []) {
      ink.beginPath()
      corners(box).forEach(([x, y], i) => ink[i ? 'lineTo' : 'moveTo'](x, y))
      ink.closePath()
      ink.stroke()
    }
    if (typeof at.x !== 'number' || typeof at.y !== 'number') continue
    const [x, y] = toScreen(at.x, at.y)
    ink.beginPath()
    for (const [i, [dx, dy]] of [[0, 0], [4.5, 15], [7.5, 9], [14, 7]].entries()) ink[i ? 'lineTo' : 'moveTo'](x + dx, y + dy)
    ink.closePath()
    ink.fillStyle = color
    ink.fill()
    ink.strokeStyle = '#fff'
    ink.lineWidth = 1
    ink.stroke()
    ink.font = '500 11px Inter, system-ui, sans-serif'
    badge(name, x + 15 + ink.measureText(name).width / 2, y + 23, color)
  }
}

function tellPlace() {
  waiting ||= setTimeout(() => {
    waiting = 0
    const [x, y] = pointer ? toPage(...pointer) : []
    file.live?.here({ page: state.page, x, y, selection: state.selection.slice(0, 50), seen: seen() })
  }, PLACE)
}

/** For the page of the server around this one. */
function offer() {
  globalThis.inkplane = {
    isSettled: () => file.live?.isSaved ?? true,
    selection: () => Promise.all(state.selection.map(async id => ({ id, name: (await ask('get_node', { id })).name }))),
    show: id => goTo(id).then(() => true, () => false),
  }
}

export function startLive(canvas) {
  if (hosted) offer()
  if (hosted?.call) voice = callBar(hosted.call, $('actions'))
  $('people').setAttribute('aria-label', t('함께 편집하는 사람'))
  addPainter(paint)
  canvas.addEventListener('pointermove', event => { pointer = [event.offsetX, event.offsetY]; if (file.live) tellPlace() })
  canvas.addEventListener('pointerleave', () => { pointer = null; if (file.live) tellPlace() })
  for (const kind of ['pointerdown', 'wheel']) canvas.addEventListener(kind, () => { if (followed) { followed = 0; drawPeople() } }, { passive: true })
  onState((now, before, cause) => {
    if (!file.live || /^open(_design|_svg|_drawing)?$/.test(cause)) return
    if (now.version !== before.version && !cause?.startsWith('share')) file.live.changed()
    if (now.page !== before.page) lookAround()
    tellPlace()
  })
  addEventListener('online', () => file.live?.retry())
}

