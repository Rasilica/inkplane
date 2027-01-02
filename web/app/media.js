// Photos, pictures made from words, and pages of the web, from services that somebody set up.
import { bytesOf, t } from './dom.js'
import { isOpen, reach, secretOf, service } from './services.js'

/** Pages of photos hold this many, and a photo is not wider or higher than this. */
const A_PAGE = 24, LONGEST = 2048
export const MOST_WORDS = 4_000
export const MOST_REFERENCES = 5
export const MOST_PAGES = 10
/** Characters of one page of the web that a model gets. */
const MOST_TEXT = 1_500

/** The services by the names they are kept under, with what they need. */
export const MEDIA = {
  unsplash: { name: 'Unsplash', url: 'https://api.unsplash.com', reaches: ['https://images.unsplash.com'] },
  pexels: { name: 'Pexels', url: 'https://api.pexels.com/v1', reaches: ['https://images.pexels.com'] },
  exa: { name: 'Exa', url: 'https://api.exa.ai' },
}

/** Whether a service can be asked now. One that makes pictures may be on this computer and need no key. */
export const isSet = name => { const kept = service(name); return !!kept && isOpen(kept.url) && (name === 'pictures' || !!secretOf(name)) }
/** The services for photos that can be asked. */
export const photoServices = () => ['unsplash', 'pexels'].filter(isSet)

const json = async response => { try { return await response.json() } catch (cause) { throw Error(t('서비스의 답을 읽을 수 없습니다.'), { cause }) } }
const withQuery = (url, all) => { const to = new URL(url); for (const [key, value] of Object.entries(all)) if (value) to.searchParams.set(key, value); return to.href }

// ── Photos ───────────────────────────────────────────────────────────────

const ways = {
  unsplash: {
    headers: () => ({ Authorization: 'Client-ID ' + secretOf('unsplash') }),
    async find({ query, page, count, shape }, options) {
      const { url } = service('unsplash')
      const found = await json(await reach(withQuery(url + (query ? '/search/photos' : '/photos'), { query, page, per_page: count, orientation: query && (shape === 'square' ? 'squarish' : shape) }), options))
      const list = Array.isArray(found) ? found : found.results ?? []
      return { isMore: Array.isArray(found) ? list.length === count : page < (found.total_pages ?? 0), photos: list.map(one => ({
        id: 'unsplash:' + one.id, about: one.alt_description ?? one.description ?? '', width: one.width, height: one.height, small: one.urls.small, full: withQuery(one.urls.raw, { w: LONGEST, h: LONGEST, fit: 'max', fm: 'jpg', q: 85 }),
        by: one.user.name, page: withQuery(one.links.html, { utm_source: 'inkplane', utm_medium: 'referral' }), used: one.links.download_location,
      })) }
    },
  },
  pexels: {
    headers: () => ({ Authorization: secretOf('pexels') }),
    async find({ query, page, count, shape }, options) {
      const { url } = service('pexels')
      const found = await json(await reach(withQuery(url + (query ? '/search' : '/curated'), { query, page, per_page: count, orientation: query && shape }), options))
      return { isMore: !!found.next_page, photos: (found.photos ?? []).map(one => ({ id: 'pexels:' + one.id, about: one.alt ?? '', width: one.width, height: one.height, small: one.src.medium, full: one.src.large2x, by: one.photographer, page: one.url })) }
    },
  },
}

/** What is known of the photos found so far, by id: a photo is used by its id later. */
const known = new Map()

/** Photos for some words, or the ones a service shows itself: `{ photos, isMore }`. */
export async function findPhotos(name, { query = '', page = 1, count = A_PAGE, shape } = {}, signal) {
  const { headers, find } = ways[name], out = await find({ query: query.trim(), page, count, shape }, { headers: headers(), signal })
  // Photos kept elsewhere, as those somebody pays for, cannot be read from here.
  const photos = out.photos.filter(one => isOpen(one.small) && isOpen(one.full))
  for (const one of photos) known.set(one.id, one)
  return { ...out, photos }
}
export const photoOf = id => known.get(id)

export const thumbnail = async ({ small }, signal) => (await reach(small, { signal })).blob()

/** A photo as a file, for use in a document. The service is told when it wants to know. */
export async function takePhoto(photo, signal) {
  const data = await (await reach(photo.full, { signal })).blob(), { url } = service('unsplash') ?? {}
  if (photo.used && url && new URL(photo.used).origin === new URL(url).origin) reach(photo.used, { headers: ways.unsplash.headers() }).catch(error => console.warn(error))
  return new File([data], photo.about.slice(0, 60) || t('사진'), { type: data.type })
}

