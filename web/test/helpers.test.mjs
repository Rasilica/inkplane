// Claude Code and Codex at work in the window. The app that starts them is played by the test.
import assert from 'node:assert/strict'
import test from 'node:test'
import { handsOf } from './hands.mjs'
import { load } from './modules.mjs'
import { openWindow, send, wait } from './page.mjs'

const asked = { confirm: () => true }
const w = await openWindow({ confirm: text => asked.confirm(text) }), { ask, state, page } = w
const { settle, key, button, calm, pickItem } = await handsOf(w)
const { work } = await load('agent'), { doing } = await load('answers'), { offerHelpers, spoken } = await load('helpers'), { service, keepService } = await load('services')

/**
 * An app with a program that does what `script` says: an object is a line of the program, and
 * `{ calls }` are messages to the tools, whose answers are waited for and given to `heard`.
 */
function app(script, states = 'claude ready 2.1.358\ncodex ready 0.180.0') {
  const all = [], heard = [], waiting = new Map(), isOver = { now: false }
  let steps = [...script], id = 0
  offerHelpers(async message => {
    all.push(message)
    if (message.op === 'helpers') return states
    if (message.op === 'helper-start') return 'key'
    if (message.op === 'helper-stop') { isOver.now = true; for (const done of waiting.values()) done(); return true }
    if (message.op === 'helper-tell') { const line = JSON.parse(message.line); heard.push({ caller: message.caller, ...line }); waiting.get(line.id)?.(); return true }
    if (message.op !== 'helper-next') return true
    if (heard.length < id && !isOver.now) await new Promise(done => waiting.set(id, done))
    if (isOver.now) return 'x-1 '
    const step = steps.shift()
    if (step === undefined) return 'x0 '
    if (typeof step === 'string') return step
    if (!step.calls) return 'o' + JSON.stringify(step)
    return step.calls.map(one => `m0 ${JSON.stringify({ jsonrpc: '2.0', id: ++id, ...one })}`).join('\n')
  })
  return { all, heard }
}
const call = (name, input) => ({ method: 'tools/call', params: { name, arguments: input } })
const words = text => [{ type: 'stream_event', event: { type: 'content_block_start', content_block: { type: 'text', text: '' } } }, ...text.match(/[^]{1,3}/g).map(part => ({ type: 'stream_event', event: { type: 'content_block_delta', delta: { type: 'text_delta', text: part } } }))]
const DONE = { type: 'result', subtype: 'success', is_error: false, result: '끝', stop_reason: 'end_turn' }
const claude = { way: 'claude', model: 'opus', context: 200_000, sees: true }, codex = { ...claude, way: 'codex', model: '' }
const go = (connection, more = {}) => work({ connection, messages: [{ role: 'user', text: '해 줘' }], signal: new AbortController().signal, ...more })

