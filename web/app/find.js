// Finding characters in texts and putting others in their place, beside the canvas.
import { ask, onState, state } from './link.js'
import { $, attempt, debounce, h, icon, iconButton, say, t } from './dom.js'
import { queue } from './pointer.js'
import { addPainter, redraw } from './overlay.js'
import { goTo } from './parts.js'
import { toScreen } from './view.js'

const FOUND = '#ffb000', MOST = 2000
const options = { matchCase: false, wholeWord: false, in: 'page' }
let box = null, words, other, count, matches = [], total = 0, at = -1, shown = null, turn = 0

const given = () => ({ find: words.value, matchCase: options.matchCase, wholeWord: options.wholeWord, ...(options.in === 'document' ? { in: 'document' } : {}) })

/** Look again. `near` keeps the place in the list. */
async function search(near = 0) {
  const mine = ++turn
  const found = words.value ? await ask('find_text', { ...given(), limit: MOST }) : { matches: [], total: 0 }
  if (mine !== turn || !box) return
  matches = found.matches
  total = found.total
  at = matches.length ? Math.min(Math.max(near, 0), matches.length - 1) : -1
  tell()
}

function tell() {
  count.textContent = !words.value ? '' : total ? `${at + 1} / ${total.toLocaleString()}` : t('없음')
  for (const button of box.querySelectorAll('button.needs')) button.disabled = !total
}

/** Go to a match and mark its characters. */
async function go(step) {
  if (!matches.length) return
  at = (at + step + matches.length) % matches.length
  tell()
  const { id, page, start, end } = matches[at]
  if (page && page !== state.page) await ask('set_page', { id: page })
  await goTo(id)
  const { matrix, boxes } = await ask('caret', { id, start, end })
  shown = { matrix, boxes }
  redraw()
}

const step = by => queue(() => go(by))

function replaceOne() {
  if (at < 0) return
  const { id, start } = matches[at], now = at
  queue(async () => {
    const { locked } = await ask('replace_text', { ...given(), id, start, with: other.value })
    if (locked) say(t('잠긴 레이어는 바꾸지 않았습니다.'))
    await search(now)
    await go(0)
  })
}

const replaceAll = () => queue(async () => {
  const { replaced, locked } = await ask('replace_text', { ...given(), with: other.value })
  shown = null
  await search()
  say(t('{0}곳을 바꿨습니다.', replaced) + (locked ? ' ' + t('잠긴 레이어 {0}곳은 그대로 두었습니다.', locked) : ''))
})

function close() {
  if (!box) return
  turn++
  box.remove()
  box = shown = null
  redraw()
  $('canvas').focus()
}

export function openFind() {
  if (box) { words.select(); words.focus(); return }
  const type = (label, props) => h('input', { type: 'text', 'aria-label': label, placeholder: label, autocomplete: 'off', spellcheck: false, ...props })
  const later = debounce(() => attempt(search), 120)
  words = type(t('찾을 글자'), { oninput: () => { shown = null; redraw(); later() } })
  other = type(t('바꿀 글자'))
  count = h('output')
  const flag = (key, name, label) => h('button.icon', { type: 'button', title: label, 'aria-label': label, 'aria-pressed': String(options[key]), onclick: event => { options[key] = !options[key]; event.currentTarget.setAttribute('aria-pressed', String(options[key])); attempt(search) } }, icon(name))
  const where = h('select', { 'aria-label': t('찾을 범위'), onchange: () => { options.in = where.value; attempt(search) } }, h('option', { value: 'page' }, t('이 페이지')), h('option', { value: 'document' }, t('문서 전체')))
  where.value = options.in
  const button = (label, onclick) => h('button.needs', { type: 'button', onclick }, label)
  box = h('div.finder', { role: 'search', 'aria-label': t('텍스트 찾아 바꾸기') },
    h('div.row', h('label.field.text.grow', words, count), iconButton('chevron-up', t('이전 결과'), () => step(-1), { className: 'icon needs' }), iconButton('chevron-down', t('다음 결과'), () => step(1), { className: 'icon needs' }), iconButton('x', t('닫기'), close)),
    h('div.row', h('label.field.text.grow', other), button(t('바꾸기'), replaceOne), button(t('모두 바꾸기'), replaceAll)),
    h('div.row', flag('matchCase', 'case-sensitive', t('대소문자 구분')), flag('wholeWord', 'whole-word', t('단어 단위로 찾기')), h('label.field.choice.grow', where)))
  box.addEventListener('keydown', event => {
    event.stopPropagation()
    if (event.isComposing) return
    if (event.key === 'Escape') { event.preventDefault(); close() }
    if (event.key !== 'Enter' || event.target.tagName !== 'INPUT') return
    event.preventDefault()
    if (event.target === other) replaceOne(); else step(shown ? event.shiftKey ? -1 : 1 : 0)
  })
  $('stage').append(box)
  words.focus()
  tell()
}

export function startFind() {
  const again = debounce(() => { if (box) attempt(() => search(at)) }, 200)
  onState((now, before) => {
    if (!box || (now.version === before.version && now.page === before.page)) return
    shown = null
    again()
  })
  addPainter(ink => {
    if (!shown) return
    const [a, b, c, d, e, f] = shown.matrix
    ink.fillStyle = FOUND + '66'
    for (const [x, y, w, height] of shown.boxes) {
      ink.beginPath()
      for (const [px, py] of [[x, y], [x + w, y], [x + w, y + height], [x, y + height]]) ink.lineTo(...toScreen(a * px + c * py + e, b * px + d * py + f))
      ink.fill()
    }
  })
}
