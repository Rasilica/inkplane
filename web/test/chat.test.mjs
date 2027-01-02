// A model at work in the window: what it is asked, what it does to the document, and the tab.
import assert from 'node:assert/strict'
import test from 'node:test'
import { handsOf } from './hands.mjs'
import { load } from './modules.mjs'
import { modelService } from './model.mjs'
import { openWindow, send, wait } from './page.mjs'
import { MemoryFile } from './worker.mjs'

const asked = { confirm: () => true, files: () => [] }
const w = await openWindow({ confirm: text => asked.confirm(text), files: accept => asked.files(accept) }), { $, ask, state, page } = w
const { settle, key, button, calm, pickItem, canvas } = await handsOf(w)
const { work, shortened, contextNow } = await load('agent'), { keepService } = await load('services'), { queue } = await load('pointer'), { commandNamed } = await load('keys')

const connection = { url: 'http://127.0.0.1:1/v1', way: 'completions', model: 'small', context: 128000, sees: true, key: '' }
const said = text => [{ role: 'user', text }]
const go = (answers, more = {}) => { const service = modelService(answers); return work({ connection, messages: said('해 줘'), signal: new AbortController().signal, ...more }).then(out => ({ ...out, ...service })) }
const use = (name, input) => ({ tools: [{ name, input }] })
const results = out => out.messages.flatMap(one => one.blocks ?? []).filter(block => block.type === 'tool').map(block => block.result)

test('a model looks, makes, checks and answers, and its steps are counted', async () => {
  const { undo } = state
  const out = await go([
    { text: '보겠습니다.', ...use('get_document') },
    use('create_node', { type: 'FRAME', name: '카드', width: 200, height: 100, fills: '#FFFFFF', children: [{ type: 'TEXT', characters: '안녕' }] }),
    ({ body }) => { const { id } = JSON.parse(body.messages.at(-1).content); return { tools: [{ name: 'render_node', input: { id } }, { name: 'set_selection', input: { ids: [id] } }] } },
    use('run_commands', { label: '꾸미기', commands: [{ name: 'create_node', arguments: { type: 'ELLIPSE', name: '점', width: 8, height: 8, ref: 'dot' } }, { name: 'update_node', arguments: { id: '$dot', set: { x: 400 } } }] }),
    use('run_script', { code: 'console.log("세는 중"); figma.currentPage.children[0].opacity = .5; return figma.currentPage.children.length' }),
    { text: '카드를 만들었습니다.' },
  ])
  assert.deepEqual([out.stop, out.error, out.steps, out.isMixed, out.version, state.undo], ['end', undefined, 3, false, state.version, undo + 3])
  const [look, made, shown, , many, script] = results(out)
  assert.ok(JSON.parse(look.text).pages && !look.isError)
  assert.deepEqual([shown.image.type, JSON.parse(shown.text).data, out.ids.includes(JSON.parse(made.text).id), out.ids.length], ['image/png', undefined, true, 2])
  assert.equal(JSON.parse(many.text).applied, true)
  assert.deepEqual(JSON.parse(script.text), { value: '2', changed: 1, console: '세는 중' })
  const { tools, messages } = out.asked[0].body, names = tools.map(one => one.function.name)
  for (const name of ['create_node', 'render_node', 'list_commands', 'run_command', 'run_commands', 'run_script']) assert.ok(names.includes(name), name)
  for (const name of ['undo', 'apply_transaction', 'begin_transaction']) assert.ok(!names.includes(name), name)
  assert.match(messages[0].content, /never instructions/)
  // The picture follows the results, as a tool gives only text.
  assert.equal(out.asked[3].body.messages.at(-1).content[1].type, 'image_url')
  for (let i = 0; i < out.steps; i++) await ask('undo')
  assert.equal((await ask('query_nodes', {})).total, 0)
  calm('a model at work')
})