// ── Pictures from words ──────────────────────────────────────────────────

const RECRAFT = ['1:1', '2:1', '1:2', '3:2', '2:3', '4:3', '3:4', '5:4', '4:5', '16:9', '9:16'], PLAIN = ['1024x1024', '1536x1024', '1024x1536']
/** The size on offer with the shape nearest to a width and a height. */
export function nearest(width, height, sizes) {
  const shape = text => { const [w, h] = text.split(/[x:]/).map(Number); return Math.log(w / h) }, wanted = width > 0 && height > 0 ? Math.log(width / height) : 0
  return sizes.reduce((best, one) => Math.abs(shape(one) - wanted) < Math.abs(shape(best) - wanted) ? one : best)
}
/** Whether the service draws shapes too, and not only pixels. */
export const drawsVectors = () => isSet('pictures') && service('pictures').way === 'recraft'
/** Whether it takes pictures whose look it follows. */
export const takesReferences = () => isSet('pictures') && service('pictures').way !== 'recraft'

/** Have something drawn. Gives a file with pixels, or the text of an SVG when `isVector`. */
export async function draw({ prompt, width, height, references = [], isVector = false }, signal) {
  const { url, way, model } = service('pictures'), key = secretOf('pictures'), headers = key ? { Authorization: 'Bearer ' + key } : {}
  const isRecraft = way === 'recraft', size = nearest(width, height, isRecraft ? RECRAFT : PLAIN)
  const ask = { prompt, model: isVector ? model.replace(/_(raster|vector)$/, '') + '_vector' : model, size }
  // OpenAI always sends the picture itself and refuses to be told so. Others send an address by default.
  if (new URL(url).hostname !== 'api.openai.com') ask.response_format = 'b64_json'
  let body
  if (references.length) {
    body = new FormData()
    for (const [name, value] of Object.entries(ask)) body.append(name, value)
    references.forEach((one, i) => body.append('image[]', one, `reference-${i + 1}.png`))
  } else {
    body = JSON.stringify({ ...ask, n: 1 })
    headers['Content-Type'] = 'application/json'
  }
  const [made] = (await json(await reach(url + (references.length ? '/images/edits' : isVector ? '/images/generations/vector' : '/images/generations'), { method: 'POST', headers, body, signal }))).data ?? []
  const data = made?.b64_json ? bytesOf(made.b64_json) : made?.url && isOpen(made.url) ? new Uint8Array(await (await reach(made.url, { signal })).arrayBuffer()) : null
  if (!data) throw Error(t('서비스가 이미지를 보내지 않았습니다.'))
  if (!isVector) return new File([data], prompt.slice(0, 40))
  const svg = new TextDecoder().decode(data)
  if (!/<svg[\s>]/i.test(svg)) throw Error(t('서비스가 이미지를 보내지 않았습니다.'))
  return svg
}

/** An SVG that is as large as it can be within a width and a height. */
export function sized(svg, width, height) {
  return svg.replace(/<svg\b[^>]*>/i, tag => {
    const number = name => parseFloat(new RegExp(`\\s${name}\\s*=\\s*["']\\s*([\\d.]+)(?:px)?\\s*["']`, 'i').exec(tag)?.[1])
    const box = /\sviewBox\s*=\s*["']([^"']+)["']/i.exec(tag)?.[1].trim().split(/[\s,]+/).map(Number) ?? [0, 0, number('width'), number('height')]
    const scale = Math.min(width / box[2], height / box[3])
    if (!Number.isFinite(scale) || scale <= 0) return tag
    return tag.replace(/\s(?:width|height|viewBox)\s*=\s*(?:"[^"]*"|'[^']*')/gi, '').replace(/^<svg/i, `<svg width="${box[2] * scale}" height="${box[3] * scale}" viewBox="${box.join(' ')}"`)
  })
}

// ── Pages of the web ─────────────────────────────────────────────────────

/** Pages that answer a question, with the part of their text that does. */
export async function searchWeb(query, count = 5, signal) {
  const { url } = service('exa'), body = JSON.stringify({ query, numResults: Math.min(MOST_PAGES, count), contents: { text: { maxCharacters: MOST_TEXT } } })
  const { results = [] } = await json(await reach(url + '/search', { method: 'POST', headers: { 'Content-Type': 'application/json', 'x-api-key': secretOf('exa') }, body, signal }))
  return results.map(one => ({ title: one.title ?? '', url: one.url, date: one.publishedDate?.slice(0, 10), author: one.author || undefined, text: (one.text ?? '').slice(0, MOST_TEXT) }))
}
