// The object a script works with, after Figma's plugin API.
import { find, forget, idOf, nodeOf, options } from './nodes.js'
import { combine } from './scene.js'
import './text.js'
import './parts.js'
import { styleApi, variables } from './shared.js'
import { call, fromBase64, toBase64, world } from './world.js'
import { mixed, rgba } from './values.js'

const GRAY = '#D9D9D9', shape = { width: 100, height: 100, fills: [{ type: 'SOLID', color: GRAY }] }
/** What Figma gives a new layer of each kind. */
const NEW = {
  RECTANGLE: shape, ELLIPSE: shape, POLYGON: { ...shape, pointCount: 3 }, STAR: { ...shape, pointCount: 5 },
  LINE: { width: 100, height: 0, strokes: [{ type: 'SOLID', color: '#000000' }] }, VECTOR: { width: 100, height: 100, fills: [], svgPath: '' },
  FRAME: { width: 100, height: 100, fills: [{ type: 'SOLID', color: '#FFFFFF' }], clipsContent: true }, COMPONENT: { width: 100, height: 100, fills: [], clipsContent: true },
  SECTION: { width: 496, height: 496 }, SLICE: { width: 100, height: 100 }, TEXT: { characters: '', fontSize: 12 },
}
const made = (type, args = {}) => nodeOf(call('create_node', { type, parent: world.page, x: 0, y: 0, ...NEW[type], ...args }).id, type)
const title = type => type[0] + type.slice(1).toLowerCase()
const create = Object.fromEntries(Object.keys(NEW).filter(type => type !== 'VECTOR').map(type => ['create' + title(type), () => made(type)]))

const imageOf = hash => Object.freeze({
  hash,
  getBytesAsync: async () => world.picture(hash),
  getSizeAsync: async () => { const { width, height } = call('add_image', { data: toBase64(world.picture(hash)) }); return { width, height } },
})

const noWindow = name => () => { throw Error(`figma.${name} is not available here: a script has no window of its own`) }
const noNetwork = name => () => { throw Error(`figma.${name} is not available here: a script has no network`) }

/** Callbacks for `on`. Only `run` and `close` ever come, since a script works on its own copy. */
const handlers = new Map()
export const fire = async (type, ...args) => { for (const f of handlers.get(type) ?? []) await f(...args) }
export const waits = { closed: false, message: '' }

const hex = /^#?([0-9a-f]{3,4}|[0-9a-f]{6}|[0-9a-f]{8})$/i
function colorOf(given) {
  if (typeof given !== 'string') return { a: 1, ...given }
  const digits = hex.exec(given.trim())?.[1]
  if (!digits) throw Error(`${given} is not a color such as #FF8800`)
  return rgba('#' + (digits.length < 5 ? [...digits].map(d => d + d).join('') : digits))
}
const withoutAlpha = ({ r, g, b }) => ({ r, g, b })

const view = {
  get center() { return { x: world.view.x, y: world.view.y } }, set center({ x, y }) { world.view = { ...world.view, x, y, isSet: true } },
  get zoom() { return world.view.zoom }, set zoom(zoom) { world.view = { ...world.view, zoom, isSet: true } },
  get bounds() { const { x, y, zoom, width, height } = world.view; return { x: x - width / zoom / 2, y: y - height / zoom / 2, width: width / zoom, height: height / zoom } },
  scrollAndZoomIntoView(nodes) { world.shows = nodes.map(node => idOf(node)) },
}

const pages = {
  get root() { return nodeOf('0:0', 'DOCUMENT') },
  get currentPage() { return nodeOf(world.page, 'PAGE') },
  set currentPage(page) { if (page.id !== world.page) Object.assign(world, { page: idOf(page, 'the page'), selection: [] }) },
  async setCurrentPageAsync(page) { this.currentPage = page },
  async loadAllPagesAsync() {},
  getNodeById: find, getNodeByIdAsync: async id => find(id),
  get skipInvisibleInstanceChildren() { return options.skipInvisibleInstanceChildren }, set skipInvisibleInstanceChildren(skips) { options.skipInvisibleInstanceChildren = skips },
}

