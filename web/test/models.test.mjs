// The two ways of talking to a model, the addresses that may be reached, and the head of the page.
import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import test from 'node:test'
import vm from 'node:vm'
import { modelService } from './model.mjs'

const storage = () => { const all = new Map(); return { getItem: key => all.get(key) ?? null, setItem: (key, value) => all.set(key, String(value)), removeItem: key => all.delete(key) } }
const page = new EventTarget()
Object.assign(globalThis, { localStorage: storage(), sessionStorage: storage(), location: { origin: 'null', search: '' }, document: page, Node: class {} })
const { answer, modelsOf, skillsOf } = await import('../app/models.js')
const { addressOf, isHere, isOpen, isSecretKept, keepService, reach, secretOf, service } = await import('../app/services.js')

const picture = { type: 'image/png', data: 'AAAA' }
const tools = [{ name: 'get_page', about: 'Layers.', schema: { type: 'object', properties: {} } }]
const talk = [
  { role: 'user', text: '무엇이 있나요?', images: [picture] },
  { role: 'assistant', blocks: [{ type: 'text', text: '보겠습니다.' }, { type: 'tool', id: 'a', name: 'get_page', input: { depth: 2 }, result: { text: '{}', image: picture } }, { type: 'tool', id: 'b', name: 'get_page', input: {} }] },
  { role: 'user', text: '계속' },
]
const ask = (connection, messages = talk, more) => answer({ url: 'http://127.0.0.1:1/v1', model: 'small', sees: true, key: 'secret', ...connection }, { system: 'Design.', messages, tools }, more)

test('chat completions: what is sent and what comes back in pieces', async () => {
  const { asked } = modelService([{ text: '두 개 있습니다. 🙂', tools: [{ name: 'get_page', input: { id: '0:1' } }, { name: 'get_page', input: '{"id": "0' }] }]), seen = []
  const out = await ask({ way: 'completions' }, talk, { grow: blocks => seen.push(blocks.length) })
  const [{ url, headers, body }] = asked
  assert.deepEqual([url, headers.authorization, body.model, body.stream], ['http://127.0.0.1:1/v1/chat/completions', 'Bearer secret', 'small', true])
  assert.deepEqual(body.tools, [{ type: 'function', function: { name: 'get_page', description: 'Layers.', parameters: tools[0].schema } }])
  assert.deepEqual(body.messages.map(one => one.role), ['system', 'user', 'assistant', 'tool', 'tool', 'user', 'user'])
  assert.deepEqual(body.messages[1].content[1], { type: 'image_url', image_url: { url: 'data:image/png;base64,AAAA' } })
  assert.deepEqual(body.messages[2].tool_calls[0], { id: 'a', type: 'function', function: { name: 'get_page', arguments: '{"depth":2}' } })
  // A tool that was never run has to be answered all the same.
  assert.deepEqual([body.messages[3].content, body.messages[4].content, body.messages[5].content.length], ['{}', 'The person stopped this before it was done.', 2])
  assert.deepEqual([out.blocks[0], out.stop, out.tokens], [{ type: 'text', text: '두 개 있습니다. 🙂' }, 'end', 120])
  assert.deepEqual(out.blocks.slice(1).map(one => [one.id, one.input, one.isCut]), [['call_get_page0', { id: '0:1' }, false], ['call_get_page1', {}, true]])
  assert.deepEqual([seen[0], seen.at(-1)], [1, 3])
})

