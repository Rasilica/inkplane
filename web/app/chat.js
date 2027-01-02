// The tab where a model is asked to design in the document.
import { ask, onState, state } from './link.js'
import { $, attempt, base64, h, icon, iconButton, menu, say, t, why } from './dom.js'
import { contextNow, work } from './agent.js'
import { doing, pieceView, piecesOf, pictures, wordsOf } from './answers.js'
import { chooseFile } from './color.js'
import { allowTransfer, connection, helperList, isReady, modelItems, nameOf, openConnect, resumeConnect } from './connect.js'
import { openExtras } from './extras.js'
import { forgetTalk, keepTalk, keptTalks } from './copies.js'
import { file, onFile } from './files.js'
import { canHelp, isHelper } from './helpers.js'
import { addTab, currentTab, refresh, setTab } from './panel.js'
import { queue } from './pointer.js'
import { fit } from './view.js'

const MOST_PICTURES = 5, SIDE = 1568, LARGEST = 3_500_000
/** Pixels from the end of the talk at which somebody still reads the end. */
const NEAR = 40
const IDEAS = ['로그인 화면을 만들어 줘', '이 페이지에서 고칠 점을 찾아 알려 줘', '이 문서의 색과 글자를 변수와 스타일로 정리해 줘']
const IDEAS_SELECTED = ['선택한 화면에서 고칠 점을 찾아 알려 줘', '선택한 레이어를 컴포넌트로 정리해 줘', '선택한 화면의 모바일 버전을 옆에 만들어 줘', '로그인 화면을 만들어 줘']
const STOPS = { length: '답변이 너무 길어서 중간에 끊겼습니다.', refusal: '모델이 이 요청에 답하지 않았습니다.', steps: '여러 단계를 거쳤지만 아직 끝나지 않았습니다.', stopped: '작업을 멈췄습니다.' }

const fresh = () => ({ id: crypto.randomUUID(), document: file.id, name: '', at: 0, messages: [] })
let talk = null, preparing = false, running = null, waiting = [], attached = [], isPlan = false
/** How the last request ended, and its steps in the history while they can be taken back. */
let last = null, epoch = 0
let box, name, log, down, foot, busy, clock, input, chips, halt, review, mode, model
/** What is drawn: lists of values with the element that shows them. */
let drawn = []
/** Whether the end of the talk stays in sight while it grows. */
let follows = true, top = 0, began = 0
const open = new Set()

// ── Drawing ──────────────────────────────────────────────────────────────

const text = (label, onclick, kind = 'button') => h(kind, { type: 'button', onclick }, label)

function welcome(isConnected, hasSelection, hasPrograms) {
  if (isConnected) return h('div.welcome', h('h4', t('무엇을 만들까요?')), h('p.hint', t('문서를 보고 직접 편집하며, 한 일은 되돌릴 수 있습니다.')), (hasSelection ? IDEAS_SELECTED : IDEAS).map(idea => text(t(idea), () => { input.value = t(idea); input.focus(); draw() })))
  const title = h('h4', t('AI와 대화하며 문서를 편집합니다.')), other = kind => text(t(hasPrograms ? '다른 방법으로 연결…' : 'AI 서비스 연결…'), () => openConnect(draw), kind)
  if (hasPrograms) return h('div.welcome', title, h('p.hint', t('각자 설치한 Codex를 자신의 구독으로 사용합니다. 연결하기 전에는 아무것도 전송하지 않습니다.')), helperList(draw), other())
  return h('div.welcome', title, h('p.hint', t('OpenAI API 키로 GPT를 연결하세요. 연결하기 전에는 아무것도 전송하지 않습니다.')), h('p.hint', t('Codex 구독은 macOS용 Inkplane 앱에서 사용할 수 있습니다.')), other('button.primary'))
}

const lasted = seconds => seconds < 60 ? t('{0}초', seconds) : t('{0}분 {1}초', Math.floor(seconds / 60), seconds % 60)
const seconds = () => Math.round((performance.now() - began) / 1000)

