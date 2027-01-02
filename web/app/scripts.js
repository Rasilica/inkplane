// Scripts written for Figma's plugin API. One runs beside the window, in a page without an origin,
// on a copy of the document. Only what it changed comes back, as one step.
import { ask, fontsFor, state } from './link.js'
import { $, attempt, dialog, h, iconButton, menu, say, t, unpack, unzip, why } from './dom.js'
import { chooseFile } from './color.js'
import { queue } from './pointer.js'
import { fit, setView, view } from './view.js'

const KEY = 'inkplane.scripts', MOST = 100, LONGEST = 500_000

let engine = null
/** Keep the packed engine, which a script gets its own of. */
export const keepEngine = packed => { engine = packed }

// ── Running ──────────────────────────────────────────────────────────────

/** What a script starts with. */
async function startOf(code) {
  const fonts = await fontsFor(code), lent = await ask('script_lend'), { zoom, width, height } = view
  return {
    code, fonts, lent, document: await (await ask('save')).arrayBuffer(), engine: await unzip(engine).arrayBuffer(), page: state.page, selection: [...state.selection],
    view: { x: view.x + width / zoom / 2, y: view.y + height / zoom / 2, zoom, width, height },
  }
}

/** Show what the script left in sight. */
async function settle({ page, selection, shows, view: next }) {
  if (page !== state.page) await ask('set_page', { id: page })
  await ask('set_selection', { ids: selection })
  const boxes = (await Promise.all((shows ?? []).map(id => ask('placed', { id })))).map(one => one.box)
  if (boxes.length) {
    const [x, y] = [0, 1].map(at => Math.min(...boxes.map(box => box[at]))), [right, bottom] = [0, 1].map(at => Math.max(...boxes.map(box => box[at] + box[at + 2])))
    fit([x, y, right - x, bottom - y])
  } else if (next) setView({ x: next.x - view.width / next.zoom / 2, y: next.y - view.height / next.zoom / 2, zoom: next.zoom })
}

/**
 * Run a script. `hear(level, text)` gets what it writes. Gives `{ value, message, changed }`, or
 * throws what was wrong; then the document is as it was. `signal` stops it.
 */
export async function runScript(code, { label = 'script', hear = () => {}, signal } = {}) {
  const [start, { runtime, frame }] = await Promise.all([startOf(code), unpack($('sandbox')).json()])
  const page = h('iframe', { hidden: true, sandbox: 'allow-scripts', srcdoc: frame, title: t('스크립트') }), over = new AbortController()
  try {
    const out = await new Promise((resolve, reject) => {
      const stop = () => reject(Error(t('스크립트를 멈췄습니다.')))
      if (signal?.aborted) { stop(); return }
      signal?.addEventListener('abort', stop, { signal: over.signal })
      addEventListener('message', ({ source, data }) => {
        if (source !== page.contentWindow) return
        if (data.type === 'ready') source.postMessage({ runtime, start }, '*', [start.engine, start.document])
        else if (data.type === 'say') hear(String(data.level), String(data.text))
        else if (data.type === 'failed') reject(Error((data.line ? `line ${data.line}: ` : '') + data.message))
        else if (data.type === 'done') resolve(data)
      }, { signal: over.signal })
      document.body.append(page)
    })
    const { changed } = await ask('script_take', { label, changes: out.changes })
    await attempt(() => settle(out))
    return { value: out.value, message: out.message, changed }
  } finally { over.abort(); page.remove() }
}

// ── Scripts that are kept ────────────────────────────────────────────────

const isScript = one => typeof one?.name === 'string' && typeof one.code === 'string'
let kept = null
/** The text written last, and scripts kept by name. */
function shelf() {
  if (kept) return kept
  let found = {}
  try { found = JSON.parse(localStorage.getItem(KEY) ?? '{}') ?? {} } catch (error) { console.warn(error) }
  kept = { draft: isScript(found.draft) ? found.draft : { name: '', code: '' }, list: Array.isArray(found.list) ? found.list.filter(isScript).slice(0, MOST) : [] }
  return kept
}
function keep(next) {
  kept = { ...shelf(), ...next }
  try { localStorage.setItem(KEY, JSON.stringify(kept)) } catch (error) { console.warn(error); say(t('브라우저에 저장할 수 없어 이 창에서만 유지됩니다.'), true) }
}

