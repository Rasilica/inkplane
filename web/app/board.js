// Boards: notes, shapes with a text, lines between layers and mind maps.
import { ask, state } from './link.js'
import { attempt, dialog, h, iconButton, t } from './dom.js'
import { change, run } from './edits.js'
import { MIXED, numberField, row, section, segments, selectField, textField } from './fields.js'
import { colorChip, seen } from './color.js'
import { ACCENT, addPainter, boxCorners, corners, marks } from './overlay.js'
import { grips, queue, tool, TOOLS } from './pointer.js'
import { CAPS } from './looks.js'
import { typing, writeOn } from './text.js'
import { toPage, view } from './view.js'

export const KINDS = { STICKY: '스티키 메모', SHAPE: '글자 도형', TOPIC: '마인드맵 주제', CONNECTOR: '커넥터' }
const COLORS = [['#FFE8A3', '노랑'], ['#FFD3A8', '주황'], ['#FFC7C2', '빨강'], ['#F8C9EC', '분홍'], ['#D9CCFF', '보라'], ['#C2DBFF', '파랑'], ['#BDECEB', '청록'], ['#CDF4D3', '초록'], ['#E6E6E6', '회색'], ['#FFFFFF', '흰색']]
const SHAPES = [['SQUARE', '사각형'], ['ROUNDED_RECTANGLE', '둥근 사각형'], ['ELLIPSE', '원'], ['DIAMOND', '마름모'], ['TRIANGLE_UP', '삼각형'], ['TRIANGLE_DOWN', '뒤집힌 삼각형'], ['PARALLELOGRAM_RIGHT', '오른쪽 평행사변형'], ['PARALLELOGRAM_LEFT', '왼쪽 평행사변형'], ['TRAPEZOID', '사다리꼴'], ['PENTAGON', '오각형'],
  ['HEXAGON', '육각형'], ['OCTAGON', '팔각형'], ['STAR', '별'], ['PLUS', '십자'], ['ARROW_LEFT', '왼쪽 화살표'], ['ARROW_RIGHT', '오른쪽 화살표'], ['CHEVRON', '갈매기표'], ['SPEECH_BUBBLE', '말풍선'], ['SHIELD', '방패'], ['ENG_DATABASE', '데이터베이스'], ['ENG_QUEUE', '대기열'], ['ENG_FILE', '파일'], ['ENG_FOLDER', '폴더'],
  ['PREDEFINED_PROCESS', '정의된 처리'], ['INTERNAL_STORAGE', '내부 저장소'], ['MANUAL_INPUT', '수동 입력'], ['DOCUMENT_SINGLE', '문서'], ['DOCUMENT_MULTIPLE', '여러 문서'], ['SUMMING_JUNCTION', '합류'], ['OR', '논리합']]
const SIDES = ['TOP', 'RIGHT', 'BOTTOM', 'LEFT']
/** Between a note and the buttons that continue it, their size and the smallest note that has them. */
const AWAY = 22, BUTTON = 9, LEAST = 40, PULLED = 6

/** What a node is on a board, or undefined. */
export const kindOf = node => node.connector ? 'CONNECTOR' : node.topic ? 'TOPIC' : ['STICKY', 'SHAPE'].find(k => k === node.board?.kind)

// ── Going on from a note ─────────────────────────────────────────────────

/** Make a topic and write on it. It is gone again when nothing is written. */
export const addTopic = args => queue(async () => {
  await ask('gesture')
  try { await writeOn((await ask('add_topic', args)).id, { fresh: true, keeps: false }) } catch (error) { await ask('gesture_end', { keep: false }); throw error }
})

const addNext = (id, side) => queue(async () => {
  const made = await ask('add_next', { id, side })
  await writeOn(made.id)
})

/** The buttons around the selected note: where they are and what side they stand for. */
function buttons() {
  const one = state.outlines[0]
  if (state.selection.length !== 1 || !/^(STICKY|SHAPE|TOPIC)$/.test(one?.board) || one.locked || one.inside || tool !== 'move' || typing() || marks.busy) return []
  const p = corners(one), center = [(p[0][0] + p[2][0]) / 2, (p[0][1] + p[2][1]) / 2]
  if (Math.min(Math.hypot(p[1][0] - p[0][0], p[1][1] - p[0][1]), Math.hypot(p[3][0] - p[0][0], p[3][1] - p[0][1])) < LEAST * (one.board === 'TOPIC' ? .5 : 1)) return []
  return SIDES.flatMap((side, i) => {
    if (one.board === 'TOPIC' && (side === 'TOP' || side === 'LEFT')) return []
    const middle = [0, 1].map(axis => (p[i][axis] + p[(i + 1) % 4][axis]) / 2), out = middle.map((v, axis) => v - center[axis]), length = Math.hypot(...out) || 1
    return [{ one, side, middle, at: middle.map((v, axis) => v + out[axis] / length * AWAY) }]
  })
}