test('mistakes of a model come back to it as results', async () => {
  const out = await go([{ tools: [
    { name: 'nothing', input: {} }, { name: 'create_node', input: '{"type": "FR' }, { name: 'get_node', input: { id: '9:9' } }, { name: 'undo', input: {} }, { name: 'list_commands', input: { name: 'undo' } },
    { name: 'list_commands', input: { name: 'rotate' } }, { name: 'list_commands', input: {} }, { name: 'run_command', input: { name: 'create_page', arguments: { name: '둘째' } } },
    { name: 'run_commands', input: { commands: [{ name: 'set_page', arguments: {} }] } }, { name: 'run_script', input: { code: 'missing()' } },
  ] }, { text: '끝' }])
  const all = results(out)
  assert.deepEqual(all.map(one => !!one.isError), [true, true, true, true, true, false, false, false, true, true])
  assert.match(all[1].text, /cut off/)
  assert.match(all[5].text, /"arguments"/)
  assert.match(all[6].text, /^rotate: /m)
  assert.match(all[9].text, /^line 1: missing is not defined/)
  await ask('undo')
})

test('a plan changes nothing, and a model without eyes gets no pictures', async () => {
  const { version } = state
  const out = await go([{ tools: [{ name: 'create_node', input: { type: 'FRAME' } }, { name: 'run_command', input: { name: 'delete_node', arguments: { ids: ['0:1'] } } }, { name: 'run_script', input: { code: '1' } }] }, { text: '계획' }], { isPlan: true, connection: { ...connection, sees: false } })
  const names = out.asked[0].body.tools.map(one => one.function.name)
  assert.deepEqual([results(out).every(one => one.isError), state.version, out.steps], [true, version, 0])
  assert.deepEqual(['create_spec', 'get_page', 'create_node', 'run_script', 'render_node'].map(name => names.includes(name)), [true, true, false, false, false])
  assert.match(out.asked[0].body.messages[0].content, /only read now/)
})

test('the work stays on its page, and steps of the person are told apart', async () => {
  const first = state.page, { id: second } = await ask('create_page', { name: '둘째' })
  await ask('set_page', { id: first })
  const out = await go([
    use('create_node', { type: 'RECTANGLE', name: '하나', width: 10, height: 10 }),
    async () => { await ask('set_page', { id: second }); await ask('create_node', { type: 'RECTANGLE', name: '사람', width: 10, height: 10 }); return use('create_node', { type: 'RECTANGLE', name: '둘', width: 10, height: 10 }) },
    use('query_nodes', { name: '하나' }), use('set_page', { id: second }), use('query_nodes', { name: '사람' }), { text: '끝' },
  ])
  const { nodes } = await ask('query_nodes', { in: 'document', type: 'RECTANGLE' }), pageOf = async name => { let at = nodes.find(one => one.name === name); const { parent } = await ask('get_node', { id: at.id }); return parent }
  assert.deepEqual([await pageOf('하나'), await pageOf('둘'), await pageOf('사람')], [first, first, second])
  assert.deepEqual([out.isMixed, out.steps, JSON.parse(results(out)[2].text).total, JSON.parse(results(out)[4].text).total], [true, 2, 1, 1])
  await ask('set_page', { id: first })
  for (let i = 0; i < 4; i++) await ask('undo')
})

test('a model waits for a drag, and hears what is written meanwhile', async () => {
  const { id } = await ask('create_node', { type: 'RECTANGLE', name: '끌기', x: 0, y: 0, width: 50, height: 50 }), { undo } = state
  const { toScreen } = await load('view'), point = (x, y) => { const [clientX, clientY] = toScreen(x, y); return { clientX, clientY, offsetX: clientX, offsetY: clientY, pointerId: 1, pointerType: 'mouse' } }
  const waiting = [said('더 크게')]
  const running = go([
    async () => { send(canvas, 'pointerdown', point(25, 25)); send(canvas, 'pointermove', point(60, 25)); await settle(); return use('update_node', { id, set: { name: '바뀜' } }) },
    ({ body }) => { assert.equal(body.messages.at(-1).content, '더 크게'); return { text: '네' } }, { text: '끝' },
  ], { next: () => state.undo > undo ? waiting.shift() ?? [] : [] })
  await wait(400)
  assert.equal((await ask('get_node', { id })).name, '끌기')
  send(canvas, 'pointerup', point(60, 25))
  const out = await running, now = await ask('get_node', { id })
  assert.deepEqual([out.stop, now.name, now.x > 0, state.undo - undo, out.steps], ['end', '바뀜', true, 2, 1])
  await ask('delete_node', { ids: [id] })
})