test('messages: sides take turns, and thoughts go back as they came', async () => {
  const { asked } = modelService([{ thought: '흠', text: '네', tools: [{ name: 'get_page', input: { depth: 1 } }], tokens: 7 }, { text: '끝', stop: 'max_tokens' }, { stop: 'refusal' }])
  const first = await ask({ way: 'messages', url: 'https://api.example.com' })
  const [{ url, headers, body }] = asked
  assert.deepEqual([url, headers['x-api-key'], headers['anthropic-version'], body.max_tokens > 0], ['https://api.example.com/v1/messages', 'secret', '2023-06-01', true])
  assert.deepEqual(body.messages.map(one => [one.role, ...one.content.map(part => part.type)]), [['user', 'image', 'text'], ['assistant', 'text', 'tool_use', 'tool_use'], ['user', 'tool_result', 'tool_result', 'text']])
  const results = body.messages[2].content
  assert.deepEqual([results[0].content[1].source.data, results[1].is_error, results[2].cache_control], ['AAAA', true, { type: 'ephemeral' }])
  assert.deepEqual(first.blocks[0], { type: 'other', raw: { type: 'thinking', thinking: '흠', signature: 'signed' } })
  assert.deepEqual([first.blocks[2].input, first.stop, first.tokens], [{ depth: 1 }, 'end', 32])
  const next = [...talk, { role: 'assistant', blocks: first.blocks.with(2, { ...first.blocks[2], result: { text: 'ok' } }) }]
  assert.equal((await ask({ way: 'messages', url: 'https://api.example.com/v1', sees: false }, next)).stop, 'length')
  assert.deepEqual(asked[1].body.messages.at(-2).content[0], { type: 'thinking', thinking: '흠', signature: 'signed' })
  assert.doesNotMatch(JSON.stringify(asked[1].body), /AAAA/)
  assert.equal((await ask({ way: 'messages' })).stop, 'refusal')
})

test('Ollama is told how much to read, and gives its tools whole', async () => {
  const { asked } = modelService([{ thought: '음', text: '네', tools: [{ name: 'get_page', input: { depth: 1 } }] }, { text: '끝', stop: 'length' }])
  const out = await ask({ way: 'ollama', url: 'http://127.0.0.1:1/v1', context: 32000, key: '' }), [{ url, headers, body }] = asked
  assert.deepEqual([url, headers.authorization, body.options, body.tools.length], ['http://127.0.0.1:1/api/chat', undefined, { num_ctx: 32000 }, 1])
  assert.deepEqual(body.messages.map(one => one.role), ['system', 'user', 'assistant', 'tool', 'tool', 'user'])
  assert.deepEqual([body.messages[1].images, body.messages[2].tool_calls[0], body.messages[3]], [['AAAA'], { function: { name: 'get_page', arguments: { depth: 2 } } }, { role: 'tool', tool_name: 'get_page', content: '{}', images: ['AAAA'] }])
  assert.deepEqual([out.blocks.map(one => one.type), out.blocks[1].input, out.stop, out.tokens], [['text', 'tool'], { depth: 1 }, 'end', 120])
  assert.equal((await ask({ way: 'ollama', sees: false })).stop, 'length')
  assert.doesNotMatch(JSON.stringify(asked[1].body), /AAAA/)
  assert.deepEqual(await skillsOf({ url: 'http://127.0.0.1:1', model: 'large' }), ['completion', 'vision', 'tools'])
  assert.deepEqual(await modelsOf({ url: 'http://127.0.0.1:1', way: 'ollama' }), ['large', 'small'])
})

test('what a service refuses is told in its words', async () => {
  const stream = text => new Response(text, { headers: { 'content-type': 'text/event-stream' } })
  const { answers } = modelService([Response.json({ error: { message: 'no such model' } }, { status: 404 }), new Response('<html>', { headers: { 'content-type': 'text/html' } }), stream('data: {"error":{"message":"overloaded"}}\n\n'), stream('data: {"type":"error","error":{"type":"overloaded_error"}}\n\n')])
  await assert.rejects(ask({}), error => error.status === 404 && /거절했습니다\(404\): no such model/.test(error.message))
  await assert.rejects(ask({}), /이어서 보내지 않습니다/)
  await assert.rejects(ask({}), /중단했습니다: overloaded/)
  await assert.rejects(ask({ way: 'messages' }), /중단했습니다: overloaded_error/)
  answers.push(() => { throw TypeError('Failed to fetch') }, () => { page.dispatchEvent(Object.assign(new Event('securitypolicyviolation'), { blockedURI: 'https://api.example.com/v1' })); throw TypeError('Failed to fetch') })
  await assert.rejects(reach('https://api.example.com/v1/x'), /연결하지 못했습니다.*CORS/)
  await assert.rejects(reach('https://api.example.com/v1/x'), /보안 정책이 https:\/\/api\.example\.com 연결을 막았습니다/)
  location.protocol = 'file:'
  answers.push(() => { throw TypeError('Failed to fetch') })
  await assert.rejects(reach('http://127.0.0.1:1/x'), /inkplane live/)
  answers.push(() => { throw new DOMException('stopped', 'AbortError') })
  await assert.rejects(ask({}, talk, { signal: AbortSignal.abort() }), { name: 'AbortError' })
  assert.deepEqual(await modelsOf({ url: 'http://127.0.0.1:1', way: 'messages', key: 'k' }), ['large', 'small'])
})

