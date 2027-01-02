// A saved page or a local preview becomes ordinary layers. Its address never reloads it.
import { ask, state } from './link.js'
import { base64, dialog, h, t, why } from './dom.js'
import { file } from './files.js'
import { row, section } from './fields.js'
import { change } from './edits.js'
import { queue } from './pointer.js'
import { fit } from './view.js'
import { isArchive, sayLost } from './imports.js'

const MAX = 8 * 1024 * 1024
/** A web archive holds its pictures too. All files read beside a page can be as large together. */
const MAX_ALL = 4 * MAX
const MAX_FILES = 200
/** Style sheets name others, which are only known once they are read. */
const MAX_ROUNDS = 6
const tooLarge = () => Error(t('파일이 너무 큽니다. HTML은 8MB, MHTML은 32MB까지 가져올 수 있습니다.'))
const badAddress = () => Error(t('로그인 정보가 없는 HTTP 또는 HTTPS 주소를 입력해 주세요.'))

function address(text) {
  let url
  try { url = new URL(text) } catch { throw badAddress() }
  if (!['http:', 'https:'].includes(url.protocol) || url.username || url.password || text.includes('\\')) throw badAddress()
  url.hash = ''
  return url
}

/** Only pages of this computer are read by their address. */
const isLocal = url => !file.live?.hosted && url.protocol === 'http:' && ['127.0.0.1', 'localhost'].includes(url.hostname)
const request = (url, signal, headers) => fetch(url, { signal, headers, credentials: 'omit', redirect: 'error', referrerPolicy: 'no-referrer', cache: 'no-store' })

async function bytesOf(response) {
  if (Number(response.headers.get('Content-Length')) > MAX) throw tooLarge()
  const reader = response.body.getReader(), parts = []
  let size = 0
  try {
    for (;;) {
      const { done, value } = await reader.read()
      if (done) return new Uint8Array(await new Blob(parts).arrayBuffer())
      size += value.length
      if (size > MAX) { await reader.cancel(); throw tooLarge() }
      parts.push(value)
    }
  } finally { reader.releaseLock() }
}

async function source(url, saved, signal) {
  if (saved) {
    if (saved.size > (isArchive(saved.name) ? MAX_ALL : MAX)) throw tooLarge()
    return saved.text()
  }
  if (!isLocal(url)) throw Error(t('이 주소의 페이지를 파일로 저장한 뒤 선택해 주세요.'))
  const response = await request(url, signal)
  if (!response.ok || !response.body || !/^text\/html(?:\s*;|$)/i.test(response.headers.get('Content-Type') ?? '')) {
    throw Error(t('이 주소에서 HTML 페이지를 읽을 수 없습니다.'))
  }
  return new TextDecoder().decode(await bytesOf(response))
}

/** One file that a page names. What cannot be read is left out, and the import says so. */
async function companion(url, signal) {
  try {
    // Development servers give a script for a sheet that is not asked for as one.
    const response = await request(url, signal, { Accept: 'text/css,image/*,*/*;q=0.1' })
    if (!response.ok || !response.body) return null
    return { url, type: response.headers.get('Content-Type') ?? '', data: base64(await bytesOf(response)) }
  } catch (error) {
    if (signal.aborted) throw error
    return null
  }
}

/** The style sheets and pictures of a page that are on this computer as well. */
async function companions(page, signal) {
  const asked = new Set()
  let files = [], room = MAX_ALL
  for (let round = 0; round < MAX_ROUNDS; round++) {
    const missing = (await ask('find_web_files', { ...page, files })).files
    const next = missing.filter(url => !asked.has(url) && isLocal(new URL(url))).slice(0, MAX_FILES - asked.size)
    if (!next.length) break
    next.forEach(url => asked.add(url))
    for (const found of await Promise.all(next.map(url => companion(url, signal)))) {
      if (!found || found.data.length > room) continue
      room -= found.data.length
      files = [...files, found]
    }
  }
  return files
}

const pixels = (label, value, max) => h('input', { 'aria-label': label, type: 'number', value, min: 240, max, step: 1 })
const sized = (label, field) => h('label.field', h('span.mark', label), field)

