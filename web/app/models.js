// Talking to language models, in the two ways nearly all services understand, and in that of Ollama,
// which can be told how much of a talk to read. A talk is a list of
// messages: `{ role: 'user', text, images }` and `{ role: 'assistant', blocks }`. A block is a
// text, or a tool the model wants to use with the result it got.
import { t } from './dom.js'
import { reach } from './services.js'

const MOST_TOKENS = 16000

/** The JSON of each event a service sends, as they come: on lines that begin with `data:`, or alone. */
export async function* eventsOf(body) {
  const reader = body.getReader(), decoder = new TextDecoder()
  let rest = ''
  for (;;) {
    const { value, done } = await reader.read()
    rest += done ? decoder.decode() + '\n' : decoder.decode(value, { stream: true })
    const lines = rest.split(/\r?\n/)
    rest = lines.pop()
    for (const line of lines) {
      const data = line.startsWith('data:') ? line.slice(5).trim() : line.startsWith('{') ? line : ''
      if (data && data !== '[DONE]') yield JSON.parse(data)
    }
    if (done) return
  }
}

const NO_RESULT = { text: 'The person stopped this before it was done.', isError: true }
const resultOf = block => block.result ?? NO_RESULT
const isSaid = message => message.role === 'user' || message.blocks.some(block => block.type !== 'text' || block.text)
/** Arguments arrive as text in pieces, which may have been cut off. */
function argumentsOf(text) {
  try { const value = JSON.parse(text || '{}'); return value && typeof value === 'object' ? value : {} } catch { return null }
}
const toolOf = (id, name) => ({ type: 'tool', id, name, text: '', input: {} })
const finished = blocks => blocks.filter(Boolean).map(block => block.type !== 'tool' ? block : { ...block, input: argumentsOf(block.text) ?? {}, isCut: argumentsOf(block.text) === null })

// ── Chat completions, which most services and local servers offer ────────

const picture = ({ type, data }) => ({ type: 'image_url', image_url: { url: `data:${type};base64,${data}` } })

function asCompletions(message, sees) {
  if (message.role === 'user') return [{ role: 'user', content: sees && message.images?.length ? [{ type: 'text', text: message.text }, ...message.images.map(picture)] : message.text }]
  const text = message.blocks.filter(b => b.type === 'text').map(b => b.text).join('\n\n'), tools = message.blocks.filter(b => b.type === 'tool'), seen = tools.map(b => resultOf(b).image).filter(Boolean)
  return [
    { role: 'assistant', content: text || null, ...tools.length ? { tool_calls: tools.map(b => ({ id: b.id, type: 'function', function: { name: b.name, arguments: JSON.stringify(b.input) } })) } : {} },
    ...tools.map(b => ({ role: 'tool', tool_call_id: b.id, content: resultOf(b).text })),
    // A tool answers with text only here, so its pictures follow as a message.
    ...sees && seen.length ? [{ role: 'user', content: [{ type: 'text', text: 'Pictures from the tools above.' }, ...seen.map(picture)] }] : [],
  ]
}

const completions = {
  url: base => base + '/chat/completions',
  headers: key => key ? { authorization: 'Bearer ' + key } : {},
  body: ({ model, sees }, { system, messages, tools }) => ({
    model, stream: true, stream_options: { include_usage: true }, messages: [{ role: 'system', content: system }, ...messages.flatMap(one => asCompletions(one, sees))],
    ...tools.length ? { tools: tools.map(({ name, about, schema }) => ({ type: 'function', function: { name, description: about, parameters: schema } })) } : {},
  }),
  take(event, out) {
    if (event.usage) out.tokens = (event.usage.prompt_tokens ?? 0) + (event.usage.completion_tokens ?? 0)
    const [choice] = event.choices ?? []
    if (!choice) return
    if (choice.finish_reason) out.stop = choice.finish_reason === 'length' ? 'length' : 'end'
    const { content, tool_calls: calls } = choice.delta ?? {}
    if (content) {
      if (out.blocks.at(-1)?.type !== 'text') out.blocks.push({ type: 'text', text: '' })
      out.blocks.at(-1).text += content
    }
    for (const { index = 0, id, function: part } of calls ?? []) {
      out.calls[index] ??= out.blocks[out.blocks.push(toolOf(id ?? crypto.randomUUID(), '')) - 1]
      const block = out.calls[index]
      if (part?.name) block.name ||= part.name
      block.text += part?.arguments ?? ''
    }
  },
}

