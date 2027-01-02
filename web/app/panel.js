// The design tab: properties of what is selected.
import { ask, onState, state } from './link.js'
import { $, attempt, debounce, h, iconButton, menu, t } from './dom.js'
import { change, isLive, live, run } from './edits.js'
import { MIXED, check, numberField, row, section, segments, selectField } from './fields.js'
import { BLENDS } from './color.js'
import { onTyping } from './text.js'
import { effectList, paintList, strokeExtras } from './looks.js'
import { gridList } from './grids.js'
import { textSection } from './type.js'
import { componentSection, exposeSection, instanceSection } from './parts.js'
import { pageSection } from './page.js'
import { exportSection } from './export.js'
import { statusSection } from './statuses.js'
import { specSection } from './specs.js'
import { boardSection, drawsItself, kindOf, KINDS } from './board.js'
import { webSection } from './web-page.js'

const MOST = 100
let tab = 'design', turn = 0
const tabs = new Map()

/** Add a tab: `build(nodes, parent)` returns its content. */
export const addTab = (name, build) => tabs.set(name, build)
export const currentTab = () => tab

export function setTab(name) {
  tab = name
  for (const button of document.querySelectorAll('#tabs button')) button.setAttribute('aria-selected', String(button.dataset.tab === name))
  refresh()
}

/** What all nodes have in common, or MIXED. */
export function common(nodes, key, other) {
  const values = nodes.map(n => n[key] ?? other), first = JSON.stringify(values[0])
  return values.every(v => JSON.stringify(v) === first) ? values[0] : MIXED
}

async function build() {
  const mine = ++turn, ids = state.selection.slice(0, MOST)
  const nodes = (await Promise.all(ids.map(id => ask('get_node', { id }).catch(() => null)))).filter(Boolean)
  const parent = nodes[0]?.parent && nodes.every(n => n.parent === nodes[0].parent) ? await ask('get_node', { id: nodes[0].parent }).catch(() => null) : null
  if (mine !== turn) return
  const content = await tabs.get(tab)(nodes, parent)
  if (mine !== turn || isLive) return
  const focus = document.activeElement?.dataset?.key, panel = $('panel'), top = panel.scrollTop, next = [content].flat().filter(Boolean)
  // A tab that keeps its elements keeps the focus and the characters being composed in them.
  if (next.length === panel.children.length && next.every((el, i) => el === panel.children[i])) return
  const inside = panel.contains(document.activeElement) && focus
  panel.replaceChildren(...next)
  panel.scrollTop = top
  if (inside) panel.querySelector(`[data-key="${CSS.escape(focus)}"]`)?.focus({ preventScroll: true })
}

const later = debounce(() => {
  const { page } = state
  // Another document can come while the old page is asked for. It has its own turn.
  attempt(() => build().catch(error => { if (state.page === page) throw error }))
}, 30)
export const refresh = later

export function startPanel() {
  addTab('design', design)
  for (const button of document.querySelectorAll('#tabs button')) button.onclick = () => setTab(button.dataset.tab)
  onState((now, before, cause) => { if (!isLive && cause !== 'motion_show') later() })
  onTyping(() => later())
  later()
}

// ── Design ───────────────────────────────────────────────────────────────

const HOLDS = /^(FRAME|COMPONENT|COMPONENT_SET|INSTANCE|SECTION)$/

async function design(nodes, parent) {
  if (!nodes.length) return pageSection()
  const all = key => common(nodes, key), one = nodes.length === 1 ? nodes[0] : null
  const inside = nodes.some(n => n.id.startsWith('I')), kinds = new Set(nodes.map(n => n.type))
  const isText = kinds.size === 1 && kinds.has('TEXT'), isBoard = nodes.every(kindOf), own = drawsItself(nodes)
  return [
    head(nodes, one, inside),
    !inside && arrange(nodes, parent),
    one && specSection(one),
    isBoard && await boardSection(nodes),
    one && webSection(one),
    place(nodes, parent, all, inside),
    size(nodes, parent, all),
    !isBoard && nodes.every(n => HOLDS.test(n.type) && n.type !== 'SECTION') && flow(nodes, all),
    one?.type === 'INSTANCE' && await instanceSection(one),
    one && /^COMPONENT/.test(one.type) && componentSection(one),
    one?.component && await exposeSection(one),
    looks(nodes, all),
    one && shape(one),
    isText && await textSection(nodes),
    own && !kinds.has('GROUP') && !nodes.some(n => n.connector) && paintList(nodes, 'fills', t('채우기')),
    own && !kinds.has('GROUP') && !kinds.has('SECTION') && [paintList(nodes, 'strokes', t('테두리'), strokeExtras(nodes))],
    effectList(nodes),
    !isBoard && nodes.every(n => /^(FRAME|COMPONENT|INSTANCE)$/.test(n.type)) && gridList(nodes),
    !inside && !isBoard && await statusSection(nodes, parent),
    exportSection(nodes),
  ].flat()
}

