// Opening, saving and keeping copies of the document in the browser.
import { ask, onState, state } from './link.js'
import { $, attempt, dialog, h, icon, iconButton, say, t, unsay } from './dom.js'
import { chooseFile, forgetImages } from './color.js'
import { isAnimation, isPart, isWhole, lostText, PART_TYPES } from './imports.js'
import { forgetFonts } from './type.js'
import { refreshLabels } from './overlay.js'
import { followPaper } from './page.js'
import { addPage, fitPage } from './layers.js'
import { resend, setView } from './view.js'
import { copyExists, keepCopy, LARGE, latestCopy, listCopies, openCopy, ownBase, removeCopy } from './copies.js'
import { elsewhere, showTab, tabOf } from './tabs.js'

/** The open document: its name, where it came from, what is saved and how it is shared. */
export const file = { name: '', isNew: false, handle: null, original: null, written: null, saved: 0, kept: 0, copyKey: null, id: '', base: null, live: null }
let generation = 0, saving = false
const listeners = new Set()
export const onFile = f => listeners.add(f)
export const tell = () => { for (const f of listeners) f(file) }

export const isSaving = () => saving
export const isKept = () => state.version === file.kept
export const isChanged = () => file.live?.hosted ? !file.live.isSaved : state.version !== file.saved

export function download(blob, name) {
  const a = h('a', { href: URL.createObjectURL(blob), download: name })
  a.click()
  setTimeout(() => URL.revokeObjectURL(a.href), 60000)
}

const newId = () => crypto.randomUUID()
export const bare = name => name.replace(/\.(inkplane\.json|library\.json|drawio\.svg|drawio\.png|inkplane|fig|jam|deck|json|svg|sketch|pen|pix|lottie|drawio|dio|mmd|mermaid|html?|mht(ml)?)$/i, '')

/** Another document is there now. It is seen from `place`, or as a whole. */
export async function settled(name, more = {}, place = null) {
  forgetImages()
  forgetFonts()
  generation++
  Object.assign(file, { name, handle: null, original: null, written: null, id: newId(), base: null, owned: null, copyKey: null, isNew: false, ...more })
  const now = await ask('state')
  file.saved = more.changed ? -1 : now.version
  // What was made from a file of another program has no copy yet.
  file.kept = more.changed && !more.id ? -1 : now.version
  clearTimeout(timer)
  $('kept').textContent = ''
  $('kept').title = ''
  delete $('kept').dataset.state
  Object.assign(state, now)
  await followPaper()
  await refreshLabels()
  if (place) setView(place); else await fitPage()
  resend()
  tell()
}

async function blank() {
  await disconnect()
  await ask('blank')
  await settled(t('제목 없는 디자인'), { isNew: true })
  setView({ x: -80, y: -80, zoom: 1 })
}

export const newDocument = () => elsewhere(blank)

/** Put an empty document in the place of this one. */
export async function blankDocument() { if (await mayLeave()) await blank() }

/** Ask before replacing a document. A failed open must leave the room connected. */
export async function mayReplace() {
  const live = file.live
  if (live && !confirm(t('함께 편집하는 문서에서 나갈까요?'))) return false
  if (isChanged()) {
    const opened = generation, { version } = state
    const saved = await keepNow()
    const key = file.copyKey
    const hasCopy = live?.hosted ? saved : isKept() && key && await copyExists(key).catch(error => { console.error(error); return false })
    if (opened !== generation || live !== file.live || version !== state.version || key !== file.copyKey) return false
    if (!hasCopy && !live?.hosted) clearCopyNotice(key)
    const message = hasCopy ? t('저장하지 않은 변경이 있습니다. 이 브라우저에 복사본을 남기고 계속할까요?') : t('저장하지 않은 변경이 있고, 이 브라우저에 복사본도 남기지 못했습니다. 변경을 버리고 계속할까요?')
    if (isChanged() && !confirm(message)) return false
  }
  return file.live === live
}

export async function leaveRoom() {
  if (!file.live) return true
  if (!confirm(t('함께 편집하는 문서에서 나갈까요?'))) return false
  await disconnect()
  return true
}

async function disconnect() {
  if (file.live) await (await import('./live.js')).leave()
}

export async function mayLeave() {
  if (!await mayReplace()) return false
  await disconnect()
  return true
}

async function opened(name, more) {
  await disconnect()
  await settled(name, more)
}

const TYPES = [{ description: 'Inkplane, Figma', accept: { 'application/zip': ['.inkplane', '.fig', '.jam', '.deck'], 'application/json': ['.json'], 'image/svg+xml': ['.svg'] } }, { description: 'Sketch, Pencil, Pixso, Lottie, draw.io, Mermaid, HTML, Markdown', accept: { 'application/octet-stream': ['.sketch', '.pen', '.pix', '.lottie', '.drawio', '.dio', '.mmd', '.mermaid'], 'text/html': ['.html', '.htm'], 'multipart/related': ['.mhtml', '.mht'], 'text/markdown': ['.md', '.markdown'] } }]

