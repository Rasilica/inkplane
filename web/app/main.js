// Puts the window together and starts the engine.
import { addFont, ask, keepSpares, onDeath, onState, restartEngine, startEngine, state } from './link.js'
import { $, attempt, bytesOf, english, h, icon, iconButton, menu, say, shownKeys, t, unpack, unzip, why } from './dom.js'
import { COMMANDS, commandItems, commandNamed, openSearch, startKeys } from './keys.js'
import { redraw, startOverlay } from './overlay.js'
import { onTool, setTool, startPointer, tool, TOOLS } from './pointer.js'
import { onEnd, pointing, reloadPoints } from './pen.js'
import { startText } from './text.js'
import { addPage, renameSelected, startLayers } from './layers.js'
import { startPanel } from './panel.js'
import { startPrototype } from './prototype.js'
import { startInspect } from './inspect.js'
import { startFind } from './find.js'
import { startAssets, showAssets } from './assets.js'
import { startClipboard } from './clipboard.js'
import { busy, file, isChanged, keepNow, onFile, startFiles } from './files.js'
import { restoreTabs, reviveTabs, startTabs } from './tabs.js'
import { hosted, joinHosted, leave, startLive } from './live.js'
import { chooseFile } from './color.js'
import { PART_TYPES } from './imports.js'
import { findSystemFonts, forgetFonts } from './type.js'
import { onView, resend, view } from './view.js'
import { startRulers } from './rulers.js'
import { startGrids } from './grids.js'
import { startBoard } from './board.js'
import { startTimeline } from './timeline.js'
import { keepEngine } from './scripts.js'
import { startChat } from './chat.js'

const MENUS = [['파일', ['파일']], ['편집', ['편집']], ['레이어', ['레이어', '정렬 순서']], ['도형', ['도형']], ['정렬', ['정렬']], ['보기', ['보기']], ['도구', ['도구']]]
const GROUPS = [['move', 'hand', 'scale'], ['frame', 'section'], ['rect', 'ellipse', 'line', 'arrow', 'polygon', 'star'], ['pen', 'pencil'], ['text'], ['sticky', 'shape', 'connector']]
const LAYER_MENU = ['복사', '붙여넣기', '복제', '지우기', null, '맨 앞으로', '앞으로', '뒤로', '맨 뒤로', null, '그룹으로 묶기', '프레임으로 감싸기', '그룹 풀기', '자동 배치 추가', null, '컴포넌트 만들기', '인스턴스 연결 끊기', '커넥터로 잇기', '마스크로 사용', '벡터로 병합', null, '모양 복사', '모양 붙여넣기', '이름 변경', '표시·숨기기', '잠그기·풀기']
const EMPTY_MENU = ['붙여넣기', '모두 선택', null, '페이지 전체 보기', '100%로 보기', null, '레이어 찾기…', '명령 찾기…']

const contextItems = () => commandItems(state.selection.length ? LAYER_MENU : EMPTY_MENU)

// ── The bar at the top ───────────────────────────────────────────────────

async function addFonts() {
  const files = await chooseFile('.ttf,.otf,.ttc,.otc,.woff,.woff2', true)
  for (const one of files) await addFont(await one.arrayBuffer())
  if (files.length) { forgetFonts(); say(t('글꼴 {0}개를 추가했습니다.', files.length)) }
}

async function systemFonts() { say(t('이 컴퓨터의 글꼴 {0}개를 목록에 추가했습니다.', await findSystemFonts())) }

async function changeLanguage() {
  await keepNow()
  const url = new URL(location)
  if (english) url.searchParams.delete('lang'); else url.searchParams.set('lang', 'en')
  location.href = url
}

const more = { 파일: () => [null, [t('글꼴 파일 추가…'), () => attempt(addFonts)], [t('이 컴퓨터의 글꼴 불러오기…'), () => attempt(systemFonts)]], 보기: () => [null, [english ? '한국어로 보기' : 'Use in English', changeLanguage]] }

function menusBar() {
  const open = (el, [name, groups]) => menu(el, [...groups.flatMap((group, i) => [...(i ? [null] : []), ...commandItems(COMMANDS.filter(c => c.group === group).map(c => c.name))]), ...(more[name]?.() ?? [])])
  $('menus').setAttribute('aria-label', t('메뉴'))
  $('menus').append(...MENUS.map(one => {
    const el = h('button', { type: 'button', 'aria-haspopup': 'menu' }, t(one[0]))
    el.onclick = () => open(el, one)
    return el
  }))
  $('logo').title = t('명령 찾기…')
  $('logo').onclick = () => openSearch('command')
}

