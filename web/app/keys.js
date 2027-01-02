// Every command of the window in one list. Shortcuts, menus and the command search read it.
import { ask, state } from './link.js'
import { h, icon, isMac, openNotices, shownKeys, t, why } from './dom.js'
import { change, run } from './edits.js'
import { cancelDrag, queue, setTool, tool, TOOLS } from './pointer.js'
import { beginText, endText, toggleStyle, typing } from './text.js'
import { beginPoints, endPoints, pointKey, pointing } from './pen.js'
import { addPage, collapseAll, fitPage, nextPage, renameSelected } from './layers.js'
import { fit, view, zoomAt } from './view.js'
import { copyLayers, copyLook, pasteHeld, pasteLook } from './clipboard.js'
import { file, newDocument, openDocument, openRecent, saveDocument } from './files.js'
import { openInvite } from './invite.js'
import { openExport } from './export.js'
import { openVariables } from './tokens.js'
import { openPlugins, pickColor } from './plugins.js'
import { setTab } from './panel.js'
import { togglePlayer } from './player.js'
import { addSlide, startShow } from './slides.js'
import { goTo } from './parts.js'
import { openFind } from './find.js'
import { clearGuides, hasGuides, toggleRulers } from './rulers.js'
import { toggleGrids } from './grids.js'
import { openTrace } from './trace.js'
import { openSpec } from './specs.js'
import { openJsx } from './jsx.js'
import { openScripts } from './scripts.js'
import { openWebPage } from './web-page.js'
import { openStatuses } from './statuses.js'
import { boardKey, joinSelected, openMindMap } from './board.js'
import { closeTab, isSeveral, nextTab } from './tabs.js'
import { toggleTimeline } from './timeline.js'
import { toggleChat } from './chat.js'
import { openDrawing, openPhotos } from './photos.js'
import { openExtras } from './extras.js'

const some = () => state.selection.length > 0
const one = () => state.selection.length === 1
const several = () => state.selection.length > 1
const many = () => state.selection.length > 2
const always = () => true
const on = (name, args = {}) => () => run(name, { ids: [...state.selection], ...args })
const zoomTo = zoom => zoomAt(view.width / 2, view.height / 2, zoom)

