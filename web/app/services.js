// Services on other computers, which are off until somebody gives their address here. The head of
// the page reads what is kept and lets the page reach these addresses and nothing else.
import { t } from './dom.js'

const SETTINGS = 'inkplane.services', PREFIX = 'inkplane.key.'
const HERE = /^(127\.0\.0\.1|localhost)$/

/** What is set up, by name: `{ url, reaches, … }`. A program of this computer has no `url`. */
export function services() {
  try { const all = JSON.parse(localStorage.getItem(SETTINGS) ?? '{}'); return all && typeof all === 'object' && !Array.isArray(all) ? all : {} } catch { return {} }
}
export function service(name) {
  const saved = services()[name] ?? null
  if (name === 'pictures' && !(saved?.url === 'https://api.openai.com/v1' && saved.way === 'openai' && /^gpt-image-[a-z0-9.-]+$/.test(saved.model))) return null
  return saved
}

/** An address as somebody typed it, without a slash at its end. */
export function addressOf(text) {
  let url
  try { url = new URL(text.trim()) } catch { throw Error(t('주소는 https:// 또는 http://로 시작해야 합니다.')) }
  if (!/^https?:$/.test(url.protocol) || url.username || !/^[\w.-]+$/.test(url.hostname)) throw Error(t('주소는 https:// 또는 http://로 시작해야 합니다.'))
  return url.origin + url.pathname.replace(/\/+$/, '')
}
export const isHere = address => HERE.test(new URL(address).hostname)
/** Whether the page may already reach an address, or only after it is loaded again. */
export const isOpen = address => isHere(address) || new URL(address).origin === location.origin || (globalThis.REACHES ?? []).includes(new URL(address).origin)

/** Keep a service, or forget it with null. A secret stays until the tab closes unless `keeps`. */
export function keepService(name, settings, { secret = '', keeps = false } = {}) {
  const { [name]: gone, ...rest } = services(), key = PREFIX + name
  for (const store of [localStorage, sessionStorage]) store.removeItem(key)
  if (settings && secret) (keeps ? localStorage : sessionStorage).setItem(key, secret)
  const reaches = settings && [...new Set([settings.url, ...settings.reaches ?? []].filter(Boolean).map(url => new URL(url).origin))]
  localStorage.setItem(SETTINGS, JSON.stringify(settings ? { ...rest, [name]: { ...settings, reaches } } : rest))
}
export const secretOf = name => sessionStorage.getItem(PREFIX + name) ?? localStorage.getItem(PREFIX + name) ?? ''
export const isSecretKept = name => localStorage.getItem(PREFIX + name) !== null

/** Ask a service. What goes wrong is told in words that help. */
export async function reach(url, options = {}) {
  const { origin } = new URL(url), over = new AbortController()
  let response, isBarred = false
  document.addEventListener('securitypolicyviolation', event => { isBarred ||= event.blockedURI.startsWith(origin) }, { signal: over.signal })
  try { response = await fetch(url, { ...options, credentials: 'omit', referrerPolicy: 'no-referrer' }) }
  catch (cause) {
    if (options.signal?.aborted) throw cause
    // The page hears of it a moment after the request failed.
    await new Promise(done => setTimeout(done))
    if (isBarred) throw Error(t('이 페이지의 보안 정책이 {0} 연결을 막았습니다. 팀 서버에서 연 문서라면 서버 관리자가 주소를 허용해야 합니다.', origin), { cause })
    if (isHere(url) && location.protocol === 'file:') throw Error(t('{0}에 연결하지 못했습니다. 서버가 실행 중인지 확인해 주세요. 편집기를 파일로 열면 서버가 요청을 거절할 수 있으므로, 그때는 inkplane live 명령으로 여세요.', origin), { cause })
    throw Error(t('{0}에 연결하지 못했습니다. 주소가 맞는지, 서버가 이 페이지의 요청(CORS)을 허용하는지 확인해 주세요.', origin), { cause })
  } finally { over.abort() }
  if (response.ok) return response
  const text = await response.text().catch(() => '')
  let reason = text
  try { const { error, message, errors } = JSON.parse(text); reason = error?.message ?? message ?? errors?.[0] ?? error ?? text } catch { /* not JSON */ }
  throw Object.assign(Error(t('서비스가 요청을 거절했습니다({0}): {1}', response.status, String(reason).slice(0, 400) || response.statusText)), { status: response.status })
}