/** What can be done after the last answer. */
function after() {
  if (running || !last) return []
  const canTurn = last.steps > 0 && !last.isMixed && state.version === last.version, words = wordsOf(talk.messages)
  return [
    canTurn && !last.isUndone && last.review && last.review.page === state.page && last.review.view,
    last.stop === 'end' && last.failures > 0 && !last.steps && h('p.hint.warn', { role: 'status' }, t('실패한 작업이 있으며 문서는 바뀌지 않았습니다.')),
    last.stop !== 'end' && h(last.stop === 'failed' ? 'p.hint.warn' : 'p.hint', { role: 'status' }, last.stop === 'failed' ? why(last.error) : t(STOPS[last.stop])),
    h('div.row',
      last.stop === 'failed' ? text(t('다시 시도'), () => go()) : ['length', 'steps', 'stopped'].includes(last.stop) && text(t('계속'), () => post(t('이어서 진행해 줘'))),
      canTurn && text([icon(last.isUndone ? 'redo-2' : 'undo-2', 13), last.isUndone ? t('다시 적용') : t('변경 되돌리기')], turn),
      last.ids.length > 0 && !last.isUndone && text([icon('scan-eye', 13), t('바뀐 레이어 보기')], show),
      words && iconButton('copy', t('답변 복사'), () => attempt(async () => { await navigator.clipboard.writeText(words); say(t('복사했습니다.')) })),
      last.stop !== 'failed' && h('small', lasted(last.seconds))),
  ]
}

let planned = false
const draw = () => { if (!planned) { planned = true; requestAnimationFrame(() => { planned = false; render() }) } }

/** Put views of lists of values in the log. One whose values are the same stays, with its place, its focus and its marked text. */
function showAll(items) {
  drawn = items.map(([make, ...values], i) => drawn[i]?.values.length === values.length && drawn[i].values.every((one, j) => one === values[j]) ? drawn[i] : { values, el: make(...values) })
  while (log.children.length > items.length) log.lastElementChild.remove()
  drawn.forEach(({ el }, i) => { if (log.children[i] !== el) { if (log.children[i]) log.children[i].replaceWith(el); else log.append(el) } })
}

/** What goes on, below the talk. */
function progress() {
  const now = doing(talk.messages.at(-1)?.blocks)
  if (busy.textContent !== now) busy.textContent = now
  clock.textContent = lasted(seconds())
  return [waiting.length > 0 && h('p.hint', t(isHelper(connection()) ? '보낸 글은 지금 작업이 끝나면 전달합니다.' : '보낸 글은 다음 단계에서 전달합니다.')), busy.parentElement]
}

function render() {
  if (!box.isConnected) return
  const { messages } = talk, now = connection(), pieces = piecesOf(messages)
  const view = (isRunning, ...piece) => pieceView(piece, { open, isRunning }), waits = message => { const el = pieceView([message], {}); el.classList.add('waiting'); return el }
  // Somebody who cannot see the talk hears an answer once it is whole.
  log.setAttribute('aria-busy', String(!!running))
  showAll(messages.length ? [...pieces.map((piece, i) => [view, !!running && i === pieces.length - 1, ...piece]), ...waiting.map(one => [waits, one]), [() => foot, foot]] : [[welcome, isReady(now), state.selection.length > 0, canHelp()]])
  foot.replaceChildren(...(running ? progress() : after()).filter(Boolean))
  name.textContent = talk.name || t('새 대화')
  chips.replaceChildren(...[attached.length > 0 && pictures(attached, i => { attached = attached.toSpliced(i, 1); draw() }), state.selection.length > 0 && h('small', t('선택한 레이어 {0}개를 함께 알려 줍니다.', state.selection.length))].filter(Boolean))
  halt.hidden = !running
  mode.setAttribute('aria-pressed', String(isPlan))
  model.firstChild.textContent = isReady(now) ? nameOf(now) : t('연결 안 됨')
  if (follows) toEnd(); else down.hidden = below() < NEAR
}

/** Pixels of the talk below what is in sight. */
const below = () => log.scrollHeight - log.scrollTop - log.clientHeight