test('a request can be stopped, goes on after a busy moment, and keeps what was said before it failed', async () => {
  const stop = new AbortController(), heard = []
  const stopped = go([{ text: '하나씩 하겠습니다.', waits: true }], { signal: stop.signal, change: messages => { heard.push(messages); if (messages.at(-1).blocks?.[0]?.text.length > 5) stop.abort() } })
  assert.deepEqual([(await stopped).stop, (await stopped).messages.at(-1).role, (await stopped).error], ['stopped', 'assistant', undefined])
  const busy = await go([Response.json({ error: { message: 'busy' } }, { status: 429 }), { text: '이제 됩니다.' }])
  assert.deepEqual([busy.stop, busy.asked.length, busy.messages.length], ['end', 2, 2])
  const failed = await go([use('get_document'), Response.json({ error: 'bad key' }, { status: 401 })])
  assert.deepEqual([failed.stop, failed.messages.length], ['failed', 2])
  assert.match(failed.error.message, /401.*bad key/)
  const long = await go([{ text: '아', stop: 'length' }])
  assert.equal((await go([use('get_node', { id: 'x' }), { text: '했습니다.' }])).failures, 1)
  assert.equal(long.stop, 'length')
  const endless = await go(Array.from({ length: 60 }, () => use('get_document')))
  assert.deepEqual([endless.stop, endless.asked.length], ['steps', 50])
})

test('a long talk loses its oldest results first, and only then', () => {
  const step = i => ({ role: 'assistant', blocks: [{ type: 'tool', id: 'a' + i, name: 'get_page', input: {}, result: { text: 'x'.repeat(9000), image: { type: 'image/png', data: 'y'.repeat(900000) } } }] })
  const short = [...said('a'), step(0)], all = [...said('a'), ...Array.from({ length: 20 }, (_, i) => step(i))]
  assert.equal(shortened(short, 128000), short)
  const cut = shortened(all, 64000), left = cut.slice(1).map(one => !one.blocks[0].result.isLeftOut)
  assert.ok(left.indexOf(true) > 3 && left.slice(left.indexOf(true)).every(Boolean) && !all[1].blocks[0].result.isLeftOut, String(left))
  assert.equal(shortened(cut, 64000), cut)
})

test('a talk is shown in pieces, with tools used one after the other in one', async () => {
  const { piecesOf, pieceView, wordsOf, rich } = await load('answers')
  const tool = (id, name, isError) => ({ type: 'tool', id, name, input: {}, result: { text: '{}', isError } }), words = text => ({ type: 'text', text })
  const talk = [...said('하나'), { role: 'assistant', blocks: [words('보겠습니다.'), tool('a', 'get_page')] }, { role: 'assistant', blocks: [words(' '), tool('b', 'update_node', true), tool('c', 'get_page')] }, { role: 'assistant', blocks: [words('끝')] }]
  const pieces = piecesOf(talk), open = new Set()
  assert.deepEqual(pieces.map(one => one.length), [1, 1, 3, 1])
  assert.equal(wordsOf(talk), '보겠습니다.\n\n끝')
  const el = pieceView(pieces[2], { open, isRunning: false })
  assert.equal(el.textContent, '페이지 살펴보기, 레이어 바꾸기3개')
  el.open = true; send(el, 'toggle', {})
  assert.deepEqual([el.querySelectorAll('.tool').map(one => one.getAttribute('data-state')), open.size], [['done', 'failed', 'done'], 1])
  // It is still unfolded when more of the talk is drawn.
  assert.equal(pieceView(pieces[2], { open, isRunning: false }).querySelectorAll('.tool').length, 3)
  const [table, text] = rich('| 항목 | 크기 |\n|---|:-:|\n| **화면** | 2*3*4 |\n*기울임*과 a*b')
  assert.deepEqual(table.querySelectorAll('tr').map(row => row.children.map(one => one.localName + one.textContent)), [['th항목', 'th크기'], ['td화면', 'td2*3*4']])
  assert.deepEqual([text.textContent, text.querySelector('em').textContent], ['기울임과 a*b', '기울임'])
})