function commandButton(name, picture, label) {
  const { action, keys } = commandNamed(name), title = t(name) + (keys ? ` (${shownKeys(keys)})` : '')
  return h(label ? 'button.wide' : 'button.icon', { type: 'button', title, 'aria-label': t(name), onclick: action }, icon(picture), label)
}

function actionsBar() {
  const undo = commandButton('실행 취소', 'undo-2'), redo = commandButton('다시 실행', 'redo-2')
  const zoom = h('button', { type: 'button', id: 'zoom', title: t('배율') }, '100%')
  zoom.onclick = () => menu(zoom, commandItems(['확대', '축소', '100%로 보기', null, '페이지 전체 보기', '선택한 레이어에 맞추기']))
  const side = (name, picture, label) => iconButton(picture, label, () => { document.body.dataset.side = document.body.dataset.side === name ? '' : name }, { className: 'icon narrow' })
  const send = h('button.primary', { type: 'button', onclick: commandNamed('내보내기…').action }, t('내보내기'))
  $('actions').append(h('span', { id: 'people', role: 'group' }), undo, redo, zoom, commandButton('프로토타입 재생', 'play'), commandButton('저장', 'save'), send, side('left', 'layers', t('레이어')), side('right', 'sliders-horizontal', t('속성')))
  const follow = () => { undo.disabled = !state.undo; redo.disabled = !state.redo }
  onState(follow)
  follow()
  onView(() => { zoom.textContent = Math.round(view.zoom * 100) + '%' })
}

function naming() {
  const title = $('title')
  title.setAttribute('aria-label', t('문서 이름'))
  onFile(() => {
    if (document.activeElement !== title) title.value = file.name
    title.readOnly = !!hosted
    document.title = (isChanged() ? '• ' : '') + file.name + ' – Inkplane'
  })
  title.onkeydown = event => { event.stopPropagation(); if (event.key === 'Enter' && !event.isComposing) title.blur(); if (event.key === 'Escape') { title.value = file.name; title.blur() } }
  title.onblur = () => { const name = title.value.trim(); if (name) file.name = name; title.value = file.name }
}

// ── Tools ────────────────────────────────────────────────────────────────

function toolbar() {
  const box = $('tools'), last = GROUPS.map(group => group[0])
  box.setAttribute('aria-label', t('그리기 도구'))
  const named = name => `${t(TOOLS[name].label)}${TOOLS[name].key ? ` (${TOOLS[name].key})` : ''}`
  const draw = () => box.replaceChildren(...GROUPS.map((group, i) => {
    if (group.includes(tool)) last[i] = tool
    const one = last[i], main = iconButton(TOOLS[one].icon, named(one), () => setTool(one), { 'aria-pressed': String(tool === one) })
    if (group.length < 2) return main
    const others = h('button.fold', { type: 'button', 'aria-label': t('{0} 도구 더 보기', t(TOOLS[one].label)), 'aria-haspopup': 'menu' }, icon('chevron-down', 11))
    others.onclick = () => menu(others, group.map(name => [t(TOOLS[name].label), () => setTool(name), TOOLS[name].key]))
    return h('span', main, others)
  }), h('hr'), iconButton('image-plus', t('이미지·다이어그램 추가'), addPicture), iconButton('search', t('명령 찾기…') + ` (${shownKeys('Mod+K')})`, () => openSearch('command')))
  onTool(draw)
  draw()
}

const addPicture = () => attempt(async () => {
  const { paste } = await import('./clipboard.js')
  const files = await chooseFile('image/png,image/jpeg,image/webp,image/gif,image/svg+xml,' + PART_TYPES, true)
  if (files.length) await paste({ files })
})

// ── Sides ────────────────────────────────────────────────────────────────