export const TYPES = { FRAME: '프레임', GROUP: '그룹', SECTION: '섹션', COMPONENT: '컴포넌트', COMPONENT_SET: '변형 묶음', INSTANCE: '인스턴스', RECTANGLE: '사각형', ELLIPSE: '원', POLYGON: '다각형', STAR: '별', LINE: '선', VECTOR: '벡터', BOOLEAN_OPERATION: '도형 연산', TEXT: '텍스트', SLICE: '슬라이스' }

function head(nodes, one, inside) {
  const ids = state.selection, several = nodes.length > 1
  const actions = [
    several && nodes.every(n => n.type === 'COMPONENT') && iconButton('component', t('변형으로 묶기'), () => run('combine_variants', { ids })),
    !inside && !nodes.some(n => /^COMPONENT|INSTANCE/.test(n.type)) && iconButton('component', t('컴포넌트 만들기'), () => run('create_component', { ids })),
    !inside && iconButton('scan', t('마스크로 사용'), () => run('mask', { ids }), { 'aria-pressed': String(one?.isMask === true) }),
    several && !inside && iconButton('combine', t('도형 합치기'), event => menu(event.currentTarget, [
      [t('합치기'), () => run('boolean', { ids, operation: 'UNION' })], [t('빼기'), () => run('boolean', { ids, operation: 'SUBTRACT' })],
      [t('교차'), () => run('boolean', { ids, operation: 'INTERSECT' })], [t('겹친 부분 제외'), () => run('boolean', { ids, operation: 'EXCLUDE' })], null,
      [t('벡터로 병합'), () => run('flatten', { ids })],
    ])),
  ]
  return h('section.head', h('h2', several ? t('레이어 {0}개', state.selection.length) : t(KINDS[kindOf(one)] ?? TYPES[one.type] ?? one.type)), h('span', actions))
}

function arrange(nodes, parent) {
  const ids = state.selection, off = nodes.length < 2 && !parent?.width
  const align = (to, name, label) => iconButton(name, label, () => run('align', { ids, to }), { disabled: off })
  return h('section.align', align('LEFT', 'align-start-vertical', t('왼쪽 정렬')), align('CENTER', 'align-center-vertical', t('가로 가운데 정렬')), align('RIGHT', 'align-end-vertical', t('오른쪽 정렬')),
    align('TOP', 'align-start-horizontal', t('위쪽 정렬')), align('MIDDLE', 'align-center-horizontal', t('세로 가운데 정렬')), align('BOTTOM', 'align-end-horizontal', t('아래쪽 정렬')),
    iconButton('ellipsis', t('간격 정리'), event => menu(event.currentTarget, [
      [t('가로 간격 같게'), () => run('distribute', { ids, axis: 'HORIZONTAL' }), '', ids.length < 3], [t('세로 간격 같게'), () => run('distribute', { ids, axis: 'VERTICAL' }), '', ids.length < 3],
    ])))
}

const number = (nodes, key, label, more = {}) => numberField({
  label, value: common(nodes, key, more.other), set: value => change({ [key]: value }), key,
  live: () => { const session = live(); return { set: value => session.set({ [key]: value }), end: session.end } }, ...more,
})

const flows = parent => parent?.layoutMode && parent.layoutMode !== 'NONE'

