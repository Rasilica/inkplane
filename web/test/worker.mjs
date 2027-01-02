// The page's side of the engine with its real worker, whose pictures have no pixels.
import { readFileSync } from 'node:fs'
import vm from 'node:vm'
import { load } from './modules.mjs'

const root = new URL('../../', import.meta.url), read = path => readFileSync(new URL(path, root))

class Canvas {
  constructor(width, height) { Object.assign(this, { width, height }) }
  getContext() { return { putImageData() {} } }
  transferToImageBitmap() { return { width: this.width, height: this.height, close() {} } }
}
class Picture { constructor(data, width, height) { Object.assign(this, { data, width, height }) } }

/** A file on disk, which can be written over or removed while it is open. */
export class DiskFile {
  constructor(bytes, name = 'a.inkplane', lastModified = 1) { Object.assign(this, { bytes: new Uint8Array(bytes), name, lastModified, isGone: false }) }
  get size() { return this.bytes.length }
  slice(from, to) { return { read: () => { if (this.isGone) throw Error('NotReadableError'); return this.bytes.slice(from, to).buffer } } }
}
/** WebKit lets no worker of a page on disk read files. */
export const disk = { isBlind: false }
export class Reader { readAsArrayBuffer(part) { if (disk.isBlind) throw Error('NotReadableError'); return part.read ? part.read() : part.bytes.slice().buffer } }

const known = part => part instanceof MemoryBlob ? part.bytes : typeof part === 'string' ? new TextEncoder().encode(part) : ArrayBuffer.isView(part) ? new Uint8Array(part.buffer, part.byteOffset, part.byteLength) : part instanceof Blob ? null : new Uint8Array(part)

/** A blob that a worker can read at once, which Node has none of. */
export class MemoryBlob extends Blob {
  constructor(parts = [], options) { super(parts, options); const all = parts.map(known); this.bytes = all.includes(null) ? null : new Uint8Array(Buffer.concat(all)) }
  slice(from, to, type) { return new MemoryBlob([this.bytes.subarray(from, to)], { type }) }
}
export class MemoryFile extends MemoryBlob { constructor(parts, name, options = {}) { super(parts, options); Object.assign(this, { name, lastModified: options.lastModified ?? 1 }) } }

/** Messages arrive later and one at a time, as they do in a browser. */
class Threads {
  constructor() {
    Threads.last = this
    const answer = data => setTimeout(() => this.onmessage?.({ data }))
    this.inside = vm.createContext({
      WebAssembly, TextEncoder, TextDecoder, Uint8Array, Uint32Array, Uint8ClampedArray, DataView, Blob: MemoryBlob, performance, setTimeout, console,
      FileReaderSync: Reader, OffscreenCanvas: Canvas, ImageData: Picture, postMessage: answer,
    })
    vm.runInContext(read('web/app/worker.js').toString(), this.inside)
    this.queue = Promise.resolve()
  }
  postMessage(data) { this.queue = this.queue.then(() => new Promise(done => setTimeout(done))).then(() => this.inside.onmessage({ data })) }
  terminate() { this.inside.onmessage = () => {} }
}

/** Start the engine, or with `only` leave that to the window and give the class of its workers. */
export async function startPage(only = false) {
  globalThis.Worker = Threads
  if (only) return Threads
  const link = await load('link')
  const module = await WebAssembly.compile(read('engine/target/inkplane-engine.wasm'))
  await link.startEngine('', module, ['Inter', 'NotoSansKR'].map(font))
  return link
}
export const font = name => read(`engine/assets/fonts/${name}.ttf`)