test('a service is kept with its origin, and its key apart from it', () => {
  assert.equal(addressOf(' https://API.example.com/v1/ '), 'https://api.example.com/v1')
  for (const wrong of ['api.example.com', 'ftp://example.com', 'https://me@example.com', 'http://[::1]:80', 'https://a.com;script-src', '']) assert.throws(() => addressOf(wrong), /https:\/\//, wrong)
  assert.deepEqual([isHere('http://localhost:11434/v1'), isHere('http://localhost.example.com'), isOpen('http://127.0.0.1:9'), isOpen('https://api.example.com')], [true, false, true, false])
  keepService('ai', { url: 'https://api.example.com/v1', model: 'small' }, { secret: 'k' })
  assert.deepEqual([service('ai').reaches, secretOf('ai'), isSecretKept('ai'), localStorage.getItem('inkplane.services').includes('"k"')], [['https://api.example.com'], 'k', false, false])
  keepService('ai', { url: 'https://api.example.com/v1' }, { secret: 'k', keeps: true })
  assert.deepEqual([isSecretKept('ai'), sessionStorage.getItem('inkplane.key.ai')], [true, null])
  globalThis.REACHES = ['https://api.example.com']
  assert.equal(isOpen('https://api.example.com/v2'), true)
  keepService('ai', null)
  assert.deepEqual([service('ai'), secretOf('ai')], [null, ''])
  localStorage.setItem('inkplane.services', '[1')
  assert.equal(service('ai'), null)
})

test('the page reaches this computer, and only the addresses somebody entered', () => {
  const html = readFileSync(new URL('../app/index.html', import.meta.url), 'utf8'), head = html.slice(0, html.indexOf('<body>'))
  const [, script] = /<script>([\s\S]*?)<\/script>/.exec(head), policy = /http-equiv="Content-Security-Policy" content="([^"]*)"/.exec(head)[1]
  assert.ok(head.indexOf('http-equiv') < head.indexOf('<script>'))
  for (const part of ["default-src 'none'", "form-action 'none'", "base-uri 'none'", 'img-src blob: data:']) assert.ok(policy.includes(part), part)
  const reached = kept => {
    const added = [], window = {}
    vm.runInNewContext(script, { window, localStorage: { getItem() { if (kept === 'barred') throw Error('denied'); return kept } }, document: { createElement: () => ({}), head: { append: el => added.push(el) } } })
    assert.equal(added[0].httpEquiv, 'Content-Security-Policy')
    return [added[0].content.split(' ').filter(one => !/127\.0\.0\.1|localhost|^(connect-src|'self'|data:|blob:)$/.test(one)), [...window.REACHES]]
  }
  for (const kept of [null, 'barred', '{', '[]', '7', '{"ai":null}', '{"ai":{"reaches":"https://a.com"}}'.replace('"https://a.com"', '[7, "*", "https://a.com; script-src *", "https://a.com/x", "data:"]')]) assert.deepEqual(reached(kept), [[], []], String(kept))
  assert.deepEqual(reached(JSON.stringify({ ai: { reaches: ['https://api.example.com'] }, photos: { reaches: ['http://10.0.0.2:8080'] } })), [['https://api.example.com', 'http://10.0.0.2:8080'], ['https://api.example.com', 'http://10.0.0.2:8080']])
})
