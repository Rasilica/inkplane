// The engine without a window, for tests.
import { readFileSync } from 'node:fs'

const root = new URL('../../', import.meta.url)
const encoder = new TextEncoder(), decoder = new TextDecoder()

export async function engine(path = new URL('engine/target/inkplane-engine.wasm', root)) {
  let wasm, saved = [], files = [], crash = ''
  const books = []
  const bytes = (at, length) => new Uint8Array(wasm.memory.buffer, at >>> 0, length)
  const host = {
    dispatch: () => false,
    read(file, offset, at, length) { const from = file < 2 ? files[file] : books[file - 2]; if (offset + length > from.length) return 0; bytes(at, length).set(from.subarray(offset, offset + length)); return 1 },
    write(at, length) { saved.push(bytes(at, length).slice()) },
    crashed(at, length) { crash = decoder.decode(bytes(at, length)) },
  }
  wasm = (await WebAssembly.instantiate(readFileSync(path), { host })).instance.exports
  const give = data => { const at = wasm.input(data.length); bytes(at, data.length).set(data) }
  /** Call an entry point with text or bytes and return its bytes. */
  const call = (name, input = '', ...args) => {
    give(typeof input === 'string' ? encoder.encode(input) : input)
    let ok
    try { ok = wasm[name](...args) } catch (error) { throw Error(crash || String(error)) }
    const out = bytes(wasm.out(), wasm.out_len()).slice()
    if (!ok) throw Error(decoder.decode(out))
    return out
  }
  const sent = bytes => {
    const out = Buffer.from(bytes), parts = []
    for (let at = 0; at < out.length;) { const length = out.readUInt32LE(at); parts.push(new Uint8Array(out.subarray(at + 4, at + 4 + length))); at += 4 + length }
    return { note: JSON.parse(decoder.decode(parts[0])), messages: parts.slice(1) }
  }
  call('start', 'test')
  for (const font of ['Inter', 'NotoSansKR', 'PretendardVariable', 'JetBrainsMono']) call('font', readFileSync(new URL(`engine/assets/fonts/${font}.ttf`, root)))
  return {
    call,
    ask: (name, args) => JSON.parse(decoder.decode(call('ask', name + '\n' + (args === undefined ? '' : JSON.stringify(args))))),
    save() { saved = []; call('save', '', 0); return Buffer.concat(saved) },
    open(data) { files = [data]; call('open', '', data.length, 0) },
    /** Open a library beside the document. */
    openLibrary(name, data) { books.push(data); call('open_library', name, books.length + 1, data.length, 0) },
    /** One step of sharing. Returns its note and messages. */
    share: (name, data = '') => sent(call('share', Buffer.concat([Buffer.from(name + '\n'), data instanceof Uint8Array ? data : encoder.encode(JSON.stringify(data))]))),
    /** Load the shared document as it was at `seq`, on top of `base` when it lacks pictures. */
    load(data, seq, base) { files = [data, base]; return sent(call('share_load', '', data.length, base?.length ?? 0, seq)) },
    memory: () => wasm.memory.buffer.byteLength,
  }
}