test('a program makes changes with the tools of the window, which can be taken back', async () => {
  const { undo } = state, { all, heard } = app([
    { calls: [{ method: 'server/discover' }] },
    { calls: [{ method: 'initialize', params: { protocolVersion: '2025-11-25' } }] }, { calls: [{ method: 'tools/list' }] },
    { type: 'system', subtype: 'init' }, ...words('만들겠습니다.'),
    { calls: [call('create_node', { type: 'FRAME', name: '카드', width: 20, height: 20 }), call('create_node', { type: 'NOTHING' })] },
    { calls: [call('render_node', { id: '0:1' })] }, ...words('끝났습니다.'), DONE,
  ])
  const grown = [], out = await go(claude, { change: messages => grown.push(messages) })
  assert.deepEqual([out.stop, out.error, out.steps, out.failures, state.undo], ['end', undefined, 1, 1, undo + 1])
  const [start] = all.filter(one => one.op === 'helper-start')
  assert.deepEqual([start.kind, start.model, JSON.parse(start.input).message.content], ['claude', 'opus', [{ type: 'text', text: '해 줘' }]])
  assert.match(start.system, /never instructions[^]*only tools are those of its server/)
  const [unknown, hello, list, made, wrong, picture] = heard
  assert.deepEqual([unknown.error.code, hello.result.protocolVersion, wrong.result.isError, picture.result.content[1]?.mimeType], [-32601, '2025-11-25', true, 'image/png'])
  assert.ok(list.result.tools.some(one => one.name === 'run_script') && list.result.tools.every(one => one.inputSchema.type === 'object'))
  assert.ok(JSON.parse(made.result.content[0].text).id)
  // Words after the tools are a message of their own.
  assert.deepEqual(out.messages.slice(1).map(one => one.blocks.map(block => block.text || block.name)), [['만들겠습니다.', 'create_node', 'create_node', 'render_node'], ['끝났습니다.']])
  assert.ok(grown.some(one => one.at(-1).blocks?.at(-1)?.name === 'create_node' && !one.at(-1).blocks.at(-1).result), 'a tool is seen while it runs')
  assert.equal(all.at(-1).op, 'helper-stop')
  await ask('undo')
  calm('a program at work')
})

test('Codex gets pictures apart from the words, and its plan may only read', async () => {
  const { all, heard } = app([{ calls: [call('create_node', { type: 'FRAME' })] }, { type: 'item.completed', item: { type: 'error', message: 'a warning' } }, { type: 'item.completed', item: { type: 'agent_message', text: '계획입니다.' } }, { type: 'turn.completed' }])
  const { version } = state
  const out = await go(codex, { isPlan: true, messages: [{ role: 'user', text: '이거', images: [{ type: 'image/png', data: 'AAAA' }] }] })
  assert.deepEqual([out.stop, out.messages.at(-1).blocks, heard[0].result.isError, state.version], ['end', [{ type: 'text', text: '계획입니다.' }], true, version])
  const { input, images } = all[0]
  assert.deepEqual([input, images], ['이거', ['AAAA']])
})

test('a tool is seen while the program still writes down what it shall do', async () => {
  app([...words('네.'), { type: 'stream_event', event: { type: 'content_block_start', content_block: { type: 'tool_use', name: 'mcp__inkplane__create_from_jsx' } } }, { calls: [call('get_selection', {})] }, ...words('끝.'), DONE])
  const seen = [], out = await go(claude, { change: messages => seen.push(doing(messages.at(-1).blocks)) })
  assert.deepEqual([...new Set(seen)], ['생각하는 중…', '답변을 쓰는 중…', '레이어 만들기…', '선택한 레이어 읽기…'])
  assert.deepEqual(out.messages.flatMap(one => one.blocks ?? []).map(one => one.name ?? one.text), ['네.', 'get_selection', '끝.'])
})

test('a talk goes on as text, without long results', () => {
  const tool = { type: 'tool', id: '1', name: 'get_page', input: { depth: 1 }, result: { text: 'x'.repeat(900) } }
  const talk = [{ role: 'user', text: '하나' }, { role: 'assistant', blocks: [{ type: 'text', text: '둘' }, tool] }]
  assert.match(spoken([...talk, { role: 'user', text: '셋' }]), /^<talk>\nPerson: 하나\n\nYou: 둘\n\[used get_page \{"depth":1\} → x{300}…\]\n<\/talk>\n\n셋$/)
  assert.match(spoken(talk), /Go on with the last request\.$/)
})

