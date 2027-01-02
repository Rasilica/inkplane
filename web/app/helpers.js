// Claude Code and Codex, which the person has installed and signed in to. The desktop app starts
// them, and they work with the tools of this window, which reach them as a server of MCP.
import { t } from './dom.js'

/** Their names, and who gets what is sent to them. */
export const HELPERS = { claude: ['Claude Code', 'Anthropic'], codex: ['Codex', 'OpenAI'] }
/** Models that a program knows by a short name, besides the one it takes by itself. */
export const MODELS = { claude: ['fable', 'opus', 'sonnet', 'haiku'], codex: [] }
const VERSIONS = ['2025-11-25', '2025-06-18', '2025-03-26', '2024-11-05']
/** Uses of tools in one request, characters of an older result, and pictures. */
const MOST_CALLS = 150, LONGEST = 300, MOST_PICTURES = 5
const NOTE = `

You run inside the editor. Your only tools are those of its server \`inkplane\`. There is no shell, and there are no files or web pages to read.`

let host = null
/** The desktop app gives a way to ask it. */
export const offerHelpers = ask => { host = ask }
export const canHelp = () => host !== null
export const isHelper = now => !!now && Object.hasOwn(HELPERS, now.way)

/** What there is, by name: `{ state, version }`, where `state` is `missing`, `old`, `signedOut` or `ready`. */
export async function helpers() {
  const lines = (await host({ op: 'helpers' })).split('\n').map(line => line.split(' '))
  return Object.fromEntries(lines.map(([name, state, version]) => [name, { state, version }]))
}
export const openGuide = kind => host({ op: 'helper-guide', kind })
export const openLogin = kind => host({ op: 'helper-login', kind })

// ── What is asked ────────────────────────────────────────────────────────

const cut = text => text.length > LONGEST ? text.slice(0, LONGEST) + '…' : text
const spokenBlock = block => block.type === 'text' ? block.text : block.type === 'tool' ? `[used ${block.name} ${cut(JSON.stringify(block.input))} → ${cut(block.result?.text ?? 'stopped')}]` : ''

/** A talk as one text, as a program remembers nothing between two requests. */
export function spoken(messages) {
  const at = messages.findLastIndex(one => one.role !== 'user') + 1, older = messages.slice(0, at), now = messages.slice(at).map(one => one.text).join('\n\n')
  const before = older.map(one => one.role === 'user' ? `Person: ${one.text}` : `You: ${one.blocks.map(spokenBlock).filter(Boolean).join('\n')}`).join('\n\n')
  return before ? `<talk>\n${before}\n</talk>\n\n${now || 'Go on with the last request.'}` : now
}

const FORMS = {
  claude: (text, images) => ({ input: JSON.stringify({ type: 'user', message: { role: 'user', content: [...images.map(({ type, data }) => ({ type: 'image', source: { type: 'base64', media_type: type, data } })), { type: 'text', text }] } }) }),
  codex: (text, images) => ({ input: text, images: images.map(one => one.data) }),
}

// ── What is answered ─────────────────────────────────────────────────────

const added = (blocks, text) => blocks.at(-1)?.type === 'text' ? blocks.with(-1, { type: 'text', text: blocks.at(-1).text + text }) : [...blocks, { type: 'text', text }]
const STOPS = { max_tokens: 'length', refusal: 'refusal' }

/** How a line of a program changes `{ blocks, next, stop, error, isDone }`. `next` is the tool it is about to use. */
const LINES = {
  claude(out, { type, event, is_error: isError, result, stop_reason: reason }) {
    if (type === 'stream_event' && event.type === 'content_block_start' && event.content_block.type === 'text') return { ...out, next: null, blocks: [...out.blocks, { type: 'text', text: '' }] }
    if (type === 'stream_event' && event.type === 'content_block_start' && event.content_block.type === 'tool_use') return { ...out, next: event.content_block.name.replace(/^mcp__inkplane__/, '') }
    if (type === 'stream_event' && event.delta?.type === 'text_delta') return { ...out, blocks: added(out.blocks, event.delta.text) }
    if (type === 'result') return { ...out, isDone: !isError, stop: STOPS[reason] ?? 'end', error: isError ? result : '' }
    return out
  },
  codex(out, { type, item, error, message }) {
    if (type === 'item.completed' && item.type === 'agent_message') return { ...out, blocks: [...out.blocks, { type: 'text', text: item.text }] }
    if (type === 'turn.completed') return { ...out, isDone: true }
    if (type === 'turn.failed' || type === 'error') return { ...out, error: error?.message ?? message ?? '' }
    return out
  },
}

