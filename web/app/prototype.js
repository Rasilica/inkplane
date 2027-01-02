// The prototype tab: what a layer does when it is used, and the lines between screens.
import { ask, onState, state } from './link.js'
import { debounce, h, iconButton, icon, t } from './dom.js'
import { change } from './edits.js'
import { check, numberField, row, section, selectField, textField } from './fields.js'
import { parse, pickPaint, seen, write } from './color.js'
import { ACCENT, addPainter, held, redraw } from './overlay.js'
import { toPage, toScreen } from './view.js'
import { addTab, currentTab } from './panel.js'
import { grips, queue } from './pointer.js'
import { openPlayer } from './player.js'
import { EASINGS, EFFECTS, named } from './moves.js'
import { controlSection } from './behaviour.js'
import { appearSection, slideList, slideSection } from './slides.js'

const TRIGGERS = [['ON_CLICK', '클릭할 때'], ['ON_HOVER', '마우스를 올린 동안'], ['ON_PRESS', '누르고 있는 동안'], ['DRAG', '끌 때'], ['MOUSE_ENTER', '마우스가 들어올 때'], ['MOUSE_LEAVE', '마우스가 나갈 때'], ['AFTER_TIMEOUT', '시간이 지난 뒤']]
const ACTIONS = [['NAVIGATE', '화면 이동'], ['OVERLAY', '오버레이 열기'], ['SWAP', '화면 바꾸기'], ['SWAP_STATE', '변형으로 바꾸기'], ['SCROLL_TO', '위치로 스크롤'], ['BACK', '이전 화면으로'], ['CLOSE', '오버레이 닫기'], ['URL', '링크 열기']]
const PLACES = [['CENTER', '가운데'], ['TOP_LEFT', '왼쪽 위'], ['TOP_CENTER', '가운데 위'], ['TOP_RIGHT', '오른쪽 위'], ['BOTTOM_LEFT', '왼쪽 아래'], ['BOTTOM_CENTER', '가운데 아래'], ['BOTTOM_RIGHT', '오른쪽 아래'], ['MANUAL', '누른 곳 아래']]
const isScreen = node => /^(FRAME|COMPONENT|INSTANCE)$/.test(node.type)

let links = []

const clean = ({ target, navigation, action, transition, ...rest }) => ({ ...rest, action, ...(target ? { target, navigation } : {}), ...(transition ? { transition } : {}) })
const kindOf = r => r.action === 'INTERNAL_NODE' ? r.navigation ?? 'NAVIGATE' : r.action