// ── Messages, as Anthropic has them ──────────────────────────────────────

const source = ({ type, data }) => ({ type: 'image', source: { type: 'base64', media_type: type, data } })

function asMessages(message, sees) {
  if (message.role === 'user') return [{ role: 'user', content: [...sees ? (message.images ?? []).map(source) : [], { type: 'text', text: message.text }] }]
  const tools = message.blocks.filter(b => b.type === 'tool')
  const result = block => { const { text, image, isError } = resultOf(block); return { type: 'tool_result', tool_use_id: block.id, ...isError ? { is_error: true } : {}, content: [{ type: 'text', text }, ...sees && image ? [source(image)] : []] } }
  return [
    { role: 'assistant', content: message.blocks.filter(b => b.type !== 'text' || b.text).map(b => b.type === 'tool' ? { type: 'tool_use', id: b.id, name: b.name, input: b.input } : b.type === 'text' ? { type: 'text', text: b.text } : b.raw) },
    ...tools.length ? [{ role: 'user', content: tools.map(result) }] : [],
  ]
}

/** Two messages of the same side become one, and the last is marked so that the service keeps what came before. */
function joined(messages) {
  const out = []
  for (const { role, content } of messages) {
    if (out.at(-1)?.role === role) out.at(-1).content = [...out.at(-1).content, ...content]
    else out.push({ role, content })
  }
  return out.map((message, i) => i < out.length - 1 ? message : { ...message, content: message.content.map((part, j) => j < message.content.length - 1 ? part : { ...part, cache_control: { type: 'ephemeral' } }) })
}

const messages = {
  url: base => (/\/v1$/.test(base) ? base : base + '/v1') + '/messages',
  headers: key => ({ ...key ? { 'x-api-key': key } : {}, 'anthropic-version': '2023-06-01', 'anthropic-dangerous-direct-browser-access': 'true' }),
  body: ({ model, sees }, { system, messages, tools }) => ({
    model, stream: true, max_tokens: MOST_TOKENS, system: [{ type: 'text', text: system, cache_control: { type: 'ephemeral' } }], messages: joined(messages.flatMap(one => asMessages(one, sees))),
    ...tools.length ? { tools: tools.map(({ name, about, schema }) => ({ name, description: about, input_schema: schema })) } : {},
  }),
  take(event, out) {
    const { index, delta } = event, block = out.blocks[index]
    if (event.type === 'message_start') { const { input_tokens: fresh = 0, cache_read_input_tokens: read = 0, cache_creation_input_tokens: made = 0 } = event.message?.usage ?? {}; out.tokens = fresh + read + made }
    else if (event.type === 'content_block_start') { const { type, text = '', id, name } = event.content_block; out.blocks[index] = type === 'text' ? { type, text } : type === 'tool_use' ? toolOf(id, name) : { type: 'other', raw: { ...event.content_block } } }
    else if (delta?.type === 'text_delta') block.text += delta.text
    else if (delta?.type === 'input_json_delta') block.text += delta.partial_json
    // Thoughts go back as they came, or the service refuses what follows.
    else if (delta?.type === 'thinking_delta') block.raw.thinking = (block.raw.thinking ?? '') + delta.thinking
    else if (delta?.type === 'signature_delta') block.raw.signature = (block.raw.signature ?? '') + delta.signature
    else if (event.type === 'message_delta') { out.stop = delta.stop_reason === 'max_tokens' ? 'length' : delta.stop_reason === 'refusal' ? 'refusal' : 'end'; out.tokens += event.usage?.output_tokens ?? 0 }
    else if (event.type === 'error') throw Error(t('서비스가 답변을 중단했습니다: {0}', event.error?.message ?? event.error?.type ?? ''))
  },
}