function grab(point) {
  const found = buttons().find(({ at }) => Math.hypot(point[0] - at[0], point[1] - at[1]) <= BUTTON + 2)
  if (!found) return null
  const { one: { id, board }, side, at } = found
  return {
    cursor: 'pointer',
    // Pulling at it draws a line instead.
    move: to => board !== 'TOPIC' && Math.hypot(to[0] - at[0], to[1] - at[1]) > PULLED ? { kind: 'CONNECT', extra: { from: id, side, set: TOOLS.connector.style } } : null,
    end(_, keep) {
      if (!keep) return
      if (board === 'TOPIC') addTopic(side === 'RIGHT' ? { to: id } : { after: id }); else addNext(id, side)
    },
  }
}

function paint(ink) {
  for (const { at } of buttons()) {
    ink.fillStyle = ACCENT
    ink.beginPath(); ink.arc(...at, BUTTON, 0, 7); ink.fill()
    ink.fillStyle = '#fff'
    ink.fillRect(at[0] - 4, at[1] - .75, 8, 1.5)
    ink.fillRect(at[0] - .75, at[1] - 4, 1.5, 8)
  }
  if (!marks.join) return
  // The layer that takes the end of a line, and the places it can end at.
  const p = boxCorners(marks.join.box)
  ink.strokeStyle = ACCENT
  ink.lineWidth = 2
  ink.strokeRect(p[0][0], p[0][1], p[2][0] - p[0][0], p[2][1] - p[0][1])
  SIDES.forEach((side, i) => {
    const chosen = side === marks.join.side
    ink.beginPath(); ink.arc((p[i][0] + p[(i + 1) % 4][0]) / 2, (p[i][1] + p[(i + 1) % 4][1]) / 2, chosen ? 6 : 4, 0, 7)
    ink.fillStyle = chosen ? ACCENT : '#fff'
    ink.fill(); ink.stroke()
  })
}

export function startBoard() {
  addPainter(paint)
  grips.push(grab)
}

/** Keys of the selected note, topic or line. Returns whether it had a use for this one. */
export function boardKey(key) {
  const one = state.selection.length === 1 && state.outlines[0]
  if (!one?.board || one.locked || one.inside) return false
  const isTopic = one.board === 'TOPIC'
  if (isTopic && (key === 'Tab' || key === 'Enter')) addTopic(key === 'Tab' ? { to: one.id } : { after: one.id })
  else if (key === 'F2' || key === 'Enter') queue(() => writeOn(one.id))
  else return false
  return true
}

/** Lines from each selected layer to the next one. */
export const joinSelected = () => {
  const ids = [...state.selection]
  return run('apply_transaction', { label: 'connect', commands: ids.slice(1).map((to, i) => ({ name: 'create_connector', args: { from: ids[i], to } })) })
}

export function openMindMap() {
  const input = h('textarea.code', { rows: 14, 'aria-label': t('개요'), spellcheck: false, placeholder: t('한 줄에 주제를 하나씩 적고, 아래 주제는 앞을 띄어 적습니다.') })
  const make = () => attempt(async () => {
    if (!input.value.trim()) { input.focus(); return }
    const [x, y] = toPage(view.width / 4, view.height / 2)
    await run('create_mind_map', { outline: input.value, title: t('새 주제'), x: Math.round(x), y: Math.round(y) })
    box.close()
  })
  input.addEventListener('keydown', event => {
    event.stopPropagation()
    if (event.key === 'Enter' && (event.metaKey || event.ctrlKey)) make()
    // An outline is written with tabs; Escape still leaves the field.
    if (event.key === 'Tab' && !event.shiftKey && !event.isComposing) { event.preventDefault(); input.setRangeText('  ', input.selectionStart, input.selectionEnd, 'end') }
  })
  const box = dialog(t('개요로 마인드맵 만들기'), input, h('div.row', h('p.hint', t('Tab 키는 두 칸을 띄웁니다. 문서의 목록을 그대로 붙여 넣을 수도 있습니다.')), h('button.primary', { type: 'button', onclick: make }, t('만들기'))))
  box.classList.add('large')
  box.addEventListener('cancel', event => { if (input.value.trim() && !confirm(t('고친 내용을 버릴까요?'))) event.preventDefault() })
  input.focus()
}