async function build(nodes) {
  if (!nodes.length) return [await slideList(), section(t('프로토타입'), null, h('p.hint', t('레이어를 선택하고 오른쪽에 나타나는 점을 다른 화면으로 끌면 연결됩니다.')), h('button.wide', { type: 'button', onclick: () => openPlayer() }, icon('play', 15), t('재생')))]
  const [node] = nodes, top = node.parent === state.page
  const screens = await ask('labels'), { components } = await ask('get_components')
  const list = node.reactions ?? [], store = reactions => change({ reactions: reactions.map(clean) }, [node.id])
  const targets = kind => kind === 'SWAP_STATE' ? components.flatMap(c => (c.variants ?? []).map(v => [v.id, c.name + ' / ' + v.name])) : screens.filter(s => isScreen(s) && s.id !== node.id).map(s => [s.id, s.name])
  const one = (r, index) => {
    const kind = kindOf(r), set = more => store(list.map((old, i) => i === index ? { ...old, ...more } : old)), moves = !['BACK', 'CLOSE', 'URL'].includes(kind)
    const choose = next => {
      if (['BACK', 'CLOSE'].includes(next)) { store(list.map((old, i) => i === index ? { trigger: old.trigger, delay: old.delay, action: next, transition: old.transition, duration: old.duration, easing: old.easing } : old)); return }
      if (next === 'URL') { set({ action: 'URL', url: r.url ?? 'https://', target: undefined }); return }
      const all = targets(next), target = all.some(([id]) => id === r.target) ? r.target : all[0]?.[0]
      if (target) set({ action: 'INTERNAL_NODE', navigation: next, target })
    }
    return h('div.reaction',
      h('div.row', selectField({ label: t('언제'), key: 'trigger' + index, value: r.trigger, options: named(TRIGGERS), set: trigger => set({ trigger }) }), iconButton('minus', t('지우기'), () => store(list.filter((_, i) => i !== index)))),
      r.trigger === 'AFTER_TIMEOUT' && numberField({ label: t('기다리는 시간'), mark: 'timer', key: 'delay' + index, value: (r.delay ?? 0) * 1000, min: 0, max: 60000, suffix: 'ms', set: v => set({ delay: v / 1000 }) }),
      selectField({ label: t('동작'), key: 'action' + index, value: kind, options: named(ACTIONS), set: choose }),
      kind === 'URL' && textField({ label: t('주소'), key: 'url' + index, value: r.url, placeholder: 'https://', set: url => set({ url }) }),
      moves && selectField({ label: t('대상'), key: 'target' + index, value: r.target, options: kind === 'SCROLL_TO' ? [...targets(kind), ...(targets(kind).some(([id]) => id === r.target) ? [] : [[r.target, r.target]])] : targets(kind), set: target => set({ target }) }),
      kind !== 'URL' && h('div', selectField({ label: t('전환 효과'), key: 'effect' + index, value: r.transition ?? 'INSTANT_TRANSITION', options: named(EFFECTS), set: transition => set({ transition, duration: r.duration || .3 }) }),
        r.transition && r.transition !== 'INSTANT_TRANSITION' && row(selectField({ label: t('속도 변화'), key: 'easing' + index, value: r.easing, options: named(EASINGS), set: easing => set({ easing }) }), numberField({ label: t('시간'), mark: 'timer', key: 'time' + index, value: (r.duration ?? .3) * 1000, min: 1, max: 10000, suffix: 'ms', set: v => set({ duration: v / 1000 }) }))))
  }
  const add = () => {
    const [first] = targets('NAVIGATE')
    store([...list, first ? { trigger: 'ON_CLICK', action: 'INTERNAL_NODE', target: first[0], navigation: 'NAVIGATE', transition: 'DISSOLVE', duration: .3 } : { trigger: 'ON_CLICK', action: 'BACK' }])
  }
  const holds = /^(FRAME|COMPONENT|INSTANCE)$/.test(node.type)
  const dim = h('button.chip', { type: 'button', 'aria-label': t('뒤쪽 색') }, h('i', { style: { background: seen(node.overlayBackground ?? '#00000040') } }))
  dim.onclick = () => pickPaint(dim, { color: node.overlayBackground ?? '#00000040' }, { plain: true, set: next => { dim.firstChild.style.background = seen(next.color) }, done: next => change({ overlayBackground: write(parse(next.color)) }, [node.id]) })
  return [
    top && holds && section(t('시작 화면'), null, check(t('여기에서 프로토타입 시작'), node.isStartingPoint === true, isStartingPoint => change({ isStartingPoint }, [node.id])), h('button.wide', { type: 'button', onclick: () => openPlayer(node.id) }, icon('play', 15), t('이 화면부터 재생'))),
    section(t('인터랙션'), iconButton('plus', t('인터랙션 추가'), add), list.length ? list.map(one) : h('p.hint', t('이 레이어를 눌렀을 때의 동작을 추가합니다.'))),
    await controlSection(node),
    holds && section(t('스크롤'), null, selectField({ label: t('넘치는 내용'), mark: 'scroll', value: node.overflowDirection ?? 'NONE', options: named([['NONE', '스크롤 안 함'], ['VERTICAL', '세로'], ['HORIZONTAL', '가로'], ['BOTH', '가로와 세로']]), set: overflowDirection => change({ overflowDirection, ...(overflowDirection === 'NONE' ? {} : { clipsContent: true }) }) })),
    !top && section(t('스크롤할 때'), null, check(t('제자리에 고정'), node.fixedWhenScrolling === true, fixedWhenScrolling => change({ fixedWhenScrolling }))),
    top && holds && slideSection(node),
    !top && appearSection(node),
    top && holds && section(t('오버레이로 열릴 때'), null, selectField({ label: t('위치'), mark: 'move', value: node.overlayPositionType ?? 'CENTER', options: named(PLACES), set: overlayPositionType => change({ overlayPositionType }) }),
      check(t('바깥을 누르면 닫기'), node.overlayCloseOutside === true, overlayCloseOutside => change({ overlayCloseOutside })),
      row(check(t('뒤쪽을 어둡게'), node.overlayBackground !== undefined, on => change({ overlayBackground: on ? '#00000040' : null })), node.overlayBackground !== undefined && dim)),
  ].flat()
}

