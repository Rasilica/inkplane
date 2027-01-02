// What a script works on: an engine of its own with a copy of the document, which answers at once.
const READS = /^(get|query|find|inspect|analyze|export|render|inside|placed|font_styles)/

/** The one engine of a sandbox, and what the script leaves for the window. */
export const world = { ask: null, picture: null, page: '', selection: [], shows: null, view: { x: 0, y: 0, zoom: 1, width: 1000, height: 800 }, say() {} }

// Layers as they were last read. Any change can move others, so all are read again after one.
let known = new Map()

/** Begin with another document. `start` has what differs from an empty world. */
export function enter(start) {
  Object.assign(world, { picture: null, page: '', selection: [], shows: null, view: { x: 0, y: 0, zoom: 1, width: 1000, height: 800 }, say() {} }, start)
  known = new Map()
}

/** Ask the engine something, or run a command. */
export function call(name, args) {
  const isRead = READS.test(name), key = isRead && name + JSON.stringify(args)
  if (isRead && known.has(key)) return known.get(key)
  const value = world.ask(name, args)
  if (isRead) known.set(key, value)
  else known = new Map()
  return value
}

/** All properties of a layer. What has its default is left out. */
export const read = id => call('get_node', { id })
/** Set properties, in the words of the engine. */
export const write = (id, set) => call('update_node', { id, set })

const LETTERS = 'ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/'

export function toBase64(bytes) {
  let out = ''
  for (let i = 0; i < bytes.length; i += 3) {
    const three = bytes[i] << 16 | (bytes[i + 1] ?? 0) << 8 | (bytes[i + 2] ?? 0), left = bytes.length - i
    out += LETTERS[three >> 18] + LETTERS[three >> 12 & 63] + (left > 1 ? LETTERS[three >> 6 & 63] : '=') + (left > 2 ? LETTERS[three & 63] : '=')
  }
  return out
}

export function fromBase64(text) {
  return Uint8Array.from(atob(text), letter => letter.charCodeAt(0))
}
