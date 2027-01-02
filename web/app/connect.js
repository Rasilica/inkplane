// The window for the service whose model works in the document. Nothing is connected before.
import { dialog, h, say, t, why } from './dom.js'
import { keepNow } from './files.js'
import { HELPERS, MODELS, canHelp, helpers, isHelper, openGuide, openLogin } from './helpers.js'
import { modelsOf } from './models.js'
import { isOpen, isSecretKept, keepService, secretOf, service } from './services.js'

const KEY = 'ai', AGAIN = 'inkplane.connect'
const OPENAI = 'https://api.openai.com/v1'
const gpt = name => /^gpt-[a-z0-9._-]+$/i.test(name)
const allowed = now => now?.way === 'codex' ? !now.model || gpt(now.model)
  : now?.way === 'completions' && now.url === OPENAI && (!now.model || gpt(now.model))
const LEAST = 16_000
/** What the person reads and can do about a program that is not ready. */
const STATES = { missing: ['설치되어 있지 않습니다.', '설치 방법', openGuide], old: ['새 버전으로 업데이트해야 합니다.', '업데이트 방법', openGuide], signedOut: ['로그인이 필요합니다.', '터미널에서 로그인', openLogin] }
const HELPER = { context: 200_000, sees: true }

/** The connection with its key, or null. */
export const connection = () => { const kept = service(KEY); return allowed(kept) ? { ...kept, key: secretOf(KEY) } : null }
export const isReady = now => allowed(now) && (isHelper(now) ? canHelp() : !!now.model && isOpen(now.url))

export function allowTransfer(now, connecting = false) {
  const helper = isHelper(now)
  if (!allowed(now)) return false
  const key = 'inkplane.ai.transfer', destination = helper ? now.way : now.url
  if (!connecting && sessionStorage.getItem(key) === destination) return true
  const recipient = helper ? HELPERS[now.way][1] : new URL(now.url).origin
  if (!confirm(t('보내는 글과 이전 대화, 문서 내용과 이미지가 {0}에 전송될 수 있습니다. 기밀이나 개인정보가 포함되어 있는지 확인하세요. 이 탭을 닫을 때까지 전송을 허용할까요?', recipient))) return false
  sessionStorage.setItem(key, destination)
  return true
}

export const labelled = (text, el) => h('label.labelled', h('span', text), el)

/** The page may reach another address only after it is loaded again. `next` says how it goes on then. */
export async function loadAgain(next) {
  sessionStorage.setItem(AGAIN, next)
  await keepNow()
  location.reload()
}

function keepHelper(way, model) {
  if (!allowed({ way, model })) { say(t('GPT 모델 이름을 확인하세요.')); return false }
  keepService(KEY, { way, model, ...HELPER })
  return true
}

/** What is connected, in a few words, and the models a click away. */
export const nameOf = now => isHelper(now) ? [HELPERS[now.way][0], now.model].filter(Boolean).join(' · ') : now.model
export function modelItems({ way, model }, changed) {
  return ['', ...new Set([...MODELS[way], model].filter(Boolean))].map(one => [one || t('기본 모델'), () => { keepHelper(way, one); changed() }, one === model ? '✓' : ''])
}

/** The programs that somebody uses with a subscription of their own. */
export function helperList(changed) {
  const list = h('div.helpers', { 'aria-busy': 'true' }, h('p.hint', t('설치된 프로그램을 확인하는 중…')))
  const row = ([kind, [name]], { state, version = '' }) => {
    const isUsed = service(KEY)?.way === kind, [told, label, act] = STATES[state] ?? []
    const button = (text, onclick, type = 'button') => h(type, { type: 'button', 'aria-label': `${name}: ${text}`, onclick }, text)
    const typed = list.querySelector(`[data-kind=${kind}] input`)?.value
    const model = h('input', { value: typed ?? (isUsed ? service(KEY).model : ''), placeholder: t('기본 모델'), spellcheck: false, autocomplete: 'off', 'aria-label': t('{0}의 모델', name), onchange: () => { if (isUsed) { keepHelper(kind, model.value.trim()); changed() } } })
    const take = () => {
      if (!allowTransfer({ way: kind }, true)) return
      if (!keepHelper(kind, model.value.trim())) return
      list.closest('dialog')?.close(); changed()
    }
    const drop = () => { keepService(KEY, null); changed(); look() }
    return h('div.helper', { 'data-kind': kind }, h('span', h('b', name), h('small', told ? t(told) : isUsed ? t('사용 중, 버전 {0}', version) : t('사용할 수 있음, 버전 {0}', version))),
      ...told ? [button(t(label), () => act(kind))] : [model, isUsed ? button(t('사용 중지'), drop) : button(t('사용'), take, 'button.primary')])
  }
  async function look() {
    try { const all = await helpers(); list.replaceChildren(row(['codex', HELPERS.codex], all.codex ?? { state: 'missing' })) }
    catch (error) { list.replaceChildren(h('p.hint.warn', { role: 'status' }, why(error))) } finally { list.setAttribute('aria-busy', 'false') }
  }
  look()
  // Somebody who comes back may have installed one or signed in.
  const again = () => {
    if (!list.isConnected) { removeEventListener('focus', again); return }
    if (!(list.contains(document.activeElement) && document.activeElement.tagName === 'INPUT')) look()
  }
  addEventListener('focus', again)
  return list
}

