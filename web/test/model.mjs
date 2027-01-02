// A service with a model, as far as the window talks to it. It says what the test wrote down.
const lines = events => events.map(one => `data: ${typeof one === 'string' ? one : JSON.stringify(one)}\n\n`).join('')

/** An answer in the way of chat completions. Arguments come in pieces. */
const asCompletions = ({ text = '', tools = [], stop, tokens = 100 }) => lines([
  ...text ? [...text.matchAll(/[\s\S]{1,7}/g)].map(([content]) => ({ choices: [{ delta: { content } }] })) : [],
  ...tools.flatMap(({ name, input }, index) => {
    const all = typeof input === 'string' ? input : JSON.stringify(input ?? {}), half = all.length >> 1
    return [{ choices: [{ delta: { tool_calls: [{ index, id: 'call_' + name + index, function: { name, arguments: '' } }] } }] }, ...[all.slice(0, half), all.slice(half)].map(part => ({ choices: [{ delta: { tool_calls: [{ index, function: { arguments: part } }] } }] }))]
  }),
  { choices: [{ delta: {}, finish_reason: stop ?? (tools.length ? 'tool_calls' : 'stop') }] }, { choices: [], usage: { prompt_tokens: tokens, completion_tokens: 20 } }, '[DONE]',
])

/** And in the way of messages, with a thought before it. */
const asMessages = ({ text = '', tools = [], stop, tokens = 100, thought }) => {
  const blocks = [
    ...thought ? [[{ type: 'thinking', thinking: '' }, { type: 'thinking_delta', thinking: thought }, { type: 'signature_delta', signature: 'signed' }]] : [],
    ...text ? [[{ type: 'text', text: '' }, { type: 'text_delta', text }]] : [],
    ...tools.map(({ name, input }, i) => [{ type: 'tool_use', id: 'toolu_' + name + i, name, input: {} }, ...JSON.stringify(input ?? {}).match(/[\s\S]{1,9}/g).map(part => ({ type: 'input_json_delta', partial_json: part }))]),
  ]
  return lines([
    { type: 'message_start', message: { usage: { input_tokens: tokens, cache_read_input_tokens: 5 } } }, { type: 'ping' },
    ...blocks.flatMap(([content_block, ...deltas], index) => [{ type: 'content_block_start', index, content_block }, ...deltas.map(delta => ({ type: 'content_block_delta', index, delta })), { type: 'content_block_stop', index }]),
    { type: 'message_delta', delta: { stop_reason: stop ?? (tools.length ? 'tool_use' : 'end_turn') }, usage: { output_tokens: 20 } }, { type: 'message_stop' },
  ])
}

/** And as Ollama says it, where a tool comes whole. */
const asOllama = ({ text = '', tools = [], stop = 'stop', tokens = 100, thought }) => [
  ...thought ? [{ message: { content: '', thinking: thought }, done: false }] : [], ...[...text].map(content => ({ message: { content }, done: false })),
  ...tools.map(({ name, input }) => ({ message: { content: '', tool_calls: [{ function: { name, arguments: input } }] }, done: false })),
  { message: { content: '' }, done: true, done_reason: stop, prompt_eval_count: tokens, eval_count: 20 },
].map(one => JSON.stringify(one) + '\n').join('')

/**
 * Put a service in the place of the network. `answers` holds what it says, one after the other: an
 * answer, a Response, or a function that gets the request. `asked` keeps the requests.
 */
export function modelService(answers = []) {
  const asked = []
  globalThis.fetch = async (url, { body, headers, signal } = {}) => {
    const request = { url, headers, body: body && JSON.parse(body), signal }
    asked.push(request)
    signal?.throwIfAborted()
    if (/\/models$/.test(url)) return Response.json({ data: [{ id: 'small' }, { id: 'large' }] })
    if (/\/api\/show$/.test(url)) return Response.json({ capabilities: asked.at(-1).body.model === 'large' ? ['completion', 'vision', 'tools'] : ['completion'] })
    const next = answers.shift()
    if (next === undefined) throw Error('the model was asked once too often')
    const said = typeof next === 'function' ? await next(request) : next
    if (said instanceof Response) return said
    const bytes = new TextEncoder().encode((url.endsWith('/messages') ? asMessages : url.endsWith('/api/chat') ? asOllama : asCompletions)(said))
    // Pieces end anywhere, also within a letter.
    const pieces = Array.from({ length: Math.ceil(bytes.length / 50) }, (_, i) => bytes.slice(i * 50, i * 50 + 50))
    return new Response(new ReadableStream({
      async pull(stream) {
        if (signal?.aborted) { stream.error(signal.reason); return }
        const piece = pieces.shift()
        if (piece) stream.enqueue(piece); else if (said.waits) await new Promise((_, fail) => signal.addEventListener('abort', () => fail(signal.reason))); else stream.close()
      },
    }), { headers: { 'content-type': url.endsWith('/api/chat') ? 'application/x-ndjson' : 'text/event-stream' } })
  }
  return { asked, answers }
}