function place(nodes, parent, all, inside) {
  const flowing = flows(parent) && nodes.every(n => n.layoutPositioning !== 'ABSOLUTE')
  const free = parent && HOLDS.test(parent.type) && !flowing && parent.type !== 'SECTION'
  const now = all('constraints'), pins = { MIN: 0, CENTER: 1, MAX: 2, STRETCH: 3, SCALE: 4 }
  const pin = (axis, label, names) => selectField({ label, mark: axis === 'horizontal' ? 'move-horizontal' : 'move-vertical', key: 'pin' + axis, value: now === MIXED ? MIXED : now?.[axis] ?? 'MIN', options: Object.keys(pins).map(k => [k, names[pins[k]]]), set: v => change({ constraints: { ...(now === MIXED ? {} : { horizontal: 'MIN', vertical: 'MIN', ...now }), [axis]: v } }) })
  return section(t('위치'), flows(parent) && !inside && iconButton('pin', t('자동 배치에서 빼기'), () => change({ layoutPositioning: flowing ? 'ABSOLUTE' : 'AUTO' }), { 'aria-pressed': String(!flowing) }),
    row(number(nodes, 'x', 'X', { mark: 'X', disabled: flowing || inside }), number(nodes, 'y', 'Y', { mark: 'Y', disabled: flowing || inside })),
    free && !inside && row(pin('horizontal', t('가로 고정'), [t('왼쪽'), t('가운데'), t('오른쪽'), t('양쪽'), t('비율')]), pin('vertical', t('세로 고정'), [t('위쪽'), t('가운데'), t('아래쪽'), t('양쪽'), t('비율')])),
    row(number(nodes, 'rotation', t('회전'), { mark: 'rotate-cw', suffix: '°', other: 0, disabled: inside }), !inside && h('span.pair', iconButton('flip-horizontal-2', t('좌우 뒤집기'), () => run('flip', { ids: state.selection, axis: 'HORIZONTAL' })), iconButton('flip-vertical-2', t('상하 뒤집기'), () => run('flip', { ids: state.selection, axis: 'VERTICAL' })))))
}

function size(nodes, parent, all) {
  const flowing = flows(parent) && nodes.every(n => n.layoutPositioning !== 'ABSOLUTE')
  const hugs = nodes.every(n => n.type === 'TEXT' || flows(n))
  const mode = (key, label) => {
    const options = [['FIXED', t('고정')], hugs && ['HUG', t('내용 맞춤')], flowing && ['FILL', t('채움')]].filter(Boolean)
    return options.length > 1 && selectField({ label, key, value: common(nodes, key, 'FIXED'), options, set: v => change({ [key]: v }) })
  }
  const [wide, tall] = [mode('layoutSizingHorizontal', t('너비 방식')), mode('layoutSizingVertical', t('높이 방식'))]
  const limits = ['minWidth', 'maxWidth', 'minHeight', 'maxHeight'], shown = limits.some(key => nodes.some(n => n[key] !== undefined))
  const names = { minWidth: t('최소 너비'), maxWidth: t('최대 너비'), minHeight: t('최소 높이'), maxHeight: t('최대 높이') }
  const limit = key => number(nodes, key, names[key], { min: 0, empty: t('없음') })
  const locked = all('lockAspectRatio') === true
  return section(t('크기'), h('span', iconButton(locked ? 'lock' : 'lock-open', t('비율 유지'), () => change({ lockAspectRatio: !locked }), { 'aria-pressed': String(locked) }), (flowing || nodes.every(flows)) && iconButton('ruler', t('최소·최대 크기'), () => { $('panel').querySelector('.limits').hidden ^= 1 })),
    row(number(nodes, 'width', t('너비'), { mark: 'W', min: 0 }), number(nodes, 'height', t('높이'), { mark: 'H', min: 0 })),
    (wide || tall) && row(wide, tall),
    h('div.limits', { hidden: !shown }, row(limit('minWidth'), limit('maxWidth')), row(limit('minHeight'), limit('maxHeight'))))
}

