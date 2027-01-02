// Layout guides of frames: columns, rows and squares over the canvas, and their part of the design tab.
import { ask, onState, state } from './link.js'
import { h, icon, iconButton, menu, t } from './dom.js'
import { change } from './edits.js'
import { colorChip } from './color.js'
import { MIXED, numberField, row, section, selectField } from './fields.js'
import { same, styled, styleMenu } from './looks.js'
import { addBackdrop, redraw } from './overlay.js'
import { toScreen, view } from './view.js'

const KEPT = 'inkplane.grids', FINE = 4
const KINDS = { COLUMNS: ['열', 'columns-3'], ROWS: ['행', 'rows-3'], GRID: ['격자', 'grid-3x3'] }
const FRESH = {
  COLUMNS: { pattern: 'COLUMNS', alignment: 'STRETCH', count: 12, gutterSize: 20, offset: 0, color: '#FF00001A' },
  ROWS: { pattern: 'ROWS', alignment: 'STRETCH', count: 6, gutterSize: 20, offset: 0, color: '#FF00001A' },
  GRID: { pattern: 'GRID', sectionSize: 10, color: '#FF00001A' },
}
let frames = [], asked = 0

async function refresh() {
  const mine = ++asked, next = view.grids ? await ask('layout_grids') : []
  if (mine !== asked) return
  frames = next
  redraw()
}

function paint(ink) {
  for (const { matrix: [a, b, c, d, e, f], size: [w, h], grids } of frames) {
    const [x, y] = toScreen(e, f), { zoom } = view
    ink.save()
    ink.transform(a * zoom, b * zoom, c * zoom, d * zoom, x, y)
    ink.beginPath()
    ink.rect(0, 0, w, h)
    ink.clip()
    for (const { color, stripes } of grids) {
      ink.fillStyle = color
      const lines = stripes.length > 1 && stripes[0][1] === stripes[0][2]
      // Lines closer than this only make the frame darker.
      if (lines && (stripes[1][1] - stripes[0][1]) * zoom < FINE) continue
      const thin = 1 / zoom
      for (const [axis, from, to] of stripes) {
        if (axis) ink.fillRect(0, from, w, lines ? thin : to - from); else ink.fillRect(from, 0, lines ? thin : to - from, h)
      }
    }
    ink.restore()
  }
}

export function toggleGrids() {
  view.grids = !view.grids
  localStorage[KEPT] = view.grids ? '' : 'no'
  refresh().catch(console.warn)
}

export function startGrids() {
  view.grids = localStorage[KEPT] !== 'no'
  addBackdrop(paint)
  onState((now, before) => { if (now.version !== before.version || now.page !== before.page) refresh().catch(console.warn) })
}

function guide(grid, set, remove) {
  const kind = grid.pattern ?? 'COLUMNS', stretches = (grid.alignment ?? 'STRETCH') === 'STRETCH', isGrid = kind === 'GRID'
  const put = more => set({ ...grid, ...more })
  const number = (key, label, mark, more) => numberField({ label, mark, key: 'guide' + key, value: grid[key] ?? 0, set: v => put({ [key]: v }), ...more })
  const [first, last] = kind === 'ROWS' ? [t('위쪽'), t('아래쪽')] : [t('왼쪽'), t('오른쪽')]
  return h('div.guide',
    h('div.item', colorChip(grid.color, t('가이드 색상'), color => put({ color })), icon(KINDS[kind][1], 14), h('span.name', t(KINDS[kind][0])), iconButton(grid.visible === false ? 'eye-off' : 'eye', t('표시'), () => put({ visible: grid.visible === false })), iconButton('minus', t('지우기'), remove)),
    isGrid ? row(number('sectionSize', t('크기'), 'ruler', { min: 1 }), number('offset', t('시작 위치'), 'move-diagonal'))
      : [row(selectField({ label: t('정렬'), key: 'guidealign', value: grid.alignment ?? 'STRETCH', options: [['STRETCH', t('늘이기')], ['MIN', first], ['CENTER', t('가운데')], ['MAX', last]], set: alignment => put(alignment === 'STRETCH' ? { alignment, count: grid.count === 'AUTO' ? 12 : grid.count } : { alignment, sectionSize: grid.sectionSize ?? 60 }) }),
        numberField({ label: t('개수'), mark: 'hash', key: 'guidecount', value: grid.count === 'AUTO' ? null : grid.count, min: 1, max: 1000, ...(stretches ? {} : { empty: t('자동') }), set: v => put({ count: v === null ? 'AUTO' : Math.round(v) }) })),
      row(number('gutterSize', t('사이 간격'), 'between-vertical-start', { min: 0 }), number('offset', stretches ? t('바깥 여백') : t('시작 위치'), 'move-horizontal')),
      !stretches && row(number('sectionSize', kind === 'ROWS' ? t('높이') : t('너비'), kind === 'ROWS' ? 'H' : 'W', { min: 1 }))])
}

export function gridList(nodes) {
  const grids = same(nodes, 'layoutGrids', []), list = grids === MIXED ? null : grids, style = same(nodes, 'gridStyle', null)
  const store = layoutGrids => change({ layoutGrids })
  const actions = h('span', iconButton('palette', t('공유 스타일'), event => styleMenu(event.currentTarget, 'GRID', 'gridStyle', list)),
    iconButton('plus', t('레이아웃 가이드 추가'), event => menu(event.currentTarget, Object.entries(KINDS).map(([kind, [name]]) => [t(name), () => store([...(list ?? []), FRESH[kind]])]))))
  if (style && style !== MIXED) return section(t('레이아웃 가이드'), actions, styled(style, 'gridStyle'))
  if (!list) return section(t('레이아웃 가이드'), actions, h('p.hint', t('서로 다른 값이 섞여 있습니다. 추가하면 모두 바뀝니다.')))
  return section(t('레이아웃 가이드'), actions, list.map((grid, index) => guide(grid, next => store(list.map((g, i) => i === index ? next : g)), () => store(list.filter((_, i) => i !== index)))))
}