export function openConnect(changed = () => {}) {
  const kept = connection(), own = kept?.way === 'completions' ? kept : null
  const now = own ?? { model: '', context: 128000, sees: true }
  const note = h('p.hint.warn', { role: 'status' })
  const key = h('input', { type: 'password', value: own?.key ?? '', autocomplete: 'off', placeholder: t('필요할 때만'), 'aria-label': t('API 키') })
  const keeps = h('input', { type: 'checkbox', checked: isSecretKept(KEY) })
  const names = h('datalist', { id: 'models' }), model = h('input', { value: now.model, list: 'models', spellcheck: false, autocomplete: 'off', 'aria-label': t('모델') })
  const context = h('input', { type: 'number', value: now.context, min: LEAST, step: 1000, 'aria-label': t('문맥 크기') }), sees = h('input', { type: 'checkbox', checked: now.sees })
  const find = h('button', { type: 'button', onclick: list }, t('목록 불러오기'))
  const form = [
    h('p.hint', t('OpenAI API 키로 GPT를 연결합니다. 연결하기 전에는 문서를 어디에도 보내지 않습니다.')),
    h('div.fields', labelled(t('API 키'), key),
      h('label.check', keeps, h('span', t('키를 이 브라우저에 계속 보관'))), h('p.hint', t('선택하지 않으면 키는 이 탭을 닫을 때 지워집니다. 보관한 키는 암호화되지 않습니다.')),
      labelled(t('모델'), h('div.row', model, names, find)), labelled(t('문맥 크기'), context), h('p.hint', t('모델이 한 번에 읽을 수 있는 토큰 수입니다. 이 컴퓨터의 모델은 크기가 커질수록 메모리를 더 사용합니다.')),
      h('label.check', sees, h('span', t('이미지를 읽을 수 있는 모델')))),
    note,
    h('div.row.end', own && h('button', { type: 'button', onclick: () => { keepService(KEY, null); box.close(); changed() } }, t('서비스 연결 끊기')), h('button.primary', { type: 'button', onclick: store }, t('연결'))),
  ]
  const box = dialog(t('AI 서비스 연결'), ...canHelp() ? [h('p.hint', t('이 컴퓨터에 설치한 프로그램을 각자의 구독으로 사용합니다. Inkplane은 로그인 정보를 읽지 않습니다.')), helperList(changed), h('details.more', { open: !!own }, h('summary', 'OpenAI API'), form)] : form)

  function filled() {
    note.textContent = ''
    const name = model.value.trim()
    if (name && !gpt(name)) { note.textContent = t('GPT 모델 이름을 확인하세요.'); return null }
    return { url: OPENAI, way: 'completions', model: name, context: Math.max(LEAST, Math.round(Number(context.value)) || 0), sees: sees.checked }
  }

  async function list() {
    const next = filled()
    if (!next) return
    if (!isOpen(next.url)) { note.textContent = t('먼저 연결을 누르면 페이지를 다시 불러온 뒤 목록을 볼 수 있습니다.'); return }
    find.disabled = true
    try {
      const all = (await modelsOf({ ...next, key: key.value.trim() })).filter(gpt)
      names.replaceChildren(...all.map(value => h('option', { value })))
      if (!model.value && all.length === 1) { [model.value] = all }
      note.textContent = all.length ? t('모델 {0}개를 찾았습니다. 모델 칸에서 고르세요.', all.length) : t('이 서비스에 모델이 없습니다.')
      model.focus()
    } catch (error) { note.textContent = why(error) } finally { find.disabled = false }
  }

  async function store() {
    const next = filled()
    if (!next) return
    const isNew = !isOpen(next.url)
    if (!next.model && !isNew) { note.textContent = t('모델 이름을 적거나 목록에서 고르세요.'); model.focus(); return }
    if (service(KEY)?.url !== next.url && !allowTransfer(next, true)) return
    try { keepService(KEY, next, { secret: key.value.trim(), keeps: keeps.checked }) }
    catch (error) { console.warn(error); note.textContent = t('이 브라우저에 설정을 저장할 수 없습니다.'); return }
    if (!isNew) { box.close(); changed(); return }
    await loadAgain(next.model ? 'chat' : 'model')
  }
  return box
}

/** Go on after the page was loaded again for a new address. */
export function resumeConnect(show, changed) {
  const was = sessionStorage.getItem(AGAIN)
  if (!was) return
  sessionStorage.removeItem(AGAIN)
  if (was === 'extras') { say(t('이제 설정한 서비스를 사용할 수 있습니다.')); return }
  show()
  if (was === 'model') { openConnect(changed); say(t('이제 모델을 고르세요.')) }
}