/** [group, name, keys, action, when it can run] */
export const COMMANDS = [
  ['파일', '새 문서', '', newDocument],
  ['파일', '열기…', 'Mod+O', openDocument],
  ['파일', '웹 페이지 가져오기…', '', openWebPage],
  ['파일', '저장', 'Mod+S', () => saveDocument()],
  ['파일', '다른 이름으로 저장…', 'Mod+Shift+S', () => saveDocument(true)],
  ['파일', '이 브라우저에 남은 복사본…', '', openRecent],
  ['파일', '탭 닫기', 'Alt+Shift+W', () => closeTab()],
  ['파일', '내보내기…', 'Mod+Shift+E', openExport],
  ['파일', '함께 편집…', '', openInvite, () => !file.live?.hosted],
  ['편집', '실행 취소', 'Mod+Z', () => run('undo'), () => state.undo > 0],
  ['편집', '다시 실행', 'Mod+Shift+Z', () => run('redo'), () => state.redo > 0],
  ['편집', '복사', 'Mod+C', () => copyLayers(false), some],
  ['편집', '잘라내기', 'Mod+X', () => copyLayers(true), some],
  ['편집', '붙여넣기', 'Mod+V', pasteHeld],
  ['편집', '모양 복사', 'Mod+Alt+C', copyLook, some],
  ['편집', '모양 붙여넣기', 'Mod+Alt+V', pasteLook, some],
  ['편집', '복제', 'Mod+D', on('duplicate_node', { by: [16, 16] }), some],
  ['편집', '지우기', 'Backspace', on('delete_node'), some],
  ['편집', '모두 선택', 'Mod+A', () => select('ALL')],
  ['편집', '같은 종류 모두 선택', '', () => select('ALIKE'), some],
  ['편집', '이름 변경', 'Mod+R', () => renameSelected(), some],
  ['정렬 순서', '맨 앞으로', ']', on('reorder', { to: 'FRONT' }), some],
  ['정렬 순서', '앞으로', 'Mod+]', on('reorder', { to: 'FORWARD' }), some],
  ['정렬 순서', '뒤로', 'Mod+[', on('reorder', { to: 'BACKWARD' }), some],
  ['정렬 순서', '맨 뒤로', '[', on('reorder', { to: 'BACK' }), some],
  ['레이어', '그룹으로 묶기', 'Mod+G', on('group'), some],
  ['레이어', '프레임으로 감싸기', 'Mod+Alt+G', on('frame_selection'), some],
  ['레이어', '그룹 풀기', 'Mod+Shift+G', on('ungroup'), some],
  ['레이어', '자동 배치 추가', 'Shift+A', addFlow, some],
  ['레이어', '컴포넌트 만들기', 'Mod+Alt+K', on('create_component'), some],
  ['레이어', '인스턴스 연결 끊기', 'Mod+Alt+B', on('detach_instance'), some],
  ['레이어', '마스크로 사용', 'Mod+Alt+M', on('mask'), some],
  ['레이어', '커넥터로 잇기', '', joinSelected, several],
  ['레이어', '표시·숨기기', 'Mod+Shift+H', () => flag('visible', true), some],
  ['레이어', '잠그기·풀기', 'Mod+Shift+L', () => flag('locked', false), some],
  ['도형', '합치기', 'Mod+Alt+U', on('boolean', { operation: 'UNION' }), several],
  ['도형', '빼기', 'Mod+Alt+S', on('boolean', { operation: 'SUBTRACT' }), several],
  ['도형', '교차', 'Mod+Alt+I', on('boolean', { operation: 'INTERSECT' }), several],
  ['도형', '겹친 부분 제외', 'Mod+Alt+X', on('boolean', { operation: 'EXCLUDE' }), several],
  ['도형', '벡터로 병합', 'Mod+E', on('flatten'), some],
  ['도형', '테두리를 도형으로', 'Mod+Shift+O', on('outline_stroke'), some],
  ['도형', '이미지를 벡터로 변환…', '', openTrace, one],
  ['도형', '좌우 뒤집기', 'Shift+H', on('flip', { axis: 'HORIZONTAL' }), some],
  ['도형', '상하 뒤집기', 'Shift+V', on('flip', { axis: 'VERTICAL' }), some],
  ['정렬', '왼쪽 정렬', 'Alt+A', on('align', { to: 'LEFT' }), some],
  ['정렬', '가로 가운데 정렬', 'Alt+H', on('align', { to: 'CENTER' }), some],
  ['정렬', '오른쪽 정렬', 'Alt+D', on('align', { to: 'RIGHT' }), some],
  ['정렬', '위쪽 정렬', 'Alt+W', on('align', { to: 'TOP' }), some],
  ['정렬', '세로 가운데 정렬', 'Alt+V', on('align', { to: 'MIDDLE' }), some],
  ['정렬', '아래쪽 정렬', 'Alt+S', on('align', { to: 'BOTTOM' }), some],
  ['정렬', '가로 간격 같게', isMac ? 'Ctrl+Alt+H' : 'Alt+Shift+H', on('distribute', { axis: 'HORIZONTAL' }), many],
  ['정렬', '세로 간격 같게', isMac ? 'Ctrl+Alt+V' : 'Alt+Shift+V', on('distribute', { axis: 'VERTICAL' }), many],
  ['보기', '확대', 'Mod+=', () => zoomTo(view.zoom * 1.5)],
  ['보기', '축소', 'Mod+-', () => zoomTo(view.zoom / 1.5)],
  ['보기', '100%로 보기', 'Shift+0', () => zoomTo(1)],
  ['보기', '페이지 전체 보기', 'Shift+1', fitPage],
  ['보기', '선택한 레이어에 맞추기', 'Shift+2', () => state.box && fit(state.box, 80, 8), some],
  ['보기', '이전 탭', 'Alt+Shift+[', () => nextTab(-1), isSeveral],
  ['보기', '다음 탭', 'Alt+Shift+]', () => nextTab(1), isSeveral],
  ['보기', '이전 페이지', 'PageUp', () => nextPage(-1)],
  ['보기', '다음 페이지', 'PageDown', () => nextPage(1)],
  ['보기', '새 페이지', '', addPage],
  ['보기', '새 슬라이드', '', addSlide],
  ['보기', '새 스펙 문서…', '', () => openSpec()],
  ['보기', '레이어 모두 접기', 'Alt+L', () => collapseAll()],
  ['보기', '패널 숨기기·표시', 'Mod+\\', () => document.body.classList.toggle('bare')],
  ['보기', '눈금자와 안내선 보기·숨기기', 'Shift+R', toggleRulers],
  ['보기', '레이아웃 가이드 보기·숨기기', 'Shift+G', toggleGrids],
  ['보기', '이 페이지의 안내선 모두 지우기', '', clearGuides, hasGuides],
  ['보기', '프로토타입 재생', 'Mod+Alt+Enter', togglePlayer],
  ['보기', '타임라인 열기·닫기', 'Alt+T', toggleTimeline],
  ['보기', '슬라이드쇼 시작', 'Mod+Shift+Enter', startShow],
  ['도구', 'AI와 대화 열기·닫기', 'Mod+J', toggleChat],
  ['도구', '사진 검색…', '', openPhotos],
  ['도구', 'AI로 그리기…', '', openDrawing],
  ['도구', '사진·이미지·검색 서비스…', '', () => openExtras()],
  ['도구', '개요로 마인드맵 만들기…', '', openMindMap],
  ['도구', 'JSX로 만들기…', '', openJsx],
  ['도구', '스크립트 실행…', '', openScripts],
  ['도구', '변수 편집…', '', openVariables],
  ['도구', '개발 상태 편집…', '', openStatuses],
  ['도구', '모양 프리셋…', '', openPlugins],
  ['도구', '화면에서 색상 고르기', 'I', pickColor],
  ['도구', '디자인 검사', '', () => setTab('inspect')],
  ['도구', '글자 찾아 바꾸기…', 'Mod+Shift+F', openFind],
  ['도구', '레이어 찾기…', 'Mod+F', () => openSearch('layer')],
  ['도구', '명령 찾기…', 'Mod+K', () => openSearch('command')],
  ['도구', '오픈소스 고지…', '', openNotices],
].map(([group, name, keys, action, when = always]) => ({ group, name, keys, action, when }))