const making = {
  ...create,
  createVector: () => made('VECTOR', { svgPath: 'M0 0' }),
  createAutoLayout(layoutMode = 'HORIZONTAL', more = {}) {
    const frame = made('FRAME')
    return Object.assign(frame, { layoutMode, primaryAxisSizingMode: 'AUTO', counterAxisSizingMode: 'AUTO' }, more)
  },
  createPage: () => nodeOf(call('create_page', { name: 'Page' }).id, 'PAGE'),
  createNodeFromSvg: svg => find(call('import_svg', { svg, parent: world.page, x: 0, y: 0 }).id),
  createComponentFromNode(node) { const { id, ids } = call('create_component', { id: idOf(node) }); return find(id ?? ids[0]) },
  createConnector: () => find(call('create_connector', { from: { x: 0, y: 0 }, to: { x: 200, y: 0 } }).id),
  createImage(bytes) {
    if (!(bytes instanceof Uint8Array)) throw TypeError('createImage needs a Uint8Array')
    return imageOf(call('add_image', { data: toBase64(bytes) }).image)
  },
  getImageByHash: imageOf,
  group: (nodes, parent, index) => combine('group', {}, nodes, parent, index),
  ungroup: node => call('ungroup', { ids: [idOf(node)] }).ids.map(find),
  flatten: (nodes, parent, index) => combine('flatten', {}, nodes, parent, index),
  combineAsVariants: (nodes, parent, index) => combine('combine_variants', {}, nodes, parent, index),
  ...Object.fromEntries(['union', 'subtract', 'intersect', 'exclude'].map(name => [name, (nodes, parent, index) => combine('boolean', { operation: name.toUpperCase() }, nodes, parent, index)])),
}

const talking = {
  notify(message) { world.say('notify', [String(message)]); return { cancel() {} } },
  closePlugin(message) { Object.assign(waits, { closed: true, message: message ?? '' }) },
  on(type, f) { handlers.set(type, [...handlers.get(type) ?? [], f]) },
  once(type, f) { this.on(type, f) },
  off(type, f) { handlers.set(type, (handlers.get(type) ?? []).filter(other => other !== f)) },
  commitUndo() {},
  async loadFontAsync({ family } = {}) { if (!call('font_styles', { family })[0]?.styles.length) world.say('warn', [`the font ${family} is not here; another one takes its place`]) },
  async listAvailableFontsAsync() { return call('font_styles', {}).flatMap(({ family, styles }) => styles.map(style => ({ fontName: { family, style } }))) },
  base64Encode: toBase64, base64Decode: fromBase64,
  showUI: noWindow('showUI'), get ui() { return noWindow('ui')() }, createImageAsync: noNetwork('createImageAsync'),
  importComponentByKeyAsync: noNetwork('importComponentByKeyAsync'), importComponentSetByKeyAsync: noNetwork('importComponentSetByKeyAsync'), importStyleByKeyAsync: noNetwork('importStyleByKeyAsync'),
}

/** Make the object for a new run. */
export function figmaApi() {
  forget()
  handlers.clear()
  Object.assign(options, { skipInvisibleInstanceChildren: false })
  Object.assign(waits, { closed: false, message: '' })
  const values = {
    apiVersion: '1.0.0', editorType: 'figma', mode: 'default', pluginId: 'inkplane', command: '', mixed, variables, viewport: Object.freeze(Object.defineProperties({}, Object.getOwnPropertyDescriptors(view))),
    util: Object.freeze({ rgb: given => withoutAlpha(colorOf(given)), rgba: colorOf, solidPaint(given, more = {}) { const { a, ...color } = colorOf(given); return { type: 'SOLID', ...a < 1 ? { opacity: a } : {}, ...more, color } } }),
  }
  const api = {}
  for (const part of [values, pages, making, talking, styleApi]) Object.defineProperties(api, Object.getOwnPropertyDescriptors(part))
  return Object.freeze(api)
}