// ── The tools ────────────────────────────────────────────────────────────

const contentOf = ({ text, image, isError = false }) => ({ content: [{ type: 'text', text }, ...image ? [{ type: 'image', data: image.data, mimeType: image.type }] : []], isError })

/** The answer to a message of MCP other than the use of a tool, or null when none is expected. */
function answered({ id, method, params }, tools) {
  if (id === undefined || !method) return null
  const given = result => ({ jsonrpc: '2.0', id, result })
  if (method === 'initialize') return given({ protocolVersion: VERSIONS.includes(params?.protocolVersion) ? params.protocolVersion : VERSIONS[1], capabilities: { tools: {} }, serverInfo: { name: 'inkplane', version: '1' } })
  if (method === 'ping') return given({})
  if (method === 'tools/list') return given({ tools: tools.map(({ name, about, schema }) => ({ name, description: about, inputSchema: schema })) })
  return { jsonrpc: '2.0', id, error: { code: -32601, message: 'Method not found' } }
}

/** What the app gave at once, as `[mark, text]`. The complaints at the end may have several lines. */
function parts(said) {
  const lines = said.split('\n'), at = lines.findIndex(line => line[0] === 'x')
  return (at < 0 ? lines : [...lines.slice(0, at), lines.slice(at).join('\n')]).map(line => [line[0], line.slice(1)])
}
const read = text => { try { return JSON.parse(text) } catch { return {} } }

/**
 * Let a program go on with a talk until it is done. `use(block)` runs a tool and gives its result.
 * Gives the blocks with their results, and why it ended.
 */
export async function askHelper({ way, model }, { system, messages, tools }, { signal, grow, use }) {
  const images = messages.flatMap(one => one.images ?? []).slice(-MOST_PICTURES)
  const key = await host({ op: 'helper-start', kind: way, model, system: system + NOTE, ...FORMS[way](spoken(messages), images) })
  const stop = () => host({ op: 'helper-stop', key }).catch(() => { /* it has ended */ })
  let out = { blocks: [], next: null, stop: 'end', error: '', isDone: false }, count = 0, failed = null, calls = Promise.resolve()
  const set = now => {
    if (now === out) return
    out = now
    // Writing down what a tool shall do takes a while, in which it is seen already.
    grow(out.next ? [...out.blocks, { type: 'tool', id: 'next', name: out.next, text: '', input: {} }] : out.blocks)
  }

  async function call(caller, { id, params }) {
    if (failed) return
    if (++count > MOST_CALLS) { set({ ...out, stop: 'steps', isDone: true }); failed = 'steps'; stop(); return }
    const block = { type: 'tool', id: crypto.randomUUID(), name: String(params?.name), text: '', input: params?.arguments ?? {} }
    set({ ...out, next: null, blocks: [...out.blocks, block] })
    try {
      const result = await use(block)
      set({ ...out, blocks: out.blocks.map(one => one.id === block.id ? { ...one, result } : one) })
      await host({ op: 'helper-tell', key, caller, line: JSON.stringify({ jsonrpc: '2.0', id, result: contentOf(result) }) })
    } catch (error) { failed ??= error; stop() }
  }

  signal.addEventListener('abort', stop)
  if (signal.aborted) stop()
  try {
    for (let over = false; !over;) {
      for (const [mark, text] of parts(await host({ op: 'helper-next', key }))) {
        if (mark === 'o') set(LINES[way](out, read(text)))
        else if (mark === 'm') {
          const at = text.indexOf(' '), caller = Number(text.slice(0, at)), message = read(text.slice(at + 1))
          // One after the other, as each may change what the next one sees.
          if (message.method === 'tools/call') { calls = calls.then(() => call(caller, message)); continue }
          const line = answered(message, tools)
          if (line) host({ op: 'helper-tell', key, caller, line: JSON.stringify(line) }).catch(console.warn)
        } else if (mark === 'x') { over = true; if (!out.isDone) out = { ...out, error: out.error || text.slice(text.indexOf(' ') + 1) } }
      }
    }
    await calls
  } catch (error) { if (!signal.aborted && !failed) throw error } finally { signal.removeEventListener('abort', stop); stop() }
  signal.throwIfAborted()
  if (failed && failed !== 'steps') throw failed
  if (!out.isDone) throw Error(t('{0}에서 답변을 받지 못했습니다: {1}', HELPERS[way][0], out.error.slice(0, 400) || t('알 수 없는 오류')))
  return { blocks: out.blocks.filter(block => block.type !== 'text' || block.text), stop: out.stop }
}