export const commandNamed = name => COMMANDS.find(c => c.name === name)

/** Lines of a menu made of commands; null is a line between them. */
export const commandItems = names => names.map(name => {
  if (!name) return null
  const { action, keys, when } = commandNamed(name)
  return [t(name), action, shownKeys(keys), !when()]
})

async function flag(key, first) {
  const node = await ask('get_node', { id: state.selection[0] })
  change({ [key]: !(node[key] ?? first) })
}

async function addFlow() {
  const ids = [...state.selection], nodes = await Promise.all(ids.map(id => ask('get_node', { id })))
  if (nodes.every(n => /^(FRAME|COMPONENT|INSTANCE)$/.test(n.type))) { run('set_auto_layout', { ids }); return }
  queue(async () => {
    const commands = [{ name: 'frame_selection', args: { ids, ref: 'frame' } }, { name: 'set_auto_layout', args: { id: '$frame' } }]
    const { results } = await ask('apply_transaction', { commands, label: 'auto layout', allowProblems: true })
    await ask('set_selection', { ids: [results[0].id] })
  })
}

const select = what => queue(() => ask('select', { what }))

// ── Search for commands and layers ───────────────────────────────────────

/** Layers by name or characters, or by an XPath such as //FRAME[@width > 300]/TEXT. */
async function layersFor(words) {
  if (words.startsWith('/')) return (await ask('query_nodes', { in: 'document', xpath: words, limit: 80 })).nodes
  const [names, texts] = await Promise.all([ask('query_nodes', { in: 'document', name: words, limit: 40 }), ask('query_nodes', { in: 'document', text: words, limit: 40 })])
  return [...new Map([...names.nodes, ...texts.nodes].map(n => [n.id, n])).values()]
}

