// Layers as objects with the properties Figma's plugins read and set. An object holds only the
// id of its layer: whatever it is asked comes from the engine.
import { rgba } from './values.js'
import { call, read, world, write } from './world.js'

/** Properties of each kind of layer, filled by the modules that know them. */
export const MIXINS = {}
const KINDS = {
  DOCUMENT: 'base tree find', PAGE: 'base tree find page',
  FRAME: 'base scene paint corner tree find frame', GROUP: 'base scene tree find', SECTION: 'base scene paint corner tree find section',
  COMPONENT: 'base scene paint corner tree find frame component main', COMPONENT_SET: 'base scene paint corner tree find frame component set', INSTANCE: 'base scene paint corner tree find frame instance',
  RECTANGLE: 'base scene paint corner', ELLIPSE: 'base scene paint corner ellipse', POLYGON: 'base scene paint corner polygon', STAR: 'base scene paint corner polygon star', LINE: 'base scene paint', VECTOR: 'base scene paint corner vector',
  BOOLEAN_OPERATION: 'base scene paint corner tree find boolean', TEXT: 'base scene paint text', SLICE: 'base scene', OTHER: 'base scene',
}

class Layer {
  constructor(id, type) { Object.defineProperties(this, { id: { value: id, enumerable: true }, type: { value: type, enumerable: true } }); Object.freeze(this) }
}

const prototypes = new Map()
function prototypeOf(type) {
  if (!prototypes.has(type)) {
    const made = Object.create(Layer.prototype)
    for (const name of (KINDS[type] ?? KINDS.OTHER).split(' ')) Object.defineProperties(made, Object.getOwnPropertyDescriptors(MIXINS[name] ?? {}))
    prototypes.set(type, made)
  }
  return prototypes.get(type)
}

// The same layer is the same object, so scripts can compare them.
let objects = new Map()
export const forget = () => { objects = new Map() }

export function nodeOf(id, type) {
  const known = objects.get(id)
  if (known?.type === type) return known
  const made = Reflect.construct(Layer, [id, type], Object.assign(function () {}, { prototype: prototypeOf(type) }))
  objects.set(id, made)
  return made
}

/** The layer with an id, or null. */
export function find(id) {
  if (id === '0:0') return nodeOf(id, 'DOCUMENT')
  try { return nodeOf(id, read(id).type) } catch { return null }
}

export const isNode = value => value instanceof Layer
export function idOf(value, what = 'the argument') {
  if (!isNode(value)) throw TypeError(`${what} has to be a layer`)
  return value.id
}

/** A property that the engine knows by the same name. */
export const plain = (name, or) => ({ get() { return read(this.id)[name] ?? or }, set(value) { write(this.id, { [name]: value }) }, enumerable: true, configurable: true })
/** Add properties to a kind: getters and methods from an object, and plain ones by name with their defaults. */
export function mix(name, parts, plains = {}) {
  MIXINS[name] = Object.defineProperties(MIXINS[name] ?? {}, { ...Object.getOwnPropertyDescriptors(parts), ...Object.fromEntries(Object.entries(plains).map(([key, or]) => [key, plain(key, or)])) })
}

// ── Every layer ──────────────────────────────────────────────────────────

const data = id => read(id).pluginData ?? {}
function keep(id, key, value) {
  if (typeof value !== 'string') throw TypeError('plugin data has to be a text')
  const { [key]: gone, ...rest } = data(id)
  write(id, { pluginData: value ? { ...rest, [key]: value } : Object.keys(rest).length ? rest : null })
}
const shared = (space, key) => `${space}/${key}`

mix('base', {
  get parent() { const { parent } = read(this.id); return parent ? find(parent) : null },
  get removed() { return !find(this.id) },
  remove() { call('delete_node', { id: this.id }) },
  toString() { return this.id },
  toJSON() { return { id: this.id, type: this.type, name: this.name } },
  getPluginData(key) { return data(this.id)[key] ?? '' },
  setPluginData(key, value) { keep(this.id, key, value) },
  getPluginDataKeys() { return Object.keys(data(this.id)).filter(key => !key.includes('/')) },
  getSharedPluginData(space, key) { return data(this.id)[shared(space, key)] ?? '' },
  setSharedPluginData(space, key, value) { keep(this.id, shared(space, key), value) },
  getSharedPluginDataKeys(space) { return Object.keys(data(this.id)).filter(key => key.startsWith(space + '/')).map(key => key.slice(space.length + 1)) },
  setRelaunchData() {}, getRelaunchData() { return {} },
}, { name: '' })

// ── What is inside ───────────────────────────────────────────────────────

/** Skip what is hidden in instances, which a script can ask for. */
export const options = { skipInvisibleInstanceChildren: false }

function inside(node) {
  const all = call('inside', { id: node.id }), skips = options.skipInvisibleInstanceChildren && (node.type === 'INSTANCE' || node.id.startsWith('I'))
  return all.filter(([, , , visible]) => visible || !skips).map(([id, type]) => nodeOf(id, type))
}

/** Put a layer into another. It keeps its place in the frame around it, so it can move on the page. */
function insert(into, index, child) {
  const id = idOf(child), isPlaced = child.type !== 'PAGE', before = isPlaced && [child.x, child.y]
  call('move_node', { id, parent: into.id, ...index === undefined ? {} : { index } })
  if (isPlaced && !(read(into.id).layoutMode && child.layoutPositioning !== 'ABSOLUTE') && (child.x !== before[0] || child.y !== before[1])) [child.x, child.y] = before
}

mix('tree', {
  get children() { return inside(this) },
  appendChild(child) { insert(this, undefined, child) },
  insertChild(index, child) { insert(this, index, child) },
})

function* under(node) {
  for (const child of inside(node)) {
    yield child
    if ('children' in child) yield* under(child)
  }
}

mix('find', {
  findAll(wants = () => true) { return [...under(this)].filter(wants) },
  findOne(wants) { for (const node of under(this)) if (wants(node)) return node; return null },
  findChildren(wants = () => true) { return inside(this).filter(wants) },
  findChild(wants) { return inside(this).find(wants) ?? null },
  findAllWithCriteria({ types, pluginData, sharedPluginData }) {
    const has = (node, { keys }, all) => keys ? keys.some(key => all.includes(key)) : all.length > 0
    return [...under(this)].filter(node => (!types || types.includes(node.type)) && (!pluginData || has(node, pluginData, node.getPluginDataKeys())) && (!sharedPluginData || has(node, sharedPluginData, node.getSharedPluginDataKeys(sharedPluginData.namespace))))
  },
})

// ── Pages ────────────────────────────────────────────────────────────────

mix('page', {
  get backgroundColor() { return rgba(read(this.id).background ?? '#FFFFFF') },
  get selection() { return world.page === this.id ? world.selection.map(find).filter(Boolean) : [] },
  set selection(nodes) { if (world.page === this.id) world.selection = nodes.map(node => idOf(node, 'the selection')) },
  get backgrounds() { const { r, g, b, a } = this.backgroundColor; return [{ type: 'SOLID', visible: true, opacity: a, blendMode: 'NORMAL', color: { r, g, b } }] },
  set backgrounds(paints) {
    if (paints.length !== 1 || paints[0].type !== 'SOLID') throw Error('a page has one solid color')
    write(this.id, { background: { ...paints[0].color, a: paints[0].opacity ?? 1 } })
  },
  async loadAsync() {},
  async setSelectionAsync(nodes) { this.selection = nodes },
  clone() { return find(call('duplicate_node', { id: this.id }).ids[0]) },
}, { guides: [], isDivider: false })