/** Follow the talk from its end, or when somebody moves down to it. Moving up, by however little, is to read what came before. */
function look() {
  const left = below(), { scrollTop } = log
  if (scrollTop > top && left < NEAR) follows = true
  // A talk that got shorter moves up too, and is at its end then.
  if (scrollTop < top && left >= 2) follows = false
  top = scrollTop
  down.hidden = left < NEAR
}
function toEnd() {
  follows = down.hidden = true
  log.scrollTop = log.scrollHeight
  ;({ scrollTop: top } = log)
}

// ── Asking ───────────────────────────────────────────────────────────────

/** Keep a talk in the browser. Pictures the model made for itself are not worth their room. */
async function keep(one) {
  const messages = one.messages.map(message => message.role === 'user' ? message : { ...message, blocks: message.blocks.map(block => block.result?.image ? { ...block, result: { ...block.result, image: undefined } } : block) })
  try { await keepTalk({ ...one, messages, at: Date.now() }) } catch (error) { console.warn(error) }
}

async function post(words = input.value.trim()) {
  if (preparing) return
  const service = connection()
  if (!isReady(service)) { openConnect(draw); return }
  if (!words && !attached.length) return
  if (running && (running.service.way !== service.way || running.service.url !== service.url || running.service.model !== service.model)) {
    say(t('AI 연결이 바뀌었습니다. 진행 중인 작업이 끝난 뒤 다시 보내세요.'))
    return
  }
  if (talk.document !== file.id || !allowTransfer(service)) return
  const images = attached, current = epoch, document = file.id
  if (words === input.value.trim()) input.value = ''
  attached = []
  const held = images.map(({ hash, width, height }) => `Attached picture: fills [{"type": "IMAGE", "image": "${hash}"}], ${width}×${height}`)
  preparing = true
  let context
  try { context = await contextNow() } finally { preparing = false }
  const message = { role: 'user', text: words, images: images.map(({ type, data }) => ({ type, data })), context: [context, ...held].join('\n') }
  if (epoch !== current || file.id !== document) return
  toEnd()
  if (running) { waiting = [...waiting, message]; draw(); return }
  talk = { ...talk, name: talk.name || words.slice(0, 60) || t('이미지'), messages: [...talk.messages, message] }
  await go(service)
}

// Keep the previews local to the last answer, outside the conversation sent to the model.
async function inspect(id) {
  try {
    const [report, picture] = await Promise.all([
      ask('inspect_design', { limit: 0 }),
      id && ask('render_node', { id, maxSize: 384 }).catch(error => { console.warn(error); return null }),
    ])
    return { total: report.total, picture: picture?.data }
  } catch (error) { say(why(error), true); return null }
}

function comparison(before, after) {
  const preview = (label, data) => h('div', h('small', label), h('img', { alt: label, src: 'data:image/png;base64,' + data }))
  return h('div', h('p.hint', t('페이지 검사 결과 {0}개 → {1}개', before.total, after.total)),
    before.picture && after.picture && h('div.comparison', preview(t('편집 전'), before.picture), preview(t('편집 후'), after.picture)))
}

async function go(service = connection()) {
  if (!isReady(service)) { openConnect(draw); return }
  if (!allowTransfer(service)) return
  const mine = talk, current = epoch, run = new AbortController()
  running = { run, service }
  let now = mine
  last = null
  began = performance.now()
  const ticks = setInterval(() => { clock.textContent = lasted(seconds()) }, 1000)
  const change = messages => { now = { ...now, messages }; if (current === epoch) { talk = now; draw() } }
  draw()
  keep(now)
  const page = state.page, plan = isPlan
  const id = state.selection[0]
  const before = review.checked && !plan ? await inspect(id) : null
  const end = run.signal.aborted || epoch !== current || file.id !== mine.document || page !== state.page
    ? { messages: mine.messages, stop: 'stopped', steps: 0, ids: [] }
    : await work({ connection: service, messages: mine.messages, isPlan: plan, signal: run.signal, change, next: () => current === epoch ? waiting.splice(0) : [] })
  const comparable = before !== null && end.steps > 0 && !end.isMixed && page === state.page && state.version === end.version && current === epoch
  const after = comparable ? await inspect(id) : null
  clearInterval(ticks)
  change(end.messages)
  running = null
  if (end.error) console.warn(end.error)
  if (current === epoch) last = { ...end, review: after && { page, view: comparison(before, after) }, seconds: seconds() }
  // What was written too late for this request begins the next one.
  const late = waiting.splice(0)
  if (late.length && (current !== epoch || end.stop === 'end')) { talk = { ...talk, messages: [...talk.messages, ...late] }; return go(service) }
  if (late.length) input.value ||= late.map(one => one.text).join('\n')
  draw()
  await keep(now)
}