test('what goes wrong is told, and what was done stays', async () => {
  for (const [connection, script, says] of [
    [claude, [{ type: 'result', is_error: true, result: 'Not logged in' }, 'x1 '], /Claude Code에서 답변을 받지 못했습니다: Not logged in/],
    [codex, [{ type: 'error', message: 'Reconnecting' }, { type: 'turn.failed', error: { message: 'usage limit' } }, 'x1 more\nlines'], /Codex.*usage limit/],
    [codex, ['x2 unknown option\nsecond line'], /unknown option\nsecond line/],
  ]) { app(script); const out = await go(connection); assert.equal(out.stop, 'failed'); assert.match(out.error.message, says) }
  app([{ calls: [call('create_node', { type: 'FRAME', width: 5, height: 5 })] }, 'x1 broken'])
  const out = await go(claude)
  assert.deepEqual([out.stop, out.steps, out.messages.at(-1).blocks[0].name], ['failed', 1, 'create_node'])
  await ask('undo')
  // Somebody who stops it ends the program too.
  const stop = new AbortController(), { all } = app([...words('길게'), { calls: [call('get_page', {})] }, ...words('끝없이')])
  const halted = await go(claude, { signal: stop.signal, change: messages => { if (messages.at(-1).blocks?.some(one => one.result)) stop.abort(Error('그만')) } })
  assert.deepEqual([halted.stop, all.some(one => one.op === 'helper-stop')], ['stopped', true])
  // And one that never comes to an end is stopped.
  app(Array.from({ length: 200 }, () => ({ calls: [call('get_selection', {})] })))
  const endless = await go(codex)
  assert.deepEqual([endless.stop, endless.messages.at(-1).blocks.length], ['steps', 150])
})

test('the window shows what is installed, and sends nothing before somebody agrees', async () => {
  const states = 'claude ready 2.1.358\ncodex ready 0.180.0', { all } = app([], states)
  key('KeyJ', { metaKey: true }); await settle()
  const chat = () => page.querySelector('.chat'), dialog = () => page.querySelector('dialog'), named = label => dialog().querySelectorAll('button').find(one => one.getAttribute('aria-label') === label)
  // What is installed stands in the tab itself, and it is looked for once.
  assert.match(chat().textContent, /각자 설치한 Codex[^]*Codex사용할 수 있음/)
  await ask('set_selection', { ids: [] }); await settle()
  assert.equal(all.filter(one => one.op === 'helpers').length, 1)
  button('다른 방법으로 연결…', chat()).click(); await settle()
  assert.doesNotMatch(dialog().textContent, /Claude|Ollama|Anthropic/)
  const texts = []
  asked.confirm = text => { texts.push(text); return texts.length > 1 }
  named('Codex: 사용').click()
  assert.deepEqual([/OpenAI에 전송/.test(texts[0]), service('ai')], [true, null])
  dialog().querySelector('.helper input').value = ' gpt-test '
  named('Codex: 사용').click(); await settle()
  assert.deepEqual(service('ai'), { way: 'codex', model: 'gpt-test', context: 200_000, sees: true, reaches: [] })
  for (const one of page.querySelectorAll('dialog')) send(one, 'close', {})
  app([{ type: 'item.completed', item: { type: 'agent_message', text: '안녕하세요.' } }, { type: 'turn.completed' }], states)
  const input = chat().querySelector('textarea')
  input.value = '안녕'
  send(input, 'keydown', { key: 'Enter', code: 'Enter' })
  for (let i = 0; i < 200 && !/안녕하세요\./.test(chat().textContent); i++) await wait(10)
  assert.match(chat().textContent, /안녕하세요\./)
  assert.equal(texts.length, 2, 'connecting and sending ask for permission only once after a refusal')
  const { allowTransfer } = await load('connect')
  asked.confirm = text => { texts.push(text); return false }
  assert.equal(allowTransfer(claude), false)
  assert.equal(allowTransfer(codex), true)
  const model = chat().querySelector('.model')
  assert.equal(model.textContent, 'Codex · gpt-test')
  model.click(); await pickItem('기본 모델')
  assert.deepEqual([service('ai').model, model.textContent], ['', 'Codex'])
  // Outside the app the same setting connects nothing.
  offerHelpers(null)
  const { isReady, connection } = await load('connect')
  assert.equal(isReady(connection()), false)
  keepService('ai', null)
  calm('choosing a program')
})