// ── Ollama ───────────────────────────────────────────────────────────────

function asOllama(message, sees) {
  const seen = (images = []) => sees && images.length ? { images: images.map(one => one.data) } : {}
  if (message.role === 'user') return [{ role: 'user', content: message.text, ...seen(message.images) }]
  const tools = message.blocks.filter(b => b.type === 'tool')
  return [
    { role: 'assistant', content: message.blocks.filter(b => b.type === 'text').map(b => b.text).join('\n\n'), ...tools.length ? { tool_calls: tools.map(b => ({ function: { name: b.name, arguments: b.input } })) } : {} },
    ...tools.map(b => { const { text, image } = resultOf(b); return { role: 'tool', tool_name: b.name, content: text, ...seen(image && [image]) } }),
  ]
}

const ollama = {
  url: base => rootOf(base) + '/api/chat',
  headers: completions.headers,
  body: ({ model, sees, context }, { system, messages, tools }) => ({
    model, stream: true, options: { num_ctx: context }, messages: [{ role: 'system', content: system }, ...messages.flatMap(one => asOllama(one, sees))],
    ...tools.length ? { tools: tools.map(({ name, about, schema }) => ({ type: 'function', function: { name, description: about, parameters: schema } })) } : {},
  }),
  take({ message = {}, done, done_reason: reason, prompt_eval_count: read = 0, eval_count: wrote = 0 }, out) {
    completions.take({ choices: [{ delta: { content: message.content } }] }, out)
    for (const { function: part } of message.tool_calls ?? []) out.blocks.push({ ...toolOf(crypto.randomUUID(), part.name), text: JSON.stringify(part.arguments ?? {}) })
    if (done) Object.assign(out, { stop: reason === 'length' ? 'length' : 'end', tokens: read + wrote })
  },
}
const rootOf = base => base.replace(/\/v1$/, '')

const WAYS = { completions, messages, ollama }

/**
 * Ask a model to go on with a talk. `grow(blocks)` gets the answer while it comes. Gives the
 * blocks, why it ended and how many tokens the talk has now.
 */
export async function answer(connection, talk, { signal, grow = () => {} } = {}) {
  const way = WAYS[connection.way] ?? completions, out = { blocks: [], calls: [], stop: 'end', tokens: 0 }
  const response = await reach(way.url(connection.url), {
    method: 'POST', signal, headers: { 'content-type': 'application/json', ...way.headers(connection.key) },
    body: JSON.stringify(way.body(connection, { ...talk, messages: talk.messages.filter(isSaid) })),
  })
  if (!response.body || !/event-stream|ndjson/.test(response.headers.get('content-type') ?? 'event-stream')) throw Error(t('이 주소의 서버는 답변을 이어서 보내지 않습니다. 주소를 확인해 주세요.'))
  for await (const event of eventsOf(response.body)) {
    if (event.error && event.type !== 'error') throw Error(t('서비스가 답변을 중단했습니다: {0}', event.error.message ?? event.error))
    way.take(event, out)
    grow(out.blocks.filter(Boolean))
  }
  return { blocks: finished(out.blocks), stop: out.stop, tokens: out.tokens }
}

/** Names of the models a service has. */
export async function modelsOf({ url, way, key }) {
  const at = (way === 'completions' ? url : rootOf(url) + '/v1') + '/models'
  const { data } = await (await reach(at, { headers: (WAYS[way] ?? completions).headers(key) })).json()
  return (Array.isArray(data) ? data : []).map(one => one?.id).filter(id => typeof id === 'string').toSorted()
}

/** What a model of Ollama can do, such as `vision` and `tools`. Other services do not tell. */
export async function skillsOf({ url, model, key }) {
  const answer = await reach(rootOf(url) + '/api/show', { method: 'POST', headers: { 'content-type': 'application/json', ...completions.headers(key) }, body: JSON.stringify({ model }) })
  return (await answer.json()).capabilities ?? []
}