const stop = () => running?.run.abort(Error(t('작업을 멈췄습니다.')))

/** Take back what the last request changed, or do it again. */
const turn = () => queue(async () => {
  const { steps, isUndone } = last
  for (let i = 0; i < steps; i++) await ask(isUndone ? 'redo' : 'undo')
  last = { ...last, isUndone: !isUndone, version: state.version }
  draw()
})

const show = () => queue(async () => {
  const found = (await Promise.all(last.ids.map(id => ask('get_node', { id, outline: true }).catch(() => null)))).filter(Boolean)
  if (!found.length) { say(t('바뀐 레이어가 지금은 없습니다.')); return }
  await ask('set_selection', { ids: found.map(one => one.id) })
  if (state.box) fit(state.box, 80)
})

// ── Pictures ─────────────────────────────────────────────────────────────

/** A picture in a size that services take, and in the document so that it can be used there. */
async function attach(files = chooseFile('image/png,image/jpeg,image/webp,image/gif', true)) {
  const current = epoch, document = file.id
  const stale = () => current !== epoch || document !== file.id
  for (const one of [...await files].filter(one => /^image\/(png|jpeg|webp|gif)$/.test(one.type))) {
    if (stale()) return
    if (attached.length >= MOST_PICTURES) { say(t('이미지는 한 번에 {0}개까지 보낼 수 있습니다.', MOST_PICTURES), true); break }
    const data = await one.arrayBuffer()
    if (stale()) return
    const { image: hash, size: [width, height] } = await ask('take_image', { data })
    let blob = one
    if (Math.max(width, height) > SIDE || one.size > LARGEST) {
      const scale = Math.min(1, SIDE / Math.max(width, height)), canvas = new OffscreenCanvas(Math.round(width * scale), Math.round(height * scale))
      canvas.getContext('2d').drawImage(await createImageBitmap(one), 0, 0, canvas.width, canvas.height)
      blob = await canvas.convertToBlob({ type: 'image/webp', quality: .9 })
    }
    const bytes = blob === one ? data : await blob.arrayBuffer()
    if (stale()) return
    const encoded = base64(new Uint8Array(bytes))
    attached = [...attached, { type: blob.type, data: encoded, hash, width, height }]
  }
  if (attached.length && connection() && !connection().sees) say(t('연결한 모델은 이미지를 읽지 못하도록 설정되어 있습니다.'), true)
  draw()
}

// ── Talks ────────────────────────────────────────────────────────────────

function turnTo(next) {
  stop()
  if (running) waiting = []
  epoch++
  attached = []
  talk = next
  ;[last, drawn] = [null, []]
  toEnd()
  draw()
}

async function begin() {
  const { id } = file
  const [newest] = await keptTalks(id).catch(error => { console.warn(error); return [] })
  if (file.id === id && talk.document !== id) turnTo(newest ?? fresh())
}

async function history(event) {
  const at = event.currentTarget, all = await keptTalks(file.id), day = new Intl.DateTimeFormat(document.documentElement.lang, { dateStyle: 'short', timeStyle: 'short' })
  menu(at, [
    ...all.map(one => [one.name, () => turnTo(one), day.format(one.at)]), ...all.length ? [null] : [[t('이 문서의 이전 대화가 없습니다.'), () => {}, '', true], null],
    [t('이 대화 지우기'), async () => { const { id } = talk; turnTo(fresh()); await forgetTalk(id) }, '', !talk.messages.length],
  ])
}

// ── The tab ──────────────────────────────────────────────────────────────