function flow(nodes, all) {
  const mode = common(nodes, 'layoutMode', 'NONE'), ids = state.selection, on = mode !== 'NONE' && mode !== MIXED
  const start = layoutMode => layoutMode === 'NONE' ? run('set_auto_layout', { ids, layoutMode }) : on ? change({ layoutMode }) : run('set_auto_layout', { ids, layoutMode })
  const content = [segments({ label: t('배치 방향'), value: mode, options: [['NONE', 'square-dashed', t('자유 배치')], ['HORIZONTAL', 'columns-3', t('가로 배치')], ['VERTICAL', 'rows-3', t('세로 배치')], ['GRID', 'grid-2x2', t('격자 배치')]], set: start })]
  if (on && mode !== 'GRID') {
    const between = all('primaryAxisAlignItems') === 'SPACE_BETWEEN', across = common(nodes, 'counterAxisAlignItems', 'MIN'), along = common(nodes, 'primaryAxisAlignItems', 'MIN')
    const spots = ['MIN', 'CENTER', 'MAX'], isRow = mode === 'HORIZONTAL'
    const names = [[t('왼쪽 위'), t('가운데 위'), t('오른쪽 위')], [t('왼쪽 가운데'), t('정가운데'), t('오른쪽 가운데')], [t('왼쪽 아래'), t('가운데 아래'), t('오른쪽 아래')]]
    const pad = h('div.spots', { role: 'group', 'aria-label': t('정렬') }, spots.flatMap((v, y) => spots.map((u, x) => {
      const [main, cross] = isRow ? [u, v] : [v, u], chosen = cross === across && (between || main === along)
      return h('button', { type: 'button', 'aria-label': names[y][x], title: names[y][x], 'aria-pressed': String(chosen), onclick: () => change(between ? { counterAxisAlignItems: cross } : { primaryAxisAlignItems: main, counterAxisAlignItems: cross }) })
    })))
    content.push(row(pad, h('div.stack', number(nodes, 'itemSpacing', t('간격'), { mark: isRow ? 'between-vertical-start' : 'between-horizontal-start', disabled: between, other: 0 }),
      selectField({ label: t('간격 방식'), value: between ? 'SPACE_BETWEEN' : 'PACKED', options: [['PACKED', t('간격 고정')], ['SPACE_BETWEEN', t('양끝 맞춤')]], set: v => change({ primaryAxisAlignItems: v === 'PACKED' ? 'MIN' : v }) }))))
    if (isRow) content.push(row(check(t('줄바꿈'), all('layoutWrap') === 'WRAP', on => change({ layoutWrap: on ? 'WRAP' : 'NO_WRAP' })), all('layoutWrap') === 'WRAP' ? number(nodes, 'counterAxisSpacing', t('줄 간격'), { mark: 'between-horizontal-start', other: 0 }) : check(t('글자 기준선'), across === 'BASELINE', on => change({ counterAxisAlignItems: on ? 'BASELINE' : 'MIN' }))))
  }
  if (mode === 'GRID') {
    const count = key => { const list = common(nodes, key, []); return Array.isArray(list) ? list.length : list }
    content.push(row(numberField({ label: t('열'), mark: 'columns-3', value: count('gridColumns'), min: 1, max: 100, set: v => change({ gridColumns: v }) }), numberField({ label: t('행'), mark: 'rows-3', value: count('gridRows'), min: 1, max: 100, set: v => change({ gridRows: v }) })),
      row(number(nodes, 'gridColumnGap', t('열 간격'), { mark: 'between-vertical-start', min: 0, other: 0 }), number(nodes, 'gridRowGap', t('행 간격'), { mark: 'between-horizontal-start', min: 0, other: 0 })))
  }
  if (on) {
    const padding = common(nodes, 'padding', 0), sides = Array.isArray(padding) ? padding : Array(4).fill(padding)
    const side = (at, label, mark) => {
      const next = v => Object.fromEntries(at.map(i => [['paddingTop', 'paddingRight', 'paddingBottom', 'paddingLeft'][i], v]))
      return numberField({ label, mark, key: 'pad' + at.join(''), min: 0, value: at.every(i => sides[i] === sides[at[0]]) ? sides[at[0]] : MIXED, set: v => change(next(v)), live: () => { const session = live(); return { set: v => session.set(next(v)), end: session.end } } })
    }
    const four = sides[0] !== sides[2] || sides[1] !== sides[3]
    content.push(h('div', four ? [row(side([3], t('왼쪽 여백'), 'panel-left'), side([1], t('오른쪽 여백'), 'panel-right')), row(side([0], t('위쪽 여백'), 'panel-top'), side([2], t('아래쪽 여백'), 'panel-bottom'))] : row(side([3, 1], t('좌우 여백'), 'move-horizontal'), side([0, 2], t('상하 여백'), 'move-vertical'), iconButton('ellipsis', t('네 방향 여백'), event => {
      event.currentTarget.closest('div.row').replaceWith(row(side([3], t('왼쪽 여백'), 'panel-left'), side([1], t('오른쪽 여백'), 'panel-right')), row(side([0], t('위쪽 여백'), 'panel-top'), side([2], t('아래쪽 여백'), 'panel-bottom')))
    }))))
  }
  content.push(check(t('넘치는 내용 자르기'), common(nodes, 'clipsContent', false), clipsContent => change({ clipsContent })))
  return section(t('자동 배치'), null, content)
}

