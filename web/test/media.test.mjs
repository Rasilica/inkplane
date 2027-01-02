// Photos, pictures from words and pages of the web: what is asked of the services, and what becomes of their answers.
import assert from 'node:assert/strict'
import test from 'node:test'
import { handsOf } from './hands.mjs'
import { load } from './modules.mjs'
import { modelService } from './model.mjs'
import { openWindow, send, wait } from './page.mjs'

const texts = [], w = await openWindow({ confirm: text => { texts.push(text); return true }, files: () => [] }), { ask, state, page } = w
const { settle, button, choose, calm } = await handsOf(w)
const { commandNamed } = await load('keys'), { keepService, services, secretOf } = await load('services'), { work } = await load('agent'), { nearest, sized, findPhotos } = await load('media')

const PNG = Uint8Array.from(atob('iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg=='), c => c.charCodeAt(0)), PICTURE = Buffer.from(PNG).toString('base64')
const SVG = '<svg xmlns="http://www.w3.org/2000/svg" width="2048" height=\'1024\' viewBox="0 0 2048 1024"><rect width="2048" height="1024" fill="#0A84FF"/></svg>'
/** The addresses a page reached may not change in a test, so they are all open. */
globalThis.REACHES = ['https://api.unsplash.com', 'https://images.unsplash.com', 'https://api.pexels.com', 'https://images.pexels.com', 'https://api.openai.com', 'https://external.api.recraft.ai', 'https://api.exa.ai']

