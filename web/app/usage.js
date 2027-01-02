// What the design uses and how often, in the inspect tab. A click selects the layers that use it.
import { ask, state } from './link.js'
import { h, icon, iconButton, t } from './dom.js'
import { queue } from './pointer.js'
import { section } from './fields.js'
import { seen } from './color.js'
import { refresh } from './panel.js'
import { fit } from './view.js'

const SHOWN = 8, FEW = 40

let counted = null
const open = new Set()

async function count() {
  const id = state.selection[0]
  counted = { version: state.version, for: id ?? state.page, ...await ask('analyze_design', { ...(id ? { id } : {}), limit: FEW }) }
  refresh()
}

const choose = ids => queue(async () => {
  // Counting stays what it was: only the selection changes.
  const version = state.version
  await ask('set_selection', { ids })
  if (state.box) fit(state.box, 80, 2)
  if (counted?.version === version) counted = { ...counted, for: state.selection[0] ?? state.page }
})

const range = ([least, most]) => least === most ? String(least) : `${least}~${most}`
const chip = color => h('span.chip', h('i', { style: { background: seen(color) } }))
const written = one => [one.fontFamily, one.fontStyle, one.fontSize].filter(v => v !== undefined).join(' ')

const LISTS = [
  ['colors', '색상', one => [chip(one.color), one.variable ?? one.style ?? one.color]],
  ['similarColors', '거의 같은 색상', one => [chip(one.color), chip(one.closeTo), `${one.color} → ${one.closeTo}`]],
  ['textStyles', '글자 모양', one => [one.style ? `${one.style} · ${written(one)}` : written(one)]],
  ['gaps', '간격', one => [String(one.value)]],
  ['paddings', '안쪽 여백', one => [String(one.value)]],
  ['cornerRadii', '모서리 반경', one => [String(one.value)]],
  ['repeats', '반복되는 구조', one => [`${one.name} · ${range(one.width)} × ${range(one.height)}`]],
]

function list([key, title, show]) {
  const all = counted[key] ?? []
  if (!all.length) return null
  const isOpen = open.has(key), toggle = () => { if (isOpen) open.delete(key); else open.add(key); refresh() }
  return h('div.usage', h('h4', t(title)),
    (isOpen ? all : all.slice(0, SHOWN)).map(one => h('button.text', { type: 'button', title: t('이 값을 쓰는 레이어 선택'), onclick: () => choose(one.ids) }, show(one), h('small', one.count.toLocaleString()))),
    all.length > SHOWN && h('button.text', { type: 'button', 'aria-expanded': String(isOpen), onclick: toggle }, isOpen ? t('접기') : t('{0}개 더 보기', all.length - SHOWN)))
}

export function usageSection(nodes) {
  const isOld = !counted || counted.version !== state.version || counted.for !== (state.selection[0] ?? state.page)
  return section(t('사용 통계'), iconButton('refresh-cw', t('다시 세기'), () => queue(count)),
    isOld ? h('button.wide', { type: 'button', onclick: () => queue(count) }, icon('chart-bar', 15), nodes.length ? t('선택한 레이어의 색상·글자·간격 세기') : t('이 페이지의 색상·글자·간격 세기'))
      : h('div', h('p.hint', t('레이어 {0}개를 세었습니다.', counted.layers.toLocaleString())), LISTS.map(list)))
}