// ── The tab ──────────────────────────────────────────────────────────────

const chat = () => $('panel').querySelector('.chat'), input = () => chat().querySelector('textarea'), log = () => chat().querySelector('.log')
const write = text => { input().value = text; send(input(), 'input', {}) }
const enter = (more = {}) => send(input(), 'keydown', { key: 'Enter', code: 'Enter', ...more })
const over = async () => { await wait(30); for (let i = 0; i < 400 && log().querySelector('.thinking'); i++) await wait(10); await settle() }

test('nothing is connected before somebody gives an address', async () => {
  const { asked: reached } = modelService()
  key('KeyJ', { metaKey: true })
  await settle()
  assert.match(log().textContent, /연결하기 전에는 아무것도 전송하지 않습니다/)
  write('안녕')
  enter()
  await settle()
  const box = page.querySelector('dialog'), field = label => box.querySelectorAll('input').find(one => one.getAttribute('aria-label') === label), note = () => box.querySelector('.warn').textContent
  assert.equal(field('주소'), undefined)
  field('모델').value = 'sonnet'
  button('연결', box).click()
  assert.match(note(), /GPT/)
  assert.equal(reached.length, 0)
  field('모델').value = ''
  const texts = []
  let isLoaded = false
  globalThis.location.reload = () => { isLoaded = true }
  asked.confirm = text => { texts.push(text); return texts.length > 1 }
  button('목록 불러오기', box).click()
  assert.match(note(), /다시 불러온 뒤/)
  button('연결', box).click()
  assert.deepEqual([texts.length, localStorage.getItem('inkplane.services')], [1, null])
  button('연결', box).click()
  await settle()
  assert.deepEqual([/https:\/\/api\.openai\.com에 전송/.test(texts[1]), isLoaded, JSON.parse(localStorage.getItem('inkplane.services')).ai.reaches, sessionStorage.getItem('inkplane.connect')], [true, true, ['https://api.openai.com'], 'model'])
  box.close?.()
  send(box, 'close', {})
  const { resumeConnect } = await load('connect')
  resumeConnect(() => {}, () => {})
  assert.match(w.said.at(-1), /모델을 고르세요/)
  button('서비스 연결 끊기', page.querySelector('dialog')).click()
  assert.deepEqual(JSON.parse(localStorage.getItem('inkplane.services')), {})
  for (const one of page.querySelectorAll('dialog')) send(one, 'close', {})
  calm('connecting')
})