/** Stay in this document and select the frame as one undoable addition. */
export function openWebPage() {
  const target = file.id, current = state.page
  const url = h('input', { type: 'url', 'aria-label': t('웹 주소'), placeholder: 'https://example.com', autocomplete: 'off', spellcheck: false })
  const saved = h('input', { type: 'file', 'aria-label': t('HTML 파일'), accept: '.html,.htm,.mhtml,.mht,text/html' })
  const width = pixels(t('너비'), 1440, 7680), height = pixels(t('높이'), 900, 4320)
  const preset = h('select', { 'aria-label': t('화면 크기') },
    ['1440x900', '768x1024', '390x844'].map(value => h('option', { value }, value.replace('x', ' × '))),
    h('option', { value: 'custom' }, t('직접 입력')))
  preset.onchange = () => { if (preset.value !== 'custom') [width.value, height.value] = preset.value.split('x') }
  width.oninput = height.oninput = () => { preset.value = 'custom' }
  const note = h('p.hint.warn', { role: 'status' })
  const go = h('button.primary', { type: 'button', onclick: start }, t('가져오기'))
  const explanation = file.live?.hosted ? t('저장한 파일을 선택하세요. HTML 파일은 웹 주소도 함께 입력해야 합니다.') : t('저장한 파일을 선택하세요. 로컬 개발 서버는 주소만 입력해도 스타일시트와 이미지까지 함께 가져옵니다.')
  const box = dialog(t('웹 페이지 가져오기'), h('div.web-source',
    h('label', t('웹 주소'), h('span.field.text', url)),
    h('label', t('HTML 파일'), saved),
    h('p.hint', explanation),
    h('p.hint', t('Chrome과 Edge에서 페이지를 ‘웹페이지, 단일 파일’(.mhtml)로 저장하면 스타일과 이미지, 스크립트가 만든 내용도 가져올 수 있습니다.')),
    h('div', h('span', t('화면 크기')), row(h('span.field.choice', preset), sized(t('너비'), width), sized(t('높이'), height))),
    h('p.hint', t('주소와 화면 크기가 문서에 남습니다. 주소의 검색 매개변수와 # 뒷부분은 저장하지 않습니다.')),
    note, go))
  let loading
  box.addEventListener('close', () => loading?.abort())
  url.focus()

  async function start() {
    if (loading) return
    const controller = new AbortController()
    loading = controller
    const timer = setTimeout(() => controller.abort(), 15000)
    const fields = [url, saved, preset, width, height, go]
    for (const el of fields) el.disabled = true
    note.textContent = t('페이지를 읽고 있습니다…')
    try {
      const picked = saved.files?.[0], typed = url.value.trim()
      // An archive knows where it is from.
      const at = typed || !isArchive(picked?.name) ? address(typed) : null
      const w = Number(width.value), h = Number(height.value)
      if (!Number.isInteger(w) || !Number.isInteger(h) || w < 240 || w > 7680 || h < 240 || h > 4320) {
        throw Error(t('너비는 240~7680, 높이는 240~4320 사이의 정수로 입력해 주세요.'))
      }
      const html = await source(at, picked, controller.signal)
      // The search matters to none of the files, and is not kept.
      if (at) at.search = ''
      const page = { html, url: at?.href, width: w, height: h }
      const files = at && isLocal(at) ? await companions(page, controller.signal) : []
      await queue(async () => {
        if (!box.open || controller.signal.aborted) return
        if (file.id !== target || state.page !== current) { note.textContent = t('문서가 바뀌었습니다. 창을 닫고 다시 시도해 주세요.'); return }
        try {
          const out = await ask('import_web_page', { ...page, files })
          box.close()
          await ask('set_selection', { ids: [out.id] })
          if (state.box) fit(state.box)
          sayLost(out.skipped)
        } catch (error) { note.textContent = why(error) }
      })
    } catch (error) {
      note.textContent = error instanceof TypeError ? t('페이지를 읽지 못했습니다. 저장한 파일을 선택해 주세요.') : error.message
    } finally {
      clearTimeout(timer)
      if (box.open && controller.signal.aborted) note.textContent = t('응답 시간이 초과되었습니다. 다시 시도해 주세요.')
      controller.abort()
      loading = null
      for (const el of fields) el.disabled = false
    }
  }
}

export function webSection(node) {
  const source = node.webPage
  if (typeof source?.url !== 'string' || !Number.isInteger(source.viewport?.width) || !Number.isInteger(source.viewport.height)) return null
  return section(t('웹 페이지'), null,
    h('p.web-address', source.url), h('p.hint', t('가져온 화면 크기 {0} × {1}', source.viewport.width, source.viewport.height)),
    h('button.wide', { type: 'button', onclick: () => change({ webPage: null }, [node.id]) }, t('출처 지우기')))
}