const shot = i => ({ id: 'p' + i, alt_description: i === 1 ? 'a lake' : null, width: 4000, height: 3000, urls: { raw: `https://${i === 9 ? 'plus' : 'images'}.unsplash.com/p${i}?ixid=1`, small: `https://images.unsplash.com/p${i}?w=400` }, links: { html: 'https://unsplash.com/photos/p' + i, download_location: `https://api.unsplash.com/photos/p${i}/download?ixid=1` }, user: { name: 'Kim' } })
const ROUTES = [
  [/^https:\/\/api\.unsplash\.com\/search\/photos\?/, url => { const page = Number(new URL(url).searchParams.get('page')); return Response.json({ total_pages: 2, results: page > 1 ? [shot(3)] : [shot(1), shot(9), shot(2)] }) }],
  [/^https:\/\/api\.unsplash\.com\/photos\?/, () => Response.json([shot(5)])],
  [/^https:\/\/api\.unsplash\.com\/photos\/p\d\/download/, () => Response.json({})],
  [/^https:\/\/api\.pexels\.com\/v1\/(search|curated)\?/, () => Response.json({ next_page: 'x', photos: [{ id: 7, alt: 'coffee', width: 30, height: 40, url: 'javascript:alert(1)', photographer: 'Lee', src: { medium: 'https://images.pexels.com/7?w=300', large2x: 'https://images.pexels.com/7?w=2000' } }] })],
  [/^https:\/\/images\.(unsplash|pexels)\.com\//, () => new Response(PNG, { headers: { 'content-type': 'image/png' } })],
  [/\/images\/generations\/vector$/, () => Response.json({ data: [{ b64_json: btoa(SVG) }] })],
  [/\/images\/(generations|edits)$/, () => Response.json({ data: [{ b64_json: PICTURE }] })],
  [/^https:\/\/api\.exa\.ai\/search$/, () => Response.json({ results: [{ title: 'A page', url: 'https://example.com/a', publishedDate: '2026-12-01T00:00:00Z', author: null, text: 'long '.repeat(600) }] })],
]
/** Answer for all services at once, before a model when there is one. */
function network(answers) {
  const model = modelService(answers ?? []), toModel = globalThis.fetch, asked = []
  const routes = [...ROUTES]
  globalThis.fetch = async (url, options = {}) => {
    const route = routes.find(([address]) => address.test(url))
    if (!route) return toModel(url, options)
    asked.push({ url, ...options, body: typeof options.body === 'string' ? JSON.parse(options.body) : options.body })
    options.signal?.throwIfAborted()
    return route[1](url, options)
  }
  return { asked, model: model.asked, routes }
}

const dialogNow = () => page.querySelectorAll('dialog').at(-1), closed = () => { for (const one of page.querySelectorAll('dialog')) send(one, 'close', {}) }
const field = (label, within = dialogNow()) => within.querySelectorAll('input').find(one => one.getAttribute('aria-label') === label)
const until = async done => { for (let i = 0; i < 200 && !done(); i++) await wait(10); await settle() }
const run = async name => { commandNamed(name).action(); await settle() }
const rectangle = async (more = {}) => { const { id } = await ask('create_node', { type: 'RECTANGLE', width: 300, height: 200, ...more }); await ask('set_selection', { ids: [id] }); return id }
const fillOf = async id => (await ask('get_node', { id })).fills[0]

test('nothing is asked before a key is there, and keys are kept by service', async () => {
  const { asked } = network()
  for (const name of ['사진 검색…', 'AI로 그리기…']) { await run(name); assert.ok(button('서비스 설정…', dialogNow()), name); closed(); await settle() }
  await run('사진·이미지·검색 서비스…')
  const box = dialogNow()
  button('저장', box).click()
  await settle()
  assert.deepEqual([texts.length, services()], [0, {}])
  await run('사진·이미지·검색 서비스…')
  const next = dialogNow(), loaded = []
  globalThis.location.reload = () => loaded.push(1)
  field('Unsplash Access Key', next).value = ' key-u '
  await choose('이미지 생성 서비스', 'OpenAI', next)
  assert.deepEqual([field('주소', next).value, field('모델', next).value], ['https://api.openai.com/v1', 'gpt-image-2'])
  field('모델', next).value = ''
  button('저장', next).click()
  assert.match(next.querySelector('.warn').textContent, /모델 이름/)
  field('모델', next).value = 'gpt-image-2'
  field('이미지 생성 API 키', next).value = 'key-o'
  button('저장', next).click()
  await settle()
  assert.match(texts[0], /https:\/\/api\.unsplash\.com: 검색어\nhttps:\/\/api\.openai\.com: 프롬프트/)
  assert.deepEqual([services().unsplash.reaches, services().pictures.way, secretOf('unsplash'), secretOf('pictures'), localStorage.getItem('inkplane.key.unsplash'), loaded.length], [['https://api.unsplash.com', 'https://images.unsplash.com'], 'openai', 'key-u', 'key-o', null, 0])
  await run('사진·이미지·검색 서비스…')
  const last = dialogNow()
  assert.doesNotMatch(last.textContent, /Recraft/)
  field('주소', last).value = 'https://pictures.example.com/v1'
  button('저장', last).click()
  await settle()
  assert.equal(services().pictures.url, 'https://api.openai.com/v1')
  closed()
  assert.equal(asked.length, 0)
  calm('setting up')
})

const PHOTOS = { url: 'https://api.unsplash.com', reaches: ['https://images.unsplash.com'] }
test('a photo is found, chosen and told to its service', async () => {
  keepService('unsplash', PHOTOS, { secret: 'key-u' })
  keepService('pexels', { url: 'https://api.pexels.com/v1' }, { secret: 'key-p' })
  const { asked, routes } = network(), id = await rectangle({ fills: [{ type: 'SOLID', color: '#FF0000' }] })
  await run('사진 검색…')
  const box = dialogNow(), photos = () => [...box.querySelector('.photos').children], words = field('사진 검색', box), said = () => box.querySelectorAll('p').at(-2).textContent
  await until(() => photos().length)
  assert.deepEqual([photos().length, asked[0].headers.Authorization, asked[0].credentials], [1, 'Client-ID key-u', 'omit'])
  words.value = '호수 lake'
  send(words, 'input', {})
  words.value = 'lake'
  send(words, 'input', {})
  await until(() => photos().length === 2)
  const searches = asked.filter(one => one.url.includes('/search/'))
  // The photo that is kept elsewhere is left out.
  assert.deepEqual([searches.map(one => new URL(one.url).searchParams.get('query')), photos().map(one => one.title)], [['lake'], ['a lake · Kim', 'Kim']])
  const grid = box.querySelector('.photos')
  for (const [name, value] of Object.entries({ scrollTop: 0, clientHeight: 100, scrollHeight: 200 })) Object.defineProperty(grid, name, { value, writable: true })
  send(grid, 'scroll', {})
  await until(() => photos().length === 3)
  send(grid, 'scroll', {})
  await settle()
  assert.equal(asked.filter(one => one.url.includes('/search/')).length, 2)
  send(words, 'keydown', { key: 'ArrowDown' })
  assert.equal(page.activeElement, photos()[0])
  send(photos()[0], 'keydown', { key: 'ArrowRight' })
  send(photos()[1], 'focus', {})
  const credit = box.querySelector('.credit a')
  assert.deepEqual([page.activeElement, credit.textContent, credit.href], [photos()[1], 'Kim / Unsplash', 'https://unsplash.com/photos/p2?utm_source=inkplane&utm_medium=referral'])
  const broken = [/^https:\/\/images\.unsplash\.com\/p1\?ixid/, () => Response.json({ errors: ['gone'] }, { status: 404 })]
  routes.unshift(broken)
  photos()[0].click()
  await until(() => /404/.test(said()))
  assert.match(said(), /요청을 거절했습니다\(404\): gone/)
  routes.shift()
  const { undo } = state
  photos()[0].click()
  await until(() => state.undo > undo)
  const fill = await fillOf(id)
  assert.deepEqual([fill.type, fill.scaleMode, state.undo, page.querySelectorAll('dialog').length], ['IMAGE', 'FILL', undo + 1, 0])
  assert.match(asked.at(-2).url, /p1\?ixid=1&w=2048&h=2048&fit=max/)
  assert.match(asked.at(-1).url, /photos\/p1\/download/)
  assert.ok(asked.every(one => one.url.startsWith('https://api.') === 'Authorization' in (one.headers ?? {})))
  calm('a photo')
})

test('another service, and nothing found or reached', async () => {
  const { asked, routes } = network()
  await ask('set_selection', { ids: [] })
  await run('사진 검색…')
  const box = dialogNow(), photos = () => [...box.querySelector('.photos').children], said = () => box.querySelectorAll('p').at(-2).textContent
  await choose('사진 서비스', 'pexels', box)
  await until(() => photos().length)
  assert.match(asked.at(-2).url, /v1\/curated\?page=1&per_page=24$/)
  assert.equal(asked.at(-2).headers.Authorization, 'key-p')
  send(photos()[0], 'focus', {})
  // An address of a service is used only when it is one.
  assert.ok(!box.querySelector('.credit a').getAttribute('href') && !box.querySelector('.credit a').href)
  routes.unshift([/pexels\.com\/v1\/search/, () => Response.json({ photos: [] })])
  field('사진 검색', box).value = 'zzz'
  send(field('사진 검색', box), 'keydown', { key: 'Enter' })
  await until(() => /없습니다/.test(said()))
  routes.unshift([/pexels\.com\/v1\/search/, () => new Response('Rate limit', { status: 429 })])
  send(field('사진 검색', box), 'keydown', { key: 'Enter' })
  await until(() => /429/.test(said()))
  routes.splice(0, 2)
  field('사진 검색', box).value = 'coffee'
  send(field('사진 검색', box), 'keydown', { key: 'Enter' })
  await until(() => photos().length)
  const { total } = await ask('query_nodes', {})
  photos()[0].click()
  await until(() => state.selection.length)
  // Without a layer to fill it becomes one.
  const made = await ask('get_node', { id: state.selection[0] })
  assert.deepEqual([made.type, made.name, made.fills[0].type, (await ask('query_nodes', {})).total], ['RECTANGLE', 'coffee', 'IMAGE', total + 1])
  calm('another service')
})

test('a picture is made for a layer, and shapes for the page', async () => {
  keepService('pictures', { url: 'https://api.openai.com/v1', way: 'openai', model: 'gpt-image-2' }, { secret: 'key-o' })
  const { asked, routes } = network(), id = await rectangle({ fills: [{ type: 'SOLID', color: '#FF0000' }] })
  await run('AI로 그리기…')
  const box = dialogNow(), words = box.querySelector('textarea')
  assert.deepEqual([asked.length, box.querySelectorAll('select').length], [0, 0])
  button('만들기', box).click()
  words.value = 'a red boat'
  routes.unshift([/generations$/, () => Response.json({ error: { message: 'no credit' } }, { status: 402 })])
  button('만들기', box).click()
  await until(() => box.querySelector('.warn'))
  assert.match(box.querySelector('.warn').textContent, /402\): no credit/)
  routes.shift()
  const { undo } = state
  send(words, 'keydown', { key: 'Enter', metaKey: true })
  await until(() => state.undo > undo)
  assert.deepEqual([asked.at(-1).body, asked.at(-1).headers.Authorization, (await fillOf(id)).type, state.undo], [{ prompt: 'a red boat', model: 'gpt-image-2', size: '1536x1024', n: 1 }, 'Bearer key-o', 'IMAGE', undo + 1])
  calm('a picture')
})