export function openSearch(kind) {
  const input = h('input', { type: 'search', placeholder: kind === 'layer' ? t('레이어 이름이나 글자, 또는 / 로 시작하는 XPath') : t('명령 이름'), 'aria-label': kind === 'layer' ? t('레이어 찾기') : t('명령 찾기'), autocomplete: 'off', spellcheck: false })
  const list = h('div.results', { role: 'listbox' }), box = h('dialog.search', input, list)
  let at = 0, found = [], turn = 0, problem = null
  const choose = i => { const one = found[i]; if (!one) return; box.close(); one.run() }
  const draw = () => list.replaceChildren(...(found.length ? found.map((one, i) => h('button', { type: 'button', role: 'option', 'aria-selected': String(i === at), onclick: () => choose(i), onpointermove: () => { if (at !== i) { at = i; mark() } } }, one.icon && icon(one.icon, 14), h('span', one.name), h('small', one.note))) : [h('p.empty', problem ?? t('찾은 결과가 없습니다.'))]))
  const mark = () => [...list.children].forEach((el, i) => { el.setAttribute('aria-selected', String(i === at)); if (i === at) el.scrollIntoView({ block: 'nearest' }) })
  const search = async () => {
    const mine = ++turn, words = input.value.trim()
    let next, wrong = null
    if (kind === 'layer') {
      const nodes = words ? await layersFor(words).catch(error => { wrong = why(error); return [] }) : []
      next = nodes.map(n => ({ name: n.name, note: n.characters?.slice(0, 40) ?? '', icon: n.type === 'TEXT' ? 'type' : 'square', run: () => queue(() => goTo(n.id)) }))
    } else next = COMMANDS.filter(c => c.when() && [t(c.name), c.name, t(c.group)].some(s => s.toLowerCase().includes(words.toLowerCase()))).map(c => ({ name: t(c.name), note: shownKeys(c.keys), run: c.action }))
    if (mine !== turn) return
    found = next; at = 0; problem = wrong; draw()
  }
  input.oninput = search
  box.addEventListener('keydown', event => {
    event.stopPropagation()
    if (event.isComposing) return
    const step = { ArrowDown: 1, ArrowUp: -1 }[event.key]
    if (step && found.length) { event.preventDefault(); at = (at + step + found.length) % found.length; mark() }
    if (event.key === 'Enter') { event.preventDefault(); choose(at) }
    // The field would only be emptied.
    if (event.key === 'Escape') { event.preventDefault(); box.close() }
  })
  box.addEventListener('close', () => box.remove())
  box.addEventListener('click', event => { if (event.target === box) box.close() })
  document.body.append(box)
  box.showModal()
  search()
}

// ── Keys ─────────────────────────────────────────────────────────────────

const NAMES = { BracketLeft: '[', BracketRight: ']', Equal: '=', NumpadAdd: '=', Minus: '-', NumpadSubtract: '-', Backslash: '\\', Delete: 'Backspace', NumpadEnter: 'Enter' }

/** The key of an event as written in the list. The place of a key counts, so Hangul works too. */
export function keyOf(event) {
  const { code } = event
  const name = NAMES[code] ?? (/^Key/.test(code) ? code.slice(3) : /^(Digit|Numpad)\d$/.test(code) ? code.slice(-1) : code)
  const mod = isMac ? event.metaKey : event.ctrlKey, ctrl = isMac && event.ctrlKey
  return [mod && 'Mod', ctrl && 'Ctrl', event.altKey && 'Alt', event.shiftKey && 'Shift', name].filter(Boolean).join('+')
}

const inOrder = keys => ['Mod', 'Ctrl', 'Alt', 'Shift'].filter(k => keys.split('+').includes(k)).concat(keys.endsWith('++') ? '+' : keys.split('+').at(-1)).join('+')
const byKey = new Map(COMMANDS.filter(c => c.keys).map(c => [inOrder(c.keys), c]))
byKey.set('Mod+Y', commandNamed('다시 실행'))
// The browser turns these into clipboard events, which carry what was copied elsewhere.
for (const key of ['Mod+C', 'Mod+X', 'Mod+V']) byKey.delete(key)
const byTool = new Map(Object.entries(TOOLS).filter(([, t]) => t.key).map(([name, { key }]) => [key.replace('⇧', 'Shift+'), name]))

