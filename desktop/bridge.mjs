// A handle names an opaque native ticket, never a path. The editor keeps its normal save flow.
export function panels(post, chooseFile) {
  const keys = new WeakMap()
  const dropped = new FinalizationRegistry(key => post({ op: 'release', key }).catch(console.warn))
  let last
  const cancelled = () => { throw new DOMException('Cancelled', 'AbortError') }

  function handle(selection, first) {
    if (!selection) return cancelled()
    const { name, key } = selection
    const ask = (op, data) => post({ op, key, ...data })
    const entry = {
      name, kind: 'file',
      async getFile() {
        if (!first) return ask('info')
        const chosen = first
        first = null
        return chosen
      },
      async isSameEntry(other) {
        return keys.has(other) && ask('same', { other: keys.get(other) })
      },
      async createWritable() {
        let active = false
        return {
          async write(blob) {
            await ask('begin', { length: blob.size })
            active = true
            const chunk = 256 * 1024
            for (let at = 0; at < blob.size; at += chunk) {
              const bytes = new Uint8Array(await blob.slice(at, at + chunk).arrayBuffer())
              let text = ''
              for (let i = 0; i < bytes.length; i += 8192) text += String.fromCharCode(...bytes.subarray(i, i + 8192))
              await ask('part', { data: btoa(text) })
            }
          },
          async close() { await ask('finish'); active = false },
          async abort() { if (active) await ask('abort'); active = false },
        }
      },
    }
    keys.set(entry, key)
    dropped.register(entry, key)
    return entry
  }

  return {
    async showOpenFilePicker({ types }) {
      const accept = types.flatMap(t => Object.values(t.accept).flat()).join(',')
      const file = await chooseFile(accept)
      if (!file) return cancelled()
      return [handle(await post({ op: 'picked', name: file.name, size: file.size }), file)]
    },
    async showSaveFilePicker({ suggestedName }) {
      return handle(await post({ op: 'save', name: suggestedName }))
    },
    async recent(file) {
      const key = keys.get(file.handle ?? file.original)
      if (key && key !== last) await post({ op: 'recent', key })
      last = key
    },
  }
}
