// A page inside the window that has nothing of it, with its worker. Both run their real code.
import vm from 'node:vm'
import { FakeEvent } from './dom.mjs'
import { MemoryBlob } from './worker.mjs'

const urls = new Map()
const common = { Blob: MemoryBlob, URL: { createObjectURL(blob) { const url = `blob:null/${urls.size + 1}`; urls.set(url, new TextDecoder().decode(blob.bytes)); return url } } }

/** The worker of a script. What goes wrong outside of a promise is an error event, as in a browser. */
class Aside {
  constructor(url) {
    const timers = new Set()
    const tell = error => {
      const [, filename, line] = /(blob:null\/\d+):(\d+)/.exec(error.stack) ?? []
      this.onerror?.({ message: `Uncaught ${error.name}: ${error.message}`, filename, lineno: Number(line) })
    }
    const wrap = (set, f, time, ...args) => { const id = set(() => { try { f(...args) } catch (error) { tell(error) } }, time); timers.add(id); return id }
    this.inside = vm.createContext({
      ...common, WebAssembly, TextEncoder, TextDecoder, atob, console,
      setTimeout: (...all) => wrap(setTimeout, ...all), setInterval: (...all) => wrap(setInterval, ...all), clearTimeout, clearInterval,
      addEventListener() {}, postMessage: data => setTimeout(() => this.onmessage?.({ data })),
      importScripts: at => vm.runInContext(urls.get(at), this.inside, { filename: at }),
    })
    this.timers = timers
    vm.runInContext(urls.get(url), this.inside, { filename: url })
  }
  postMessage(data) { setTimeout(() => this.inside.onmessage({ data })) }
  end() { this.onmessage = this.onerror = null; for (const id of this.timers) clearTimeout(id) }
}

/** Give a page iframes. */
export function framed(page) {
  const { createElement } = page
  page.createElement = tag => {
    const el = createElement(tag)
    if (tag !== 'iframe') return el
    let workers = [], inside = null
    el.contentWindow = { postMessage(data) { setTimeout(() => inside.onmessage?.({ data, source: inside.parent })) } }
    el.onConnected = on => {
      if (!on) { workers.forEach(worker => worker.end()); if (inside) inside.onmessage = null; return }
      if (el.getAttribute('sandbox') !== 'allow-scripts') throw Error('a script needs a page without an origin')
      const parent = { postMessage: data => setTimeout(() => globalThis.view.dispatchEvent(new FakeEvent('message', { source: el.contentWindow, data }))) }
      inside = vm.createContext({ ...common, parent, Worker: class extends Aside { constructor(url) { super(url); workers.push(this) } } })
      vm.runInContext(el.getAttribute('srcdoc').match(/<script>([\s\S]*)<\/script>/)[1], inside)
    }
    return el
  }
}
