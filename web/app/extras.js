// The window for the keys of services that find photos, make pictures and search the web. Each is
// off until its key is here.
import { dialog, h, t, why } from './dom.js'
import { labelled, loadAgain } from './connect.js'
import { MEDIA } from './media.js'
import { addressOf, isHere, isOpen, isSecretKept, keepService, secretOf, service } from './services.js'

const PICTURES = 'pictures', WARNED = { unsplash: '검색어', pexels: '검색어', exa: '검색어', pictures: '프롬프트와 참고로 고른 레이어의 이미지' }
/** Name, address, way of talking and model. */
const MAKERS = [['OpenAI', 'https://api.openai.com/v1', 'openai', 'gpt-image-2']]

const secret = (name, label) => h('input', { type: 'password', value: secretOf(name), autocomplete: 'off', placeholder: t('사용 안 함'), 'aria-label': label })

export function openExtras(changed = () => {}) {
  const now = service(PICTURES), keys = { unsplash: secret('unsplash', 'Unsplash Access Key'), pexels: secret('pexels', t('Pexels API 키')), exa: secret('exa', t('Exa API 키')) }
  const maker = h('select', { 'aria-label': t('이미지 생성 서비스') }, h('option', { value: '' }, t('사용 안 함')), MAKERS.map(([name, url]) => h('option', { value: url }, name)))
  const url = h('input', { type: 'url', readOnly: true, value: now?.url ?? '', spellcheck: false, autocomplete: 'off', 'aria-label': t('주소') }), model = h('input', { value: now?.model ?? '', spellcheck: false, autocomplete: 'off', 'aria-label': t('모델') })
  const key = secret(PICTURES, t('이미지 생성 API 키')), keeps = h('input', { type: 'checkbox', checked: [...Object.keys(MEDIA), PICTURES].some(isSecretKept) })
  key.placeholder = t('필요할 때만')
  if (!now) key.value = ''
  const details = h('div.fields', labelled(t('주소'), url), labelled(t('모델'), model), labelled(t('API 키'), key)), note = h('p.hint.warn', { role: 'status' })
  const box = dialog(t('사진·이미지·검색 서비스'),
    h('p.hint', t('키를 넣은 서비스만 사용합니다. 요금은 각 서비스가 정한 대로 청구됩니다.')),
    h('div.fields',
      h('h3', t('사진 검색')), labelled('Unsplash', keys.unsplash), labelled('Pexels', keys.pexels), h('p.hint', t('Unsplash에는 Secret key가 아니라 Access Key를 넣으세요.')),
      h('h3', t('이미지 생성')), labelled(t('서비스'), maker), details,
      h('h3', t('AI 대화의 웹 검색')), labelled('Exa', keys.exa),
      h('label.check', keeps, h('span', t('키를 이 브라우저에 계속 보관'))), h('p.hint', t('선택하지 않으면 키는 이 탭을 닫을 때 지워집니다. 보관한 키는 암호화되지 않습니다.'))),
    note, h('div.row.end', h('button.primary', { type: 'button', onclick: store }, t('저장'))))
  box.addEventListener('keydown', event => event.stopPropagation())
  const follow = () => { details.hidden = !maker.value }
  maker.value = !now ? '' : MAKERS.some(one => one[1] === now.url) ? now.url : 'other'
  maker.onchange = () => {
    const [, address, , name] = MAKERS.find(one => one[1] === maker.value) ?? [null, '', null, '']
    Object.assign(url, { value: address }); Object.assign(model, { value: name }); Object.assign(key, { value: '' })
    follow()
  }
  follow()

  /** What is filled in, by name; null for what is off. */
  function filled() {
    const all = Object.fromEntries(Object.entries(MEDIA).map(([name, { url, reaches }]) => [name, keys[name].value.trim() ? { url, reaches } : null]))
    if (!maker.value) return { ...all, [PICTURES]: null }
    const address = addressOf(url.value)
    if (address !== MAKERS[0][1] || !/^gpt-image-[a-z0-9.-]+$/.test(model.value.trim())) { model.focus(); throw Error(t('모델 이름을 적으세요.')) }
    return { ...all, [PICTURES]: { url: address, way: MAKERS.find(one => one[1] === address)?.[2] ?? 'openai', model: model.value.trim() } }
  }

  async function store() {
    note.textContent = ''
    let all
    try { all = filled() } catch (error) { note.textContent = why(error); return }
    const fresh = Object.entries(all).filter(([name, one]) => one && !isHere(one.url) && service(name)?.url !== one.url)
    if (fresh.length && !confirm([t('사용할 때 다음 정보가 전송됩니다. 저장할까요?'), ...fresh.map(([name, one]) => `${new URL(one.url).origin}: ${t(WARNED[name])}`)].join('\n'))) return
    try { for (const [name, one] of Object.entries(all)) keepService(name, one, { secret: (keys[name] ?? key).value.trim(), keeps: keeps.checked }) }
    catch (error) { console.warn(error); note.textContent = t('이 브라우저에 설정을 저장할 수 없습니다.'); return }
    if (Object.values(all).some(one => one && !isOpen(one.url))) { await loadAgain('extras'); return }
    box.close()
    changed()
  }
  return box
}
