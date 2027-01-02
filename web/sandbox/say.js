// What a script gives back or writes to the console, as text.
import { isNode } from './nodes.js'

const LONGEST = 20_000, MOST = 200, DEEPEST = 6

function shown(value, depth, above) {
  if (typeof value === 'string') return JSON.stringify(value)
  if (typeof value === 'function') return `function ${value.name}`.trim()
  if (value === null || typeof value !== 'object') return typeof value === 'bigint' ? value + 'n' : String(value)
  if (isNode(value)) { try { return `${value.type} ${JSON.stringify(value.name)} (${value.id})` } catch { return `${value.type} that is gone (${value.id})` } }
  if (value instanceof Error) return `${value.name}: ${value.message}`
  if (ArrayBuffer.isView(value)) return `${value.constructor.name} of ${value.length ?? value.byteLength}`
  if (above.includes(value)) return '(itself)'
  const around = [...above, value], isList = Array.isArray(value) || value instanceof Set
  const all = value instanceof Map ? [...value] : isList ? [...value] : Object.entries(value)
  if (depth === 0 && all.length) return isList ? `[${all.length}]` : '{…}'
  const some = all.slice(0, MOST).map(one => isList ? shown(one, depth - 1, around) : `${/^[\w$]+$/.test(one[0]) ? one[0] : shown(one[0], depth - 1, around)}: ${shown(one[1], depth - 1, around)}`)
  if (all.length > MOST) some.push(`… ${all.length - MOST} more`)
  const [open, close] = isList ? '[]' : '{}', line = some.join(', ')
  if (line.length < 90 && !line.includes('\n')) return isList ? `[${line}]` : all.length ? `{ ${line} }` : '{}'
  return `${open}\n${some.join(',\n').replace(/^/gm, '  ')}\n${close}`
}

/** A value for people. A text stands as it is. */
export function textOf(value) {
  const text = typeof value === 'string' ? value : shown(value, DEEPEST, [])
  return text.length > LONGEST ? text.slice(0, LONGEST) + '…' : text
}