// ── Lines on the canvas ──────────────────────────────────────────────────

let pull = null

const knob = () => { const at = held(); if (!at || at.many) return null; const [, b, c] = at.points; return [(b[0] + c[0]) / 2 + 12, (b[1] + c[1]) / 2] }

function curve(ink, a, b) {
  const bend = Math.max(40, Math.abs(b[0] - a[0]) / 2)
  ink.beginPath()
  ink.moveTo(...a)
  ink.bezierCurveTo(a[0] + bend, a[1], b[0] - bend, b[1], b[0] - 7, b[1])
  ink.stroke()
  ink.beginPath()
  ink.moveTo(...b); ink.lineTo(b[0] - 9, b[1] - 5); ink.lineTo(b[0] - 9, b[1] + 5)
  ink.fill()
}

function paint(ink) {
  if (currentTab() !== 'prototype') return
  ink.strokeStyle = ink.fillStyle = ACCENT
  ink.lineWidth = 2
  for (const { id, from, to } of links) {
    ink.globalAlpha = !state.selection.length || state.selection.includes(id) ? 1 : .35
    curve(ink, toScreen(from[0] + from[2], from[1] + from[3] / 2), toScreen(to[0], to[1] + Math.min(to[3] / 2, 60)))
  }
  ink.globalAlpha = 1
  const at = knob()
  if (pull) curve(ink, pull.from, pull.at)
  else if (at) { ink.beginPath(); ink.arc(...at, 6, 0, 7); ink.fill(); ink.fillStyle = '#fff'; ink.fillRect(at[0] - 3, at[1] - .75, 6, 1.5); ink.fillRect(at[0] - .75, at[1] - 3, 1.5, 6) }
}

function grab(point) {
  const at = currentTab() === 'prototype' && knob()
  if (!at || Math.hypot(point[0] - at[0], point[1] - at[1]) > 10) return null
  const [id] = state.selection
  return {
    cursor: 'crosshair',
    move(point) { pull = { from: at, at: point }; redraw() },
    end(point, keep) {
      pull = null
      redraw()
      if (keep) queue(async () => {
        const { path = [] } = await ask('pick', { at: toPage(...point), slack: 0 })
        const target = path.find(p => p !== id)
        if (!target) return
        const node = await ask('get_node', { id }), screen = await ask('get_node', { id: target })
        if (!isScreen(screen) || path.includes(id)) return
        await ask('update_node', { id, set: { reactions: [...(node.reactions ?? []), { trigger: 'ON_CLICK', target, navigation: 'NAVIGATE', transition: 'DISSOLVE', duration: .3 }] } })
      })
    },
  }
}

export function startPrototype() {
  addTab('prototype', async (...args) => { reload(); return build(...args) })
  addPainter(paint)
  grips.push(grab)
  const reload = debounce(async () => { links = currentTab() === 'prototype' ? await ask('links').catch(() => []) : []; redraw() }, 30)
  onState((now, before) => { if (now.version !== before.version || now.page !== before.page) reload() })
}