export async function openDocument() {
  if (globalThis.showOpenFilePicker) {
    const [handle] = await showOpenFilePicker({ types: TYPES, excludeAcceptAllOption: false }).catch(error => { if (error.name === 'AbortError') return []; throw error })
    if (handle) await openAside(await handle.getFile(), handle)
    return
  }
  const chosen = await chooseFile('.inkplane,.fig,.jam,.deck,.json,.svg,.sketch,.pen,.pix,' + PART_TYPES)
  if (chosen) await openAside(chosen)
}

export const openAside = (source, handle) => elsewhere(() => openFile(source, handle))

/** A file on disk can change while it is open; this does not. */
const inMemory = async file => new File([await file.arrayBuffer()], file.name, { lastModified: file.lastModified })

/** Which fonts of the document this computer does not have, in words. */
async function missingFonts() {
  const { used } = await ask('get_fonts'), missing = new Set(used.filter(f => f.missing).map(f => f.family))
  return missing.size ? t('편집기에 없는 글꼴이 있습니다: {0}. 파일 메뉴에서 불러올 수 있습니다.', [...missing].slice(0, 4).join(', ')) : ''
}

export async function openFile(source, handle = null) {
  unsay()
  busy(t('{0} 여는 중…', source.name))
  try {
    if (isWhole(source.name) || isPart(source.name) || await isAnimation(source)) {
      const lost = await ask('open_drawing', { from: source, name: bare(source.name) })
      await opened(bare(source.name), { changed: true, original: handle })
      const words = [lostText(lost), await missingFonts()].filter(Boolean)
      if (words.length) say(words.join(' · '), true)
      return
    }
    if (/\.svg$/i.test(source.name)) {
      await ask('open_svg', { from: source, name: bare(source.name) })
      await opened(bare(source.name), { changed: true, original: handle })
      return
    }
    const head = new Uint8Array(await source.slice(0, 64).arrayBuffer())
    if (head.find(b => b > 32) === 0x7b) {
      await ask('open_design', { document: await source.text() })
      await opened(bare(source.name), { changed: true, original: handle })
      say(t('이전 형식의 문서를 새 형식으로 변환했습니다. 저장하면 새 파일로 저장됩니다.'))
      return
    }
    const base = source.size > LARGE ? source : await inMemory(source)
    await ask('open', { from: base })
    // A Figma file is never written over; saving asks for a new name.
    const native = /\.inkplane$/i.test(source.name)
    await opened(bare(source.name), { handle: native ? handle : null, original: native ? null : handle, written: stamp(source), base })
    const missing = await missingFonts()
    if (missing) say(missing)
  } finally { busy() }
}

export function busy(text) {
  $('busy').hidden = !text
  if (text) $('busy').lastChild.textContent = text
}

/** The document as a file, with a small picture for file lists. */
export async function pack() {
  const { pages } = await ask('get_document')
  let thumbnail
  try { thumbnail = await ask('export', { args: { id: pages[0].id, format: 'PNG', maxSize: 400, background: '#FFFFFF' } }) } catch { /* an empty page has no picture */ }
  return ask('save', { thumbnail })
}

const stamp = file => file.lastModified + ':' + file.size
const same = (to, other) => other && (to === other || to.isSameEntry?.(other))

async function diskStamp(handle) {
  try { return stamp(await handle.getFile()) }
  catch (cause) { throw Error(t('파일 상태를 확인하지 못했습니다. 다른 이름으로 저장해 주세요.'), { cause }) }
}

async function writeDocument(handle, blob, before, opened) {
  // The file written over may be the one the engine still reads from.
  await ownBase(file).catch(async error => { console.warn(error); await ask('own', { from: await inMemory(file.base) }) })
  if (opened !== generation) return
  const out = await handle.createWritable()
  try {
    await out.write(blob)
    if (await diskStamp(handle) !== before) throw Error(t('저장 중에 파일이 바뀌어 덮어쓰지 않았습니다. 다른 이름으로 저장해 주세요.'))
    if (opened !== generation) { await out.abort(); return }
    await out.close()
  } catch (error) { await out.abort().catch(() => {}); throw error }
  const written = await diskStamp(handle)
  if (opened === generation) Object.assign(file, { handle, name: bare(handle.name), written })
}