// ── The panel ────────────────────────────────────────────────────────────

const same = values => values.every(v => v === values[0]) ? values[0] : MIXED
const isDrawn = node => node.board?.kind === 'SHAPE' && !/^(SQUARE|ROUNDED_RECTANGLE)$/.test(node.board.shape)

/** Whether the outline of a frame is drawn by a layer in it, which then has its paints. */
export const drawsItself = nodes => !nodes.some(isDrawn)

/** What all selected layers are on a board has fields of its own. */
export async function boardSection(nodes) {
  const kinds = new Set(nodes.map(kindOf))
  if (kinds.has(undefined) || nodes.length < state.selection.length) return null
  if (kinds.size === 1 && kinds.has('CONNECTOR')) return lineSection(nodes)
  return kinds.has('CONNECTOR') ? null : noteSection(nodes, kinds)
}

async function noteSection(nodes, kinds) {
  const looks = await Promise.all(nodes.map(async n => isDrawn(n) ? (await ask('get_node', { id: n.id, depth: 1 })).children.find(c => c.board?.kind === 'OUTLINE') ?? n : n))
  const paint = key => same(looks.map(n => n[key]?.[0]?.color)), now = paint('fills'), edge = paint('strokes'), kind = [...kinds][0]
  // The next one looks like it.
  const color = value => { if (TOOLS[kind.toLowerCase()]) keep(kind, { color: value }); change({ fills: value }) }
  const shapes = kinds.size === 1 && kind === 'SHAPE', shape = same(nodes.map(n => n.board?.shape))
  return section(t(kinds.size === 1 ? KINDS[kind] : '보드'), colorChip(now === MIXED || !now ? '#FFFFFF' : now, t('다른 색상'), color),
    h('div.swatches', { role: 'group', 'aria-label': t('색상') }, COLORS.map(([value, name]) => h('button', { type: 'button', title: t(name), 'aria-label': t(name), 'aria-pressed': String(now !== MIXED && now?.toUpperCase() === value), style: { background: seen(value) }, onclick: () => color(value) }))),
    shapes && selectField({ label: t('도형 종류'), key: 'shape', mark: 'shapes', value: shape, options: SHAPES.map(([v, n]) => [v, t(n)]), set: next => { keep(kind, { shape: next }); change({ board: { kind: 'SHAPE', shape: next } }) } }),
    shapes && !drawsItself(nodes) && row(h('span.name', t('테두리')), colorChip(edge === MIXED || !edge ? '#1E1E1E' : edge, t('테두리 색상'), strokes => change({ strokes })),
      edge !== MIXED && edge && numberField({ label: t('두께'), mark: 'align-justify', key: 'edge', min: 0, value: same(looks.map(n => n.strokeWeight ?? 1)), set: strokeWeight => change({ strokes: edge, strokeWeight }) })))
}

const keep = (kind, more) => { const one = TOOLS[kind.toLowerCase()]; one.set = { ...one.set, ...more } }

async function lineSection(nodes) {
  const lines = nodes.map(n => n.connector), one = lines.length === 1 ? lines[0] : null
  const put = more => run('apply_transaction', { label: 'update_node', commands: nodes.map(n => ({ name: 'update_node', args: { id: n.id, set: { connector: { ...n.connector, ...(typeof more === 'function' ? more(n.connector) : more) } } } })) })
  const set = more => { TOOLS.connector.style = { ...TOOLS.connector.style, ...more }; put(more) }
  const cap = (key, label, mark) => selectField({ label, mark, key, value: same(lines.map(l => l[key] ?? 'NONE')), options: CAPS.map(([v, n]) => [v, t(n)]), set: v => set({ [key]: v }) })
  const words = one?.label ? (await ask('get_node', { id: one.label }).catch(() => null))?.characters : ''
  return section(t('커넥터'), iconButton('arrow-left-right', t('화살표 방향 바꾸기'), () => put(l => ({ startCap: l.endCap ?? 'NONE', endCap: l.startCap ?? 'NONE' }))),
    segments({ label: t('선 종류'), value: same(lines.map(l => l.line)), options: [['STRAIGHT', 'slash', t('직선')], ['ELBOWED', 'workflow', t('꺾은선')], ['CURVED', 'spline', t('곡선')]], set: line => set({ line }) }),
    row(cap('startCap', t('시작점 모양'), 'arrow-left'), cap('endCap', t('끝점 모양'), 'arrow-right')),
    one && textField({ label: t('라벨'), key: 'label', value: words, placeholder: t('라벨'), set: text => run('set_label', { id: nodes[0].id, text }) }))
}
