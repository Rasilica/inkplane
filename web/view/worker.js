// A Blob stays random-access, even for a design with hundreds of megabytes of pictures. A page on disk sends bytes.
const reader = new FileReaderSync(), decoder = new TextDecoder()
let file, wasm, colorSpace
const bytes = () => new Uint8Array(wasm.memory.buffer, wasm.out() >>> 0, wasm.out_len())
const sizeOf = file => file.byteLength ?? file.size
const json = () => JSON.parse(decoder.decode(bytes()))

function read(index, offset, at, len) {
  if (index || offset < 0 || offset + len > sizeOf(file)) return 0
  try {
    const part = file.slice(offset, offset + len), data = part instanceof ArrayBuffer ? part : reader.readAsArrayBuffer(part)
    if (data.byteLength !== len) return 0
    new Uint8Array(wasm.memory.buffer, at >>> 0, len).set(new Uint8Array(data))
    return 1
  } catch { return 0 }
}

async function start(packed) {
  const text = atob(packed), compressed = new Uint8Array(text.length)
  for (let i = 0; i < text.length; i++) compressed[i] = text.charCodeAt(i)
  const stream = new Response(compressed).body.pipeThrough(new DecompressionStream('gzip'))
  const binary = new Response(stream, { headers: { 'Content-Type': 'application/wasm' } })
  wasm = (await WebAssembly.instantiateStreaming(binary, { host: { read } })).instance.exports
}

function report(code) { postMessage({ type: 'error', code }) }

self.onmessage = async ({ data }) => {
  if (data.type === 'open') {
    if (!wasm) {
      try { await start(data.engine) } catch { return report('engine') }
    }
    const before = file
    file = data.file
    if (!wasm.open(sizeOf(file))) { file = before; return report('file') }
    const { pages, wide } = json()
    colorSpace = wide ? 'display-p3' : 'srgb'
    wasm.page(0)
    postMessage({ type: 'opened', pages, index: 0, box: json() })
  } else if (data.type === 'page') {
    if (!wasm.page(data.index)) return report('page')
    postMessage({ type: 'page', index: data.index, box: json() })
  } else if (data.type === 'draw') {
    const { zoom, x, y, width, height } = data
    if (!wasm.draw(zoom, x, y, width, height)) return report('draw')
    const pixels = bytes().slice().buffer
    postMessage({ type: 'frame', pixels, width, height, colorSpace }, [pixels])
  }
}