const STEPS = { ArrowLeft: [-1, 0], ArrowRight: [1, 0], ArrowUp: [0, -1], ArrowDown: [0, 1] }
let digits = '', digitsAt = 0

function opacity(digit) {
  const now = performance.now()
  digits = now - digitsAt < 600 ? (digits + digit).slice(-2) : digit
  digitsAt = now
  change({ opacity: digits === '0' ? 1 : digits === '00' ? 0 : digits.length === 2 ? Number(digits) / 100 : Number(digits) / 10 })
}

function enterSelection(up) {
  queue(async () => {
    if (!some()) return
    const node = await ask('get_node', { id: state.selection[0] })
    if (up) { if (node.parent && node.parent !== state.page) await ask('set_selection', { ids: [node.parent] }); return }
    if (node.type === 'TEXT') { beginText(node.id); return }
    if (node.type === 'VECTOR') { await beginPoints(node.id); return }
    await ask('select', { what: 'INSIDE' })
  })
}

const isField = el => el?.closest?.('input, textarea, select, [contenteditable], dialog, .menu')

export function startKeys() {
  addEventListener('keydown', event => {
    if (event.isComposing || event.defaultPrevented) return
    const key = keyOf(event)
    if (typing()) {
      if (key === 'Mod+S') { event.preventDefault(); endText().then(() => saveDocument()) }
      return
    }
    if (isField(event.target)) { if (key === 'Mod+S') { event.preventDefault(); event.target.blur(); commandNamed('저장').action() } return }
    if (pointing() && pointKey(event)) { event.preventDefault(); return }
    const found = byKey.get(key)
    if (found) { event.preventDefault(); if (!event.repeat || /^(편집|보기|정렬 순서)$/.test(found.group)) if (found.when()) found.action(); return }
    if (event.metaKey || event.ctrlKey) return
    const wanted = byTool.get(key)
    if (wanted) { event.preventDefault(); if (pointing()) endPoints(); setTool(wanted); return }
    const step = STEPS[event.code]
    if (step && some() && !event.altKey) { event.preventDefault(); const by = step.map(v => v * (event.shiftKey ? 10 : 1)); nudge(by); return }
    if (/^\d$/.test(key) && some()) { event.preventDefault(); opacity(key); return }
    if (event.target.matches?.('canvas, body') && boardKey(key)) { event.preventDefault(); return }
    if (key === 'Enter' || key === 'Shift+Enter') { if (event.target.closest?.('button')) return; event.preventDefault(); enterSelection(event.shiftKey) }
    else if ((key === 'Tab' || key === 'Shift+Tab') && event.target.matches?.('canvas, body') && some()) { event.preventDefault(); select(event.shiftKey ? 'PREVIOUS' : 'NEXT') }
    else if (key === 'Escape') {
      if (cancelDrag()) return
      // The browser closes the open panel; the selection it belongs to stays.
      if (document.querySelector(':popover-open')) return
      if (pointing()) { endPoints(); return }
      if (tool !== 'move') { setTool('move'); return }
      if (some()) queue(() => ask('set_selection', { ids: [] }))
    } else if (key === 'Shift+Slash' || event.key === '?') openSearch('command')
  })
}

/** In a flowing frame the arrows change the order instead of the position. */
function nudge(by) {
  const ids = [...state.selection]
  queue(async () => {
    const node = await ask('get_node', { id: ids[0] }), parent = node.parent && node.parent !== state.page ? await ask('get_node', { id: node.parent }) : null
    const flows = parent?.layoutMode && parent.layoutMode !== 'NONE' && node.layoutPositioning !== 'ABSOLUTE'
    if (!flows) { await ask('move_node', { ids, by }); return }
    const along = parent.layoutMode === 'VERTICAL' ? by[1] : by[0]
    if (along) await ask('reorder', { ids, to: along > 0 ? 'FORWARD' : 'BACKWARD' })
  })
}