function sides() {
  const pages = { layers: $('layersTab'), assets: $('assetsTab') }, buttons = {}
  const show = name => {
    for (const [key, el] of Object.entries(pages)) { el.hidden = key !== name; buttons[key].setAttribute('aria-selected', String(key === name)) }
    showAssets(name === 'assets')
  }
  for (const [name, text] of [['layers', t('레이어')], ['assets', t('에셋')]]) $('leftTabs').append(buttons[name] = h('button', { type: 'button', role: 'tab', onclick: () => show(name) }, text))
  $('pagesTitle').append(h('h3', t('페이지')), iconButton('plus', t('새 페이지'), addPage))
  $('layersTitle').append(h('h3', t('레이어')), iconButton('search', t('레이어 찾기'), () => openSearch('layer')))
  $('noLayers').textContent = t('아래 도구에서 도형을 골라 캔버스에 그리거나 파일을 끌어다 놓으세요.')
  $('assetSearch').placeholder = t('컴포넌트, 아이콘 찾기')
  $('assetSearch').setAttribute('aria-label', t('에셋 찾기'))
  $('tabs').append(...[['design', t('디자인')], ['prototype', t('프로토타입')], ['inspect', t('검사')], ['chat', 'AI']].map(([name, text]) => h('button', { type: 'button', role: 'tab', 'data-tab': name, 'aria-selected': String(name === 'design') }, text)))
  $('left').setAttribute('aria-label', t('레이어'))
  $('right').setAttribute('aria-label', t('속성'))
  buttons.layers.setAttribute('aria-selected', 'true')
}

// ── Start ────────────────────────────────────────────────────────────────

/** After a crash the engine starts again with the last copy, so one broken step does not end the work. */
function recover() {
  let again = 0
  onDeath(reason => attempt(async () => {
    console.error(reason)
    if (++again > 3) { say(t('편집 엔진이 반복해서 멈췄습니다. 페이지를 새로고침해 주세요.'), true); return }
    if (file.live) await leave()
    await restartEngine()
    await (hosted ? joinHosted() : reviveTabs())
    say(t('편집 엔진이 멈춰서 다시 시작했습니다. 마지막 자동 저장 내용을 열었습니다.'), true)
    setTimeout(() => { again = 0 }, 60000)
  }))
}

/** Unpack something the page needs once and forget the packed text. */
function taken(el) {
  el.remove()
  return unpack(el)
}

async function start() {
  document.documentElement.lang = english ? 'en' : 'ko'
  const canvas = $('canvas')
  canvas.setAttribute('aria-label', t('편집 캔버스'))
  $('typing').setAttribute('aria-label', t('글자 입력'))
  sides()
  menusBar()
  actionsBar()
  naming()
  startTabs()
  toolbar()
  busy(t('편집 엔진을 시작하는 중…'))
  const [inter, ...others] = document.querySelectorAll('script.font')
  const packed = new Blob([bytesOf($('engine').textContent)])
  $('engine').remove()
  keepEngine(packed)
  const [source, module, font] = await Promise.all([taken($('worker')).text(), WebAssembly.compileStreaming(unzip(packed)), taken(inter).arrayBuffer()])
  await startEngine(source, module, [font])
  startOverlay(canvas)
  canvas.addEventListener('resized', resend)
  canvas.addEventListener('rename', async event => { await ask('set_selection', { ids: [event.detail] }); renameSelected() })
  startText($('typing'))
  startPointer(canvas, contextItems)
  onEnd(() => { if (tool === 'pen' || tool === 'pencil') setTool('move') })
  onState((now, before) => { if (pointing()?.id && (now.undo < before.undo || now.redo < before.redo)) reloadPoints() })
  startLayers(contextItems)
  startPanel()
  startPrototype()
  startRulers()
  startGrids()
  startBoard()
  startTimeline()
  startInspect()
  startChat()
  startFind()
  startAssets(canvas)
  startClipboard(canvas)
  startLive(canvas)
  startKeys()
  recover()
  // Whatever a menu or a key began and could not finish.
  addEventListener('unhandledrejection', ({ reason }) => { if (reason?.name !== 'AbortError') say(why(reason), true) })
  // The Korean fonts are large: the window is ready first and they follow.
  const rest = (async () => {
    for (const el of others) await addFont(await taken(el).arrayBuffer())
    keepSpares([...document.querySelectorAll('script.spare')].map(el => () => { el.remove(); return bytesOf(el.textContent) }))
    forgetFonts()
  })()
  await startFiles(hosted ? joinHosted : restoreTabs)
  busy()
  redraw()
  await attempt(() => rest)
  document.body.dataset.ready = 'yes'
}

start().catch(error => {
  console.error(error)
  busy()
  say(t('편집기를 시작하지 못했습니다: {0}', error.message), true)
})