function looks(nodes, all) {
  const round = nodes.every(n => /FRAME|COMPONENT|INSTANCE|RECTANGLE|SECTION|POLYGON|STAR|VECTOR|BOOLEAN/.test(n.type))
  const four = nodes.every(n => /FRAME|COMPONENT|INSTANCE|RECTANGLE|SECTION/.test(n.type))
  const radius = common(nodes, 'cornerRadius', 0), corners = Array.isArray(radius) ? radius : null
  const visible = common(nodes, 'visible', true)
  const corner = (i, label) => numberField({ label, mark: ['corner-left-up', 'corner-up-right', 'corner-right-down', 'corner-down-left'][i], key: 'corner' + i, min: 0, value: corners ? corners[i] : radius, set: v => change({ [['topLeftRadius', 'topRightRadius', 'bottomRightRadius', 'bottomLeftRadius'][i]]: v }) })
  const corner4 = () => h('div', row(corner(0, t('왼쪽 위')), corner(1, t('오른쪽 위'))), row(corner(3, t('왼쪽 아래')), corner(2, t('오른쪽 아래'))))
  const opacity = common(nodes, 'opacity', 1), percent = v => ({ opacity: v / 100 })
  return section(t('모양'), h('span', iconButton(visible === false ? 'eye-off' : 'eye', t('표시'), () => change({ visible: visible === false }))),
    row(numberField({ label: t('불투명도'), mark: 'blend', key: 'opacity', value: opacity === MIXED ? MIXED : opacity * 100, min: 0, max: 100, suffix: '%', set: v => change(percent(v)), live: () => { const session = live(); return { set: v => session.set(percent(v)), end: session.end } } }),
      round && (corners ? numberField({ label: t('모서리'), mark: 'radius', key: 'cornerRadius', value: MIXED, min: 0, set: v => change({ cornerRadius: v }) }) : number(nodes, 'cornerRadius', t('모서리'), { mark: 'radius', min: 0, other: 0 })),
      round && four && iconButton('ellipsis', t('모서리마다 따로'), event => { const box = event.currentTarget.closest('section').querySelector('.corners'); box.hidden = !box.hidden })),
    round && four && h('div.corners', { hidden: !corners && !nodes.some(n => n.cornerSmoothing) }, corner4(), numberField({ label: t('모서리 부드러움'), mark: 'squircle', key: 'smooth', min: 0, max: 100, suffix: '%', value: all('cornerSmoothing') === MIXED ? MIXED : (all('cornerSmoothing') ?? 0) * 100, set: v => change({ cornerSmoothing: v / 100 }) })),
    selectField({ label: t('혼합 모드'), mark: 'layers', key: 'blend', value: common(nodes, 'blendMode', 'PASS_THROUGH'), options: [['PASS_THROUGH', t('통과')], ...BLENDS.map(([v, n]) => [v, t(n)])], set: blendMode => change({ blendMode }) }))
}

function shape(node) {
  if (node.type === 'POLYGON' || node.type === 'STAR') return section(t(TYPES[node.type]), null, row(number([node], 'pointCount', t('꼭짓점 수'), { mark: 'hash', min: 3, max: 60 }), node.type === 'STAR' && numberField({ label: t('안쪽 비율'), mark: 'star', value: (node.innerRadius ?? .382) * 100, min: 0, max: 100, suffix: '%', set: v => change({ innerRadius: v / 100 }) })))
  if (node.type === 'ELLIPSE') {
    const arc = node.arcData ?? { startingAngle: 0, endingAngle: Math.PI * 2, innerRadius: 0 }, turn = 180 / Math.PI
    const set = more => change({ arcData: { ...arc, ...more } })
    return section(t('호'), null, row(numberField({ label: t('시작 각도'), mark: 'chart-pie', value: arc.startingAngle * turn, suffix: '°', set: v => set({ startingAngle: v / turn, endingAngle: v / turn + arc.endingAngle - arc.startingAngle }) }),
      numberField({ label: t('채운 비율'), mark: '%', value: (arc.endingAngle - arc.startingAngle) / Math.PI / 2 * 100, min: 0, max: 100, suffix: '%', set: v => set({ endingAngle: arc.startingAngle + v / 100 * Math.PI * 2 }) }),
      numberField({ label: t('구멍 크기'), mark: 'circle-dot', value: arc.innerRadius * 100, min: 0, max: 100, suffix: '%', set: v => set({ innerRadius: v / 100 }) })))
  }
  if (node.type === 'BOOLEAN_OPERATION') return section(t('도형 연산'), null, selectField({ label: t('방식'), value: node.booleanOperation, options: [['UNION', t('합치기')], ['SUBTRACT', t('빼기')], ['INTERSECT', t('교차')], ['EXCLUDE', t('겹친 부분 제외')]], set: booleanOperation => change({ booleanOperation }) }))
  return null
}