export function toggleChat() {
  if (currentTab() === 'chat' && box.contains(document.activeElement)) { setTab('design'); $('canvas').focus(); return }
  document.body.classList.remove('bare')
  setTab('chat')
  setTimeout(() => input.focus(), 60)
}

/** Another model for what is connected, or another connection. */
function choose(event) {
  const now = connection()
  if (!isReady(now) || !isHelper(now)) { openConnect(draw); return }
  menu(event.currentTarget, [...modelItems(now, draw), null, [t('연결 설정…'), () => openConnect(draw)]])
}

export function startChat() {
  talk = { ...fresh(), document: null }
  input = h('textarea', { rows: 2, placeholder: t('무엇을 만들까요?'), 'aria-label': t('AI에게 보낼 글') })
  review = h('input.review', { type: 'checkbox' })
  halt = iconButton('square', t('멈추기'), stop)
  const send = iconButton('arrow-up', t('보내기'), () => attempt(post), { className: 'icon primary' })
  mode = h('button', { type: 'button', title: t('문서를 바꾸지 않고 계획만 답합니다.'), 'aria-pressed': 'false', onclick: () => { isPlan = !isPlan; draw() } }, t('계획만'))
  model = h('button.model', { type: 'button', title: t('모델과 연결'), onclick: choose }, h('span'), icon('chevron-down', 12))
  log = h('div.log', { role: 'log', 'aria-label': t('대화'), tabIndex: 0 })
  log.addEventListener('scroll', look)
  // A wheel moves the talk in small steps, which the next words would take back.
  log.addEventListener('wheel', event => { if (event.deltaY < 0 && log.scrollTop > 0) follows = false }, { passive: true })
  // An answer that was unfolded is read, also while the talk goes on below it.
  log.addEventListener('toggle', event => { follows &&= !event.target.open; requestAnimationFrame(() => { follows ||= below() < 2; down.hidden = below() < NEAR }) }, true)
  // The button goes away at the end, so what had the focus is the talk again.
  down = iconButton('arrow-down', t('맨 아래로'), () => { toEnd(); log.focus({ preventScroll: true }) }, { className: 'icon down', hidden: true })
  foot = h('div.foot')
  busy = h('span')
  clock = h('small')
  h('p.hint.thinking', icon('loader-circle', 14), busy, clock)
  name = h('b')
  chips = h('div.chips')
  box = h('div.chat',
    h('header', name, iconButton('square-pen', t('새 대화'), () => turnTo(fresh())), iconButton('history', t('이전 대화'), event => attempt(() => history(event)), { 'aria-haspopup': 'menu' }), iconButton('settings', t('서비스 설정…'), event => menu(event.currentTarget, [[t('AI 서비스 연결…'), () => openConnect(draw)], [t('사진·이미지·검색 서비스…'), () => openExtras()]]), { 'aria-haspopup': 'menu' })),
    h('div.talk', log, down), h('div.composer', chips, input, h('label', review, t('편집 전후 페이지 검사')), h('div.row', iconButton('image-plus', t('이미지 첨부'), () => attempt(() => attach())), mode, model, halt, send)))
  input.addEventListener('input', () => { if (follows) toEnd(); else down.hidden = below() < NEAR })
  input.addEventListener('keydown', event => {
    // Enter also ends a character that is being composed.
    if (event.isComposing || event.keyCode === 229) { event.stopPropagation(); return }
    if (event.code === 'KeyJ' && (event.metaKey || event.ctrlKey)) { event.preventDefault(); event.stopPropagation(); toggleChat(); return }
    event.stopPropagation()
    if (event.key === 'Escape') { $('canvas').focus(); return }
    if (event.key === 'Enter' && !event.shiftKey) { event.preventDefault(); attempt(post) }
  })
  input.addEventListener('paste', event => {
    event.stopPropagation()
    const files = [...event.clipboardData.files]
    if (files.length) { event.preventDefault(); attempt(() => attach(files)) }
  })
  addTab('chat', () => { if (!box.isConnected) toEnd(); draw(); return box })
  onState(() => { if (currentTab() === 'chat') draw() })
  onFile(() => { if (talk.document !== file.id) attempt(begin) })
  resumeConnect(() => setTab('chat'), () => { refresh(); draw() })
}
