// Frames of a page as slides: their order, how one gives way to the next, and what appears on them.
import { ask, state } from './link.js'
import { h, icon, iconButton, t } from './dom.js'
import { change, run } from './edits.js'
import { check, numberField, row, section, selectField, textField } from './fields.js'
import { queue } from './pointer.js'
import { openPlayer } from './player.js'
import { EASINGS, EFFECTS, named } from './moves.js'

const STYLES = [['FADE', '서서히 나타나기'], ['SLIDE_FROM_LEFT', '왼쪽에서 들어오기'], ['SLIDE_FROM_RIGHT', '오른쪽에서 들어오기'], ['SLIDE_FROM_TOP', '위에서 들어오기'], ['SLIDE_FROM_BOTTOM', '아래에서 들어오기']]
const LEAVING = [['FADE', '서서히 사라지기'], ['SLIDE_FROM_LEFT', '왼쪽으로 나가기'], ['SLIDE_FROM_RIGHT', '오른쪽으로 나가기'], ['SLIDE_FROM_TOP', '위로 나가기'], ['SLIDE_FROM_BOTTOM', '아래로 나가기']]

/** Start the show at the selected slide, or at the first one. */
export const startShow = () => openPlayer(state.selection[0], { slides: true })

export const addSlide = () => queue(async () => {
  const { slides } = await ask('get_slides'), after = slides.find(s => state.selection.includes(s.id))
  const { id } = await ask('create_slide', { name: t('슬라이드 {0}', slides.length + 1), ...(after ? { after: after.id } : {}) })
  await ask('set_selection', { ids: [id] })
})

const seconds = (label, key, value, set, more = {}) => numberField({ label, mark: 'timer', key, value: value * 1000, min: 0, max: 10000, suffix: 'ms', set: v => set(v / 1000), ...more })

/** The slides of the page as a list that can be put in another order. */
export async function slideList() {
  const { slides } = await ask('get_slides')
  const move = (index, by) => {
    const ids = slides.map(s => s.id)
    ids.splice(index + by, 0, ...ids.splice(index, 1))
    run('arrange_slides', { ids })
  }
  return section(t('슬라이드'), iconButton('plus', t('새 슬라이드'), addSlide),
    slides.length ? h('ol.slides', slides.map((s, index) => h('li', { className: s.skipped ? 'skipped' : '' },
      h('button', { type: 'button', onclick: () => queue(() => ask('set_selection', { ids: [s.id] })) }, h('b', s.number ?? '–'), s.name),
      iconButton('chevron-up', t('{0} 앞으로', s.name), () => move(index, -1), { disabled: index === 0 }), iconButton('chevron-down', t('{0} 뒤로', s.name), () => move(index, 1), { disabled: index === slides.length - 1 }))))
      : h('p.hint', t('페이지에 놓은 프레임이 왼쪽 위부터 차례로 슬라이드가 됩니다.')),
    slides.length > 0 && h('button.wide', { type: 'button', onclick: startShow }, icon('play', 15), t('슬라이드쇼 시작')))
}

/** What a frame on the page does as a slide. */
export function slideSection(node) {
  const own = node.slide ?? {}, set = more => change({ slide: { ...own, ...more } }, [node.id]), moves = own.transition && own.transition !== 'INSTANT_TRANSITION'
  const drop = key => { const { [key]: _, ...rest } = own; change({ slide: rest }, [node.id]) }
  return section(t('슬라이드'), null,
    check(t('슬라이드쇼에서 건너뛰기'), own.skipped === true, skipped => set({ skipped })),
    selectField({ label: t('다음 슬라이드로 넘어갈 때'), key: 'slide-effect', value: own.transition ?? 'INSTANT_TRANSITION', options: named(EFFECTS), set: transition => set({ transition, duration: own.duration || .3 }) }),
    moves && row(selectField({ label: t('속도 변화'), key: 'slide-easing', value: own.easing ?? 'OUT_CUBIC', options: named(EASINGS), set: easing => set({ easing }) }), seconds(t('시간'), 'slide-time', own.duration ?? .3, duration => set({ duration }))),
    check(t('시간이 지나면 저절로 넘어가기'), own.delay !== undefined, on => on ? set({ delay: 5 }) : drop('delay')),
    own.delay !== undefined && numberField({ label: t('기다리는 시간'), mark: 'timer', key: 'slide-delay', value: own.delay, min: 0, max: 600, suffix: 's', set: delay => set({ delay }) }),
    textField({ label: t('발표자 노트'), key: 'slide-notes', value: own.notes ?? '', area: true, placeholder: t('발표할 때만 보이는 메모'), set: notes => set({ notes }) }),
    h('button.wide', { type: 'button', onclick: startShow }, icon('play', 15), t('이 슬라이드부터 시작')))
}

/** How a layer comes onto its slide or leaves it. */
export function appearSection(node) {
  const own = node.appears, set = more => change({ appears: { ...own, ...more } }, [node.id]), leaves = own?.phase === 'OUT'
  if (!own) return section(t('등장 효과'), iconButton('plus', t('등장 효과 추가'), () => set({ style: 'FADE', duration: .5 })))
  return section(t('등장 효과'), iconButton('minus', t('등장 효과 지우기'), () => change({ appears: null }, [node.id])),
    row(selectField({ label: t('나타나기와 사라지기'), key: 'appear-phase', value: own.phase ?? 'IN', options: named([['IN', '나타나기'], ['OUT', '사라지기']]), set: phase => set({ phase }) }),
      selectField({ label: t('효과'), key: 'appear-style', value: own.style, options: named(leaves ? LEAVING : STYLES), set: style => set({ style }) })),
    selectField({ label: t('언제'), key: 'appear-when', value: own.trigger ?? 'ON_CLICK', options: named([['ON_CLICK', '클릭할 때'], ['AFTER_PREVIOUS', '앞의 효과가 끝나면']]), set: trigger => set({ trigger }) }),
    row(numberField({ label: t('순서'), mark: 'hash', key: 'appear-order', value: own.order ?? 0, min: 0, max: 1000, set: order => set({ order }) }), seconds(t('시간'), 'appear-time', own.duration ?? .5, duration => set({ duration }))),
    selectField({ label: t('속도 변화'), key: 'appear-easing', value: own.easing ?? 'OUT_CUBIC', options: named(EASINGS), set: easing => set({ easing }) }))
}