test('a fill is chosen from the picker', async () => {
  network()
  const id = await rectangle({ fills: [{ type: 'SOLID', color: '#FF0000' }] })
  await settle()
  button('색상 바꾸기', w.$('panel')).click()
  await settle()
  const picker = page.querySelector('.picker')
  await choose('종류', 'IMAGE', picker)
  assert.equal((await fillOf(id)).type, 'SOLID')
  button('사진 검색…', picker).click()
  await until(() => page.querySelector('.photo'))
  page.querySelector('.photo').click()
  await until(() => !page.querySelector('dialog'))
  await settle()
  assert.deepEqual([(await fillOf(id)).type, (await fillOf(id)).scaleMode], ['IMAGE', 'FILL'])
  calm('the picker')
})

const connection = { url: 'http://127.0.0.1:1/v1', way: 'completions', model: 'small', context: 128000, sees: true, key: '' }
const go = (answers, more = {}) => { const all = network(answers); return work({ connection, messages: [{ role: 'user', text: '해 줘' }], signal: new AbortController().signal, ...more }).then(out => ({ ...out, ...all, results: out.messages.flatMap(one => one.blocks ?? []).filter(block => block.type === 'tool').map(block => block.result) })) }
const names = out => out.model[0].body.tools.map(one => one.function.name).filter(name => /photo|generate|search_web/.test(name))