// ── The window for them ──────────────────────────────────────────────────

const SAMPLE = `const card = figma.createAutoLayout('VERTICAL')
card.name = 'Card'
const title = figma.createText()
await figma.loadFontAsync(title.fontName)
title.characters = 'Hello'
card.appendChild(title)
figma.currentPage.selection = [card]
return card`

export function openScripts() {
  const { draft } = shelf()
  const name = h('input', { value: draft.name, maxLength: 60, placeholder: t('이름'), 'aria-label': t('스크립트 이름') })
  const input = h('textarea.code', { rows: 16, value: draft.code, spellcheck: false, placeholder: SAMPLE, 'aria-label': t('스크립트 코드') })
  const output = h('pre.console', { role: 'log', tabIndex: 0, hidden: true, 'aria-label': t('출력') })
  const go = h('button.primary', { type: 'button', onclick: () => running ? running.abort() : start() }, t('실행'))
  const drop = iconButton('trash-2', t('보관한 스크립트 지우기'), () => { keep({ list: shelf().list.filter(one => one.name !== name.value.trim()) }); follow() })
  let running = null

  const follow = () => { drop.disabled = !shelf().list.some(one => one.name === name.value.trim()) }
  const note = () => { keep({ draft: { name: name.value, code: input.value } }); follow() }
  const load = one => { name.value = one.name; input.value = one.code; note(); input.focus() }
  const store = () => {
    const own = { name: name.value.trim(), code: input.value }, others = shelf().list.filter(one => one.name !== own.name)
    if (!own.name) { say(t('스크립트 이름을 적어 주세요.')); name.focus(); return }
    if (others.length >= MOST) { say(t('스크립트는 {0}개까지 보관할 수 있습니다.', MOST), true); return }
    keep({ list: [...others, own].toSorted((a, b) => a.name.localeCompare(b.name)) })
    follow()
    say(t('‘{0}’ 스크립트를 이 브라우저에 보관했습니다.', own.name))
  }
  const openFile = () => attempt(async () => {
    const file = await chooseFile('.js,.mjs,.txt')
    if (!file) return
    if (file.size > LONGEST) throw Error(t('스크립트 파일이 너무 큽니다.'))
    load({ name: file.name.replace(/\.\w+$/, '').slice(0, 60), code: await file.text() })
  })
  const write = (level, text) => {
    output.hidden = false
    output.append(h('span.' + (['warn', 'error', 'notify', 'done'].includes(level) ? level : 'log'), text + '\n'))
    output.scrollTop = output.scrollHeight
  }

  async function start() {
    if (!input.value.trim()) { input.focus(); return }
    output.replaceChildren()
    running = new AbortController()
    go.textContent = t('멈추기')
    const { signal } = running
    await queue(() => {})
    try {
      const { value, message, changed } = await runScript(input.value, { label: name.value.trim() || 'script', hear: (level, text) => write(level, level === 'warn' ? why(Error(text)) : text), signal })
      if (value !== undefined) write('log', value)
      if (message) write('log', message)
      write('done', changed ? t('레이어와 스타일 {0}개를 바꿨습니다. 실행 취소로 한 번에 되돌릴 수 있습니다.', changed) : t('문서를 바꾸지 않고 끝났습니다.'))
    } catch (error) { write('error', why(error)) }
    running = null
    go.textContent = t('실행')
  }

  const box = dialog(t('스크립트 실행'),
    h('div.script', h('div.row', name, h('button', { type: 'button', onclick: store }, t('보관')), drop,
      h('button', { type: 'button', 'aria-haspopup': 'menu', onclick: event => menu(event.currentTarget, [...shelf().list.map(one => [one.name, () => load(one)]), ...shelf().list.length ? [null] : [], [t('파일 열기…'), openFile]]) }, t('불러오기'))),
    input, output, h('div.row', h('p.hint', t('Figma 플러그인 API로 작성한 코드를 문서의 사본에서 실행합니다. 네트워크에는 연결할 수 없고, 실패하면 문서를 바꾸지 않습니다.')), go)))
  box.classList.add('large')
  for (const el of [name, input]) el.addEventListener('input', note)
  input.addEventListener('keydown', event => { event.stopPropagation(); if (event.key === 'Enter' && (event.metaKey || event.ctrlKey) && !running) start() })
  box.addEventListener('close', () => running?.abort())
  follow()
  input.focus()
}
