// Several documents in one window. The engine keeps those out of sight with their history.
import { ask } from './link.js'
import { $, attempt, h, iconButton, menu, say, t } from './dom.js'
import { blankDocument, file, isChanged, isKept, isSaving, keepNow, leaveRoom, mayReplace, onFile, restore, restoreLast, settled } from './files.js'
import { latestCopy } from './copies.js'
import { cancelDrag, queue } from './pointer.js'
import { endPoints } from './pen.js'
import { endText } from './text.js'
import { view } from './view.js'

const MOST = 10, LIST = 'inkplane.tabs'

/** A tab out of sight holds `file` and `view` as they were, and `isLost` when the engine no longer has it. */
let tabs = [{ key: 0 }], active = tabs[0], count = 0, turning = false

const nameOf = tab => tab === active ? file.name : tab.file.name
export const isSeveral = () => tabs.length > 1

/** Put the document in sight away. It gets a copy in the browser like one that stays open. */
async function turnTo(tab) {
  cancelDrag()
  await endText()
  endPoints()
  await queue(() => {})
  await keepNow()
  Object.assign(active, { file: { ...file }, view: { x: view.x, y: view.y, zoom: view.zoom }, changed: isChanged(), kept: isKept() })
  await ask('switch_tab', { from: active.key, to: tab.key })
  active = tab
}

async function once(work) {
  if (isSaving()) say(t('저장하는 중…'))
  if (turning || isSaving()) return
  turning = true
  try { return await work() } finally { turning = false; draw() }
}

/** Open the copy of a document the engine lost, or the file it came from. */
async function revive({ file: was }) {
  const copy = await latestCopy(was.id)
  if (copy) return restore(copy)
  if (!was.base) throw Error(t('“{0}” 문서의 복사본이 없어서 다시 열 수 없습니다.', was.name))
  await ask('open', { from: was.base })
  await settled(was.name, was)
}

/** Show what a tab holds after the engine turned to it. */
async function come(tab) {
  if (tab.isLost) { tab.isLost = false; await revive(tab) } else await settled(tab.file.name, { ...tab.file, changed: tab.changed }, tab.view)
  if (!tab.kept) file.kept = -1
  tab.file = null
}

export const showTab = tab => once(async () => {
  if (tab === active || !await leaveRoom()) return
  await turnTo(tab)
  await attempt(() => come(tab))
})

/**
 * Open a document in a tab of its own, or in this one while nothing is in it. A shared document
 * is left first, as only the one in sight hears of the others.
 */
export const elsewhere = work => once(async () => {
  if (file.live || (file.isNew && !isChanged())) return await mayReplace() && work()
  if (tabs.length >= MOST) throw Error(t('탭은 {0}개까지 열 수 있습니다. 다른 탭을 닫아 주세요.', MOST))
  const before = active, tab = { key: ++count }
  await turnTo(tab)
  tabs = tabs.toSpliced(tabs.indexOf(before) + 1, 0, tab)
  try { await work() } catch (error) {
    active = before
    tabs = tabs.filter(one => one !== tab)
    await ask('switch_tab', { from: tab.key, to: before.key })
    await ask('close_tab', { key: tab.key })
    await come(before)
    throw error
  }
})

function drop(tab) {
  tabs = tabs.filter(one => one !== tab)
  return ask('close_tab', { key: tab.key })
}

/** Close a tab. What was not saved is asked for with the document in sight. */
export async function closeTab(tab = active) {
  if (tab !== active && !tab.changed) return once(() => drop(tab))
  if (tab !== active) await showTab(tab)
  if (tab !== active) return
  if (tabs.length === 1) return blankDocument()
  return once(async () => {
    if (!await mayReplace() || !await leaveRoom()) return
    const at = tabs.indexOf(tab), next = tabs[at + 1] ?? tabs[at - 1]
    await turnTo(next)
    await drop(tab)
    await attempt(() => come(next))
  })
}

export const nextTab = by => showTab(tabs.at((tabs.indexOf(active) + by) % tabs.length))
const idOf = tab => tab === active ? file.id : tab.file.id
/** The tab of a document, by the id of its copies. */
export const tabOf = id => tabs.find(tab => idOf(tab) === id)

// ── After a reload or a crash ────────────────────────────────────────────

const remember = () => { try { sessionStorage.setItem(LIST, JSON.stringify({ list: tabs.map(tab => ({ id: idOf(tab), name: nameOf(tab) })), at: tabs.indexOf(active) })) } catch { /* the copies are still listed in the file menu */ } }

/** Open the documents of this window as far as the browser kept them. */
export async function restoreTabs() {
  let kept = null
  try { kept = JSON.parse(sessionStorage.getItem(LIST)) } catch { /* nothing to go by */ }
  const all = await Promise.all((kept?.list ?? []).map(async (one, i) => await latestCopy(one.id).catch(() => null) && { key: ++count, file: { ...file, ...one }, view: null, changed: true, kept: true, isLost: true, isActive: i === kept.at }))
  const found = all.filter(Boolean)
  if (!found.length) return restoreLast()
  const mine = found.find(tab => tab.isActive) ?? found[0]
  Object.assign(active, mine)
  tabs = found.map(tab => tab === mine ? active : tab)
  await ask('blank')
  await come(active).catch(restoreLast)
  draw()
}

/** Show the document again after the engine started anew. */
export async function reviveTabs() {
  for (const tab of tabs) tab.isLost = tab !== active
  const was = active.file ?? file
  if (await latestCopy(was.id)) await revive({ file: was }); else await restoreLast()
}

// ── The bar ──────────────────────────────────────────────────────────────

let drawn = ''
function draw() {
  const list = tabs.map(tab => [idOf(tab), nameOf(tab), tab === active ? isChanged() : !!tab.changed, tab === active, tab.key]), now = JSON.stringify(list)
  if (now === drawn) return
  drawn = now
  remember()
  const bar = $('docs')
  bar.hidden = tabs.length < 2
  bar.replaceChildren(...tabs.map((tab, i) => h('div.doc', { onauxclick: event => { if (event.button === 1) closeTab(tab) } },
    h('button', { type: 'button', title: list[i][1], 'aria-current': tab === active ? 'page' : null, onclick: () => showTab(tab), oncontextmenu: event => { event.preventDefault(); menu([event.clientX, event.clientY], choices(tab)) } }, list[i][2] && h('i', { title: t('저장하지 않은 변경 있음') }), h('span', list[i][1])),
    iconButton('x', t('{0} 탭 닫기', list[i][1]), () => closeTab(tab)))))
  bar.querySelector('[aria-current]')?.scrollIntoView?.({ block: 'nearest', inline: 'nearest' })
}

const choices = tab => [[t('탭 닫기'), () => closeTab(tab)], [t('다른 탭 모두 닫기'), async () => { for (const other of tabs.filter(one => one !== tab)) await closeTab(other) }, '', tabs.length < 2]]

export function startTabs() {
  $('docs').setAttribute('aria-label', t('열린 문서'))
  onFile(draw)
  addEventListener('beforeunload', event => { if (tabs.some(tab => tab !== active && tab.changed)) event.preventDefault() })
}