test('a model uses the services that are set up, and only those', async () => {
  for (const name of Object.keys(services())) keepService(name, null)
  assert.deepEqual(names(await go([{ text: '없음' }])), [])
  keepService('unsplash', PHOTOS, { secret: 'key-u' })
  keepService('exa', { url: 'https://api.exa.ai' }, { secret: 'key-e' })
  keepService('pictures', { url: 'https://api.openai.com/v1', way: 'openai', model: 'gpt-image-2' }, { secret: 'key-o' })
  assert.deepEqual(names(await go([{ text: '계획' }], { isPlan: true })), ['search_photos', 'search_web'])
  const layer = await rectangle(), other = await rectangle({ fills: [{ type: 'SOLID', color: '#00FF00' }] }), { undo } = state
  const use = (name, input) => ({ name, input })
  const out = await go([
    { tools: [use('search_photos', { query: 'lake', count: 3, shape: 'square' }), use('search_web', { query: 'what is a lake' }), use('place_photo', { photo: 'unsplash:none', layer }), use('generate_image', { layer: '9:9', prompt: 'x' }), use('generate_image', { layer, prompt: ' ' }), use('generate_vector', { prompt: 'x' })] },
    { tools: [use('place_photo', { photo: 'unsplash:p1', layer }), use('generate_image', { layer: other, prompt: 'a lake', references: [layer] })] }, { text: '끝' },
  ])
  const [found, read, none, gone, empty, unknown, placed, drawn] = out.results
  assert.equal(drawn.isError, undefined, drawn.text)
  assert.deepEqual([out.stop, out.results.map(one => !!one.isError), out.steps, state.undo, out.ids.sort()], ['end', [false, false, true, true, true, true, false, false], 2, undo + 2, [layer, other].sort()])
  assert.deepEqual(JSON.parse(found.text).photos[0], { id: 'unsplash:p1', about: 'a lake', width: 4000, height: 3000, photographer: 'Kim', page: 'https://unsplash.com/photos/p1?utm_source=inkplane&utm_medium=referral' })
  assert.match(out.asked[0].url, /per_page=3&orientation=squarish/)
  assert.deepEqual([JSON.parse(read.text).results[0].text.length, out.asked[1].headers['x-api-key'], out.asked[1].body.numResults], [1500, 'key-e', 5])
  assert.deepEqual([/search again/.test(none.text), gone.isError, /empty/.test(empty.text), /no command/.test(unknown.text), JSON.parse(placed.text).photographer, JSON.parse(drawn.text).id], [true, true, true, true, 'Kim', other])
  const edit = out.asked.at(-1)
  assert.deepEqual([edit.url, edit.body.get('prompt'), edit.body.getAll('image[]').length, edit.headers['Content-Type']], ['https://api.openai.com/v1/images/edits', 'a lake', 1, undefined])
  // Nothing was paid for a layer that is not there.
  assert.equal(out.asked.filter(one => /images\/(generations|edits)/.test(one.url)).length, 1)
  calm('a model and the services')
})

test('sizes and addresses', async () => {
  const sizes = ['1024x1024', '1536x1024', '1024x1536']
  assert.deepEqual([[300, 290], [1000, 300], [10, 1000], [0, 0]].map(([a, b]) => nearest(a, b, sizes)), ['1024x1024', '1536x1024', '1024x1536', '1024x1024'])
  assert.match(sized('<svg width="40px" height="20">', 10, 10), /^<svg width="10" height="5" viewBox="0 0 40 20">$/)
  assert.equal(sized('<svg width="100%">', 10, 10), '<svg width="100%">')
  const { routes } = network()
  routes.unshift([/api\.unsplash\.com/, () => new Response('<html>')])
  await assert.rejects(findPhotos('unsplash', {}), /답을 읽을 수 없습니다/)
})

test('saved third-party image settings are inactive', async () => {
  const { isSet } = await load('media')
  keepService('pictures', { url: 'https://external.api.recraft.ai/v1', way: 'recraft', model: 'recraftv4_1' })
  assert.equal(isSet('pictures'), false)
})