export async function saveDocument(again = false) {
  if (file.live?.saves && !again) {
    const { isOnline, saveFailed, copyFailed } = file.live.now
    if (isOnline && !saveFailed && !copyFailed) { say(t('변경 사항은 자동으로 저장됩니다.')); return }
    again = true
  }
  if (saving) { say(t('저장하는 중…')); return }
  saving = true
  const opened = generation
  busy(t('저장하는 중…'))
  try {
    const { version } = state
    let handle = again ? null : file.handle
    if (!handle && globalThis.showSaveFilePicker) {
      handle = await showSaveFilePicker({ suggestedName: file.name + '.inkplane', types: [{ description: 'Inkplane', accept: { 'application/zip': ['.inkplane'] } }, { description: 'Figma', accept: { 'application/zip': ['.fig'] } }] }).catch(error => { if (error.name === 'AbortError') return null; throw error })
      if (!handle) return
    }
    // The browser asks for this only soon after a click, and a large document takes a while.
    let before
    if (handle) {
      const permission = await handle.requestPermission?.({ mode: 'readwrite' })
      if (opened !== generation) return
      if (permission && permission !== 'granted') throw Error(t('파일을 쓸 권한이 없습니다. 다른 이름으로 저장해 주세요.'))
      if (await same(handle, file.original)) throw Error(t('가져온 원본은 덮어쓸 수 없습니다. 다른 이름으로 저장해 주세요.'))
      before = await diskStamp(handle)
      if (await same(handle, file.handle) && before !== file.written && !confirm(t('이 문서를 연 뒤에 다른 곳에서 파일을 바꿨습니다. 그 내용을 이 문서로 덮어쓸까요?'))) return
    }
    if (opened !== generation) return
    const blob = await pack()
    if (opened !== generation) return
    if (handle) await writeDocument(handle, blob, before, opened)
    else download(blob, file.name + '.inkplane')
    if (opened !== generation) return
    file.saved = version
    tell()
    say(t('저장했습니다.'))
  } finally { saving = false; busy() }
}

// ── Copies in the browser ────────────────────────────────────────────────

let timer, keeping = null

/** Keep a copy a moment after the last change. */
export async function keepNow() {
  clearTimeout(timer)
  const opened = generation
  while (keeping) await keeping
  if (opened !== generation) return
  if (file.live?.hosted) return file.live.keep()
  if (state.version === file.kept) return
  const { version } = state
  keeping = keepCopy(file, version).then(key => {
    if (opened !== generation) return
    file.kept = version
    file.copyKey = key
    if (!isKept()) return
    $('kept').textContent = t('자동 저장됨')
    $('kept').dataset.state = 'done'
    $('kept').title = ''
  }, error => {
    console.error(error)
    if (opened !== generation || version !== state.version) return
    $('kept').textContent = t('자동 저장 실패')
    $('kept').dataset.state = 'failed'
    $('kept').title = error.message
  }).finally(() => { keeping = null })
  await keeping
}

function clearCopyNotice(key) {
  if (key !== file.copyKey || $('kept').dataset.state !== 'done') return
  $('kept').textContent = isChanged() ? t('변경됨') : ''
  delete $('kept').dataset.state
}

export async function openRecent() {
  const copies = await listCopies(), rows = h('div')
  const box = dialog(t('이 브라우저에 남은 복사본'), rows)
  const draw = list => rows.replaceChildren(...(list.length ? list.map(copy => h('div.item', h('button.wide', { type: 'button', onclick: () => { box.close(); attempt(() => openKept(copy)) } }, icon('file-clock', 15), h('span.name', copy.name), h('small', new Date(copy.at).toLocaleString() + ' · ' + Math.max(1, Math.round(copy.size / 1024)).toLocaleString() + ' KB')),
    iconButton('trash-2', t('지우기'), async () => { await removeCopy(copy.key); clearCopyNotice(copy.key); draw(await listCopies()) }))) : [h('p.empty', t('아직 남은 복사본이 없습니다.'))]))
  draw(copies)
}

/** Open a copy in the tab of its document, if there is one. */
async function openKept(copy) {
  const tab = tabOf(copy.id)
  if (!tab) return elsewhere(() => restore(copy))
  await showTab(tab)
  if (tabOf(copy.id) === tab && await mayReplace()) await restore(copy)
}

export async function restore(copy) {
  busy(t('{0} 여는 중…', copy.name))
  try {
    const source = await openCopy(copy)
    await ask('open', { from: source.base ?? source.blob, over: source.base ? source.blob : undefined })
    await opened(copy.name, { id: copy.id, changed: true, base: source.base ?? null, copyKey: copy.key })
  } finally { busy() }
}

/** Follow changes and open the first document with `first`. */
export async function startFiles(first = restoreLast) {
  onState((now, before) => {
    if (now.version !== before.version) {
      tell()
      if (now.version !== file.kept && !file.live?.hosted) {
        $('kept').textContent = t('변경됨')
        $('kept').dataset.state = 'waiting'
        $('kept').title = ''
        clearTimeout(timer)
        timer = setTimeout(keepNow, 2500)
      }
    }
    if (now.page !== before.page || now.version !== before.version) followPaper()
  })
  addEventListener('beforeunload', event => { if (isChanged()) event.preventDefault() })
  document.addEventListener('visibilitychange', () => { if (document.hidden && isChanged()) keepNow() })
  await first()
}

/** Open the newest copy in the browser, or start an empty document. */
export async function restoreLast() {
  const last = await latestCopy().catch(error => { console.error(error); return null })
  if (last) { try { await restore(last); return } catch (error) { console.error(error); say(t('마지막 복사본을 열지 못했습니다. 파일 메뉴에서 다른 복사본을 고를 수 있습니다.'), true) } }
  await blank()
}

export { addPage }