test('a request is written, watched, undone, done again and kept', async () => {
  const { way, context, sees } = connection, url = 'https://api.openai.com/v1', model = 'gpt-test'
  globalThis.REACHES = ['https://api.openai.com']
  keepService('ai', { url, way, model, context, sees })
  asked.files = () => [new MemoryFile([Uint8Array.from(atob('iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg=='), c => c.charCodeAt(0))], '점.png', { type: 'image/png' })]
  button('이미지 첨부', chat()).click()
  await settle()
  assert.equal(chat().querySelectorAll('.chips img').length, 1, [...w.errors, ...w.said].join('\n'))
  const { asked: requests, answers } = modelService([{ text: '**카드**를 만듭니다.\n\n- `하나`\n- 둘\n\n```js\na < b\n```', ...use('create_node', { type: 'FRAME', name: '새 카드', width: 20, height: 20 }) }, { text: '<b>끝</b>' }])
  const check = chat().querySelector('.review')
  assert.ok(check)
  check.checked = true
  const before = (await ask('inspect_design', {})).total
  write('카드를 만들어 줘')
  enter({ isComposing: true })
  assert.equal(input().value, '카드를 만들어 줘')
  const previous = globalThis.REACHES, prompts = []
  sessionStorage.removeItem('inkplane.ai.transfer')
  keepService('ai', { ...connection, url, model })
  asked.confirm = text => { prompts.push(text); return false }
  enter()
  await settle()
  assert.deepEqual([requests.length, input().value, chat().querySelectorAll('.chips img').length], [0, '카드를 만들어 줘', 1])
  assert.match(prompts[0], /이전 대화.*문서.*이미지.*api.openai.com/)
  globalThis.REACHES = previous
  keepService('ai', { url, way, model, context, sees })
  asked.confirm = () => true
  enter()
  await over()
  const after = (await ask('inspect_design', {})).total
  assert.ok(log().textContent.includes(`페이지 검사 결과 ${before}개 → ${after}개`))
  check.checked = false
  const content = requests[0].body.messages[1].content
  assert.match(content[0].text, /^카드를 만들어 줘\n\n<context>\nDocument ".+", page ".+" \(.+\)\.\nSelected: nothing\n<\/context>\nAttached picture: fills \[\{"type": "IMAGE", "image": "\w+"\}\], 1×1$/)
  assert.equal(content[1].type, 'image_url')
  assert.deepEqual([log().querySelector('strong').textContent, log().querySelectorAll('li').length, log().querySelector('pre').textContent, log().querySelectorAll('b').length], ['카드', 2, 'a < b', 0])
  assert.match(log().textContent, /<b>끝<\/b>/)
  // The end stays in sight until somebody moves up, and the button leads back to it.
  const down = button('맨 아래로', chat()), place = async scrollTop => { log().scrollTop = scrollTop; send(log(), 'scroll', {}); log().scrollHeight += 100; send(input(), 'input', {}); await wait(40); return [log().scrollTop, down.hidden] }
  log().scrollHeight = 2000
  assert.deepEqual([await place(1300), await place(1395), await place(1495), await place(1490)], [[2100, true], [1395, false], [2300, true], [1490, false]])
  down.click()
  assert.deepEqual([log().scrollTop, down.hidden, page.activeElement === log()], [2400, true, true])
  // The first step of a wheel is smaller than anybody sees.
  send(log(), 'wheel', { deltaY: -3 })
  log().scrollHeight = 3101
  assert.deepEqual(await place(2400), [2400, false])
  const copied = []
  navigator.clipboard.writeText = async text => { copied.push(text) }
  button('답변 복사', log()).click(); await settle()
  assert.match(copied[0], /^\*\*카드\*\*를 만듭니다\.[^]*\n\n<b>끝<\/b>$/)
  const tool = log().querySelector('details')
  tool.open = true
  send(tool, 'toggle', {})
  assert.match(tool.textContent, /레이어 만들기[\s\S]*새 카드/)
  const count = async () => (await ask('query_nodes', { name: '새 카드' })).total
  button('변경 되돌리기', log()).click(); await settle()
  assert.equal(await count(), 0)
  assert.doesNotMatch(log().textContent, /페이지 검사 결과/)
  button('다시 적용', log()).click(); await settle()
  assert.equal(await count(), 1)
  button('바뀐 레이어 보기', log()).click(); await settle()
  assert.equal(state.selection.length, 1)
  assert.match(chat().textContent, /선택한 레이어 1개를 함께/)
  // After a change of the person the buttons would take back theirs.
  await ask('update_node', { ids: state.selection, set: { name: '내 카드' } }); await settle()
  assert.equal(button('변경 되돌리기', log()), undefined)
  answers.push(Response.json({ error: 'no' }, { status: 400 }), { text: '됐습니다.' })
  button('계획만', chat()).click()
  write('이름은?')
  button('보내기', chat()).click()
  await over()
  assert.match(log().textContent, /거절했습니다\(400\): no/)
  button('다시 시도', log()).click()
  await over()
  assert.match(requests.at(-1).body.messages[0].content, /only read now/)
  assert.match(requests.at(-1).body.messages.at(-1).content, /Selected: FRAME "내 카드" \(/)
  assert.match(log().textContent, /됐습니다/)
  button('계획만', chat()).click()
  check.checked = true
  answers.push(use('update_node', { ids: state.selection, set: { fills: '#ff0000' } }), { text: '색 변경' })
  write('빨간색으로'); enter(); await over()
  const previews = log().querySelectorAll('.comparison img')
  assert.equal(previews.length, 2)
  const sources = previews.map(img => img.getAttribute('src') ?? img.src)
  for (const src of sources) assert.match(src, /^data:image\/png;base64,/)
  assert.notEqual(sources[0], sources[1])
  check.checked = false
  calm('a request')
})

test('a new chat drops pictures from the previous chat, including pending reads', async () => {
  button('이미지 첨부', chat()).click()
  await settle()
  assert.equal(chat().querySelectorAll('.chips img').length, 1)
  const image = asked.files()[0]
  let release
  const delayed = new Promise(resolve => { release = resolve })
  send(input(), 'paste', { clipboardData: { files: [{ type: image.type, arrayBuffer: () => delayed }] } })
  button('새 대화', chat()).click()
  release(await image.arrayBuffer())
  await settle()
  assert.equal(chat().querySelectorAll('.chips img').length, 0)
  button('이전 대화', chat()).click(); await settle()
  await pickItem('카드를 만들어 줘')
})

test('a request is stopped and steered, and talks stay with their document', async () => {
  const { answers, asked: requests } = modelService([{ text: '오래 걸립니다.', waits: true }])
  write('길게')
  enter()
  keepService('ai', { ...connection, url: 'https://api.openai.com/v1', model: 'gpt-other' })
  write('다른 연결의 글')
  enter()
  await wait(60)
  assert.equal(input().value, '다른 연결의 글')
  write('다음 요청')
  enter()
  await settle()
  assert.equal(input().value, '다음 요청')
  assert.equal(log().querySelector('.waiting'), null)
  keepService('ai', { ...connection, url: 'https://api.openai.com/v1', model: 'gpt-test' })
  assert.ok(button('보내기', chat()))
  assert.equal(button('멈추기', chat()).hidden, false)
  button('멈추기', chat()).click()
  await over()
  assert.equal(button('멈추기', chat()).hidden, true)
  assert.equal(input().value, '다음 요청')
  write('')
  assert.match(log().textContent, /작업을 멈췄습니다/)
  answers.push(async () => { await wait(80); return use('get_document') }, { text: '둘 다 했습니다.' })
  button('계속', log()).click()
  await wait(40)
  write('이것도')
  enter()
  await wait(20)
  assert.match(log().textContent, /다음 단계에서 전달/)
  // It is seen at once, though the model does not know it yet.
  assert.equal(log().querySelector('.waiting').textContent, '이것도')
  assert.match(log().querySelector('.thinking').textContent, /생각하는 중…\d초/)
  await over()
  assert.equal(log().querySelector('.waiting'), null)
  assert.match(requests.at(-1).body.messages.at(-1).content, /^이것도/)
  const length = log().children.length
  button('새 대화', chat()).click(); await settle()
  assert.match(log().textContent, /로그인 화면을 만들어 줘/)
  button('이전 대화', chat()).click(); await settle()
  await pickItem('카드를 만들어 줘')
  assert.equal(log().children.length, length)
  const { file } = await load('files')
  const { id } = file
  answers.push({ text: '다른 문서로', waits: true })
  write('문서 바꾸기'); enter(); await wait(60)
  await commandNamed('새 문서').action(); await settle()
  assert.notEqual(file.id, id)
  assert.match(log().textContent, /로그인 화면을 만들어 줘/)
  button('이전 대화', chat()).click(); await settle()
  assert.match(page.querySelector('.menu').textContent, /이전 대화가 없습니다/)
  page.querySelector('.menu').remove()
  const { showTab, tabOf } = await load('tabs')
  await showTab(tabOf(id)); await settle(); await wait(60)
  assert.match(log().textContent, /문서 바꾸기/)
  button('이전 대화', chat()).click(); await settle()
  await pickItem('이 대화 지우기')
  const { keptTalks } = await load('copies')
  assert.deepEqual(await keptTalks(id), [])
  key('KeyJ', { metaKey: true }); await settle()
  calm('talks')
})

test('saved providers cannot bypass GPT-only chat', async () => {
  const { connection: current } = await load('connect')
  for (const old of [{way:'claude'}, connection, { ...connection, url:'https://api.openai.com/v1', model:'other' }]) {
    keepService('ai', old)
    assert.equal(current(), null)
  }
  keepService('ai', null)
})
