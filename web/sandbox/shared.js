// Shared styles and variables.
import { find, mix } from './nodes.js'
import { call, read, write } from './world.js'
import { effectOut, effectsIn, guideIn, guideOut, lengthIn, lineHeightOut, paintsIn, paintsOut, spacingOut, variableIn, variableOut } from './values.js'

// ── Styles ───────────────────────────────────────────────────────────────

const TYPES = { PAINT: 'FILL', TEXT: 'TEXT', EFFECT: 'EFFECT', GRID: 'GRID' }

class Style {
  constructor(id, type) { Object.defineProperties(this, { id: { value: id, enumerable: true }, type: { value: type, enumerable: true } }) }
  get key() { return this.id }
  get remote() { return false }
  get description() { return read(this.id).description ?? '' }
  set description(description) { write(this.id, { description }) }
  get name() { return read(this.id).name }
  set name(name) { write(this.id, { name }) }
  remove() { call('delete_node', { id: this.id }) }
  /** The layers that use it. */
  async getStyleConsumersAsync() {
    const key = { PAINT: ['fillStyle', 'strokeStyle'], TEXT: ['textStyle'], EFFECT: ['effectStyle'], GRID: ['gridStyle'] }[this.type]
    return find('0:0').findAll(node => 'visible' in node && key.some(name => read(node.id)[name] === this.id)).map(node => ({ node, fields: key }))
  }
}
class PaintStyle extends Style {
  get paints() { return paintsOut(read(this.id).fills) }
  set paints(list) { write(this.id, { fills: paintsIn(list) }) }
}
class EffectStyle extends Style {
  get effects() { return (read(this.id).effects ?? []).map(effectOut) }
  set effects(list) { write(this.id, { effects: effectsIn(list) }) }
}
class GridStyle extends Style {
  get layoutGrids() { return (read(this.id).layoutGrids ?? []).map(guideOut) }
  set layoutGrids(list) { write(this.id, { layoutGrids: list.map(guideIn) }) }
}
class TextStyle extends Style {
  get fontName() { const { fontFamily, fontStyle } = read(this.id); return { family: fontFamily, style: fontStyle } }
  set fontName({ family, style }) { write(this.id, { fontFamily: family, fontStyle: style }) }
  get lineHeight() { return lineHeightOut(read(this.id).lineHeight) }
  set lineHeight(value) { write(this.id, { lineHeight: lengthIn(value) }) }
  get letterSpacing() { return spacingOut(read(this.id).letterSpacing) }
  set letterSpacing(value) { write(this.id, { letterSpacing: lengthIn(value) }) }
}
for (const [name, or] of Object.entries({ fontSize: 12, textCase: 'ORIGINAL', textDecoration: 'NONE', paragraphSpacing: 0, paragraphIndent: 0, leadingTrim: 'NONE' }))
  Object.defineProperty(TextStyle.prototype, name, { get() { return read(this.id)[name] ?? or }, set(value) { write(this.id, { [name]: value }) } })

const CLASSES = { PAINT: PaintStyle, TEXT: TextStyle, EFFECT: EffectStyle, GRID: GridStyle }
const styleOf = (id, type) => Object.seal(new CLASSES[type](id, type))
const local = type => call('get_styles').styles.filter(style => style.styleType === TYPES[type]).map(({ id }) => styleOf(id, type))
function styleById(id) {
  const found = call('get_styles').styles.find(style => style.id === id)
  return found ? styleOf(id, Object.keys(TYPES).find(type => TYPES[type] === found.styleType)) : null
}

export const styleApi = { getStyleById: styleById, getStyleByIdAsync: async id => styleById(id) }
const LOOKS = { PAINT: { fills: [] }, TEXT: {}, EFFECT: { effects: [] }, GRID: { layoutGrids: [] } }
for (const type of Object.keys(TYPES)) {
  const name = type[0] + type.slice(1).toLowerCase()
  styleApi[`create${name}Style`] = () => styleOf(call('create_style', { type: TYPES[type], name: `${name} style`, ...LOOKS[type] }).id, type)
  styleApi[`getLocal${name}Styles`] = () => local(type)
  styleApi[`getLocal${name}StylesAsync`] = async () => local(type)
}

const styled = (kind, name, key) => mix(kind, {
  get [name]() { return read(this.id)[key] ?? '' },
  set [name](id) { write(this.id, { [key]: id || null }) },
  async [`set${name[0].toUpperCase()}${name.slice(1)}Async`](id) { this[name] = id },
})
styled('paint', 'fillStyleId', 'fillStyle')
styled('paint', 'strokeStyleId', 'strokeStyle')
styled('scene', 'effectStyleId', 'effectStyle')
styled('frame', 'gridStyleId', 'gridStyle')

// ── Variables ────────────────────────────────────────────────────────────

const collections = () => call('get_variables').collections
const everyVariable = () => collections().flatMap(set => set.variables.map(one => ({ ...one, set })))
const found = (list, id, what) => { const one = list.find(one => one.id === id); if (!one) throw Error(`there is no ${what} ${id}`); return one }

class Variable {
  constructor(id) { Object.defineProperty(this, 'id', { value: id, enumerable: true }) }
  get #data() { return found(everyVariable(), this.id, 'variable') }
  get key() { return this.id }
  get remote() { return false }
  get name() { return this.#data.name }
  set name(name) { call('set_variable', { id: this.id, name }) }
  get description() { return this.#data.description ?? '' }
  set description(description) { call('set_variable', { id: this.id, description }) }
  get resolvedType() { return this.#data.type }
  get variableCollectionId() { return this.#data.set.id }
  get scopes() { return ['ALL_SCOPES'] }
  get valuesByMode() { const { set, values } = this.#data; return Object.fromEntries(set.modes.filter(mode => mode.name in values).map(mode => [mode.id, variableOut(values[mode.name])])) }
  setValueForMode(mode, value) { call('set_variable', { id: this.id, values: { [mode]: variableIn(value) } }) }
  /** What it is for a layer, in the modes that are set around it. */
  resolveForConsumer(node) {
    const { set, type, values } = this.#data, modes = {}
    for (let at = node; at; at = at.parent) Object.assign(modes, { ...read(at.id).variableModes, ...modes })
    const mode = set.modes.find(one => one.id === modes[set.id]) ?? set.modes[0], value = variableOut(values[mode.name])
    return value?.type === 'VARIABLE_ALIAS' ? variableOf(value.id).resolveForConsumer(node) : { value, resolvedType: type }
  }
  remove() { call('delete_node', { id: this.id }) }
}
class Collection {
  constructor(id) { Object.defineProperty(this, 'id', { value: id, enumerable: true }) }
  get #data() { return found(collections(), this.id, 'collection') }
  get key() { return this.id }
  get remote() { return false }
  get name() { return this.#data.name }
  set name(name) { write(this.id, { name }) }
  get modes() { return this.#data.modes.map(({ id, name }) => ({ modeId: id, name })) }
  get defaultModeId() { return this.#data.modes[0].id }
  get variableIds() { return this.#data.variables.map(one => one.id) }
  addMode(name) { const before = this.modes; call('edit_mode', { collection: this.id, name }); return this.modes.find(mode => !before.some(old => old.modeId === mode.modeId)).modeId }
  renameMode(mode, name) { call('edit_mode', { collection: this.id, mode, name }) }
  removeMode(mode) { call('edit_mode', { collection: this.id, mode, remove: true }) }
  remove() { call('delete_node', { id: this.id }) }
}
const variableOf = id => Object.seal(new Variable(id)), collectionOf = id => Object.seal(new Collection(id))
const variableById = id => everyVariable().some(one => one.id === id) ? variableOf(id) : null
const collectionById = id => collections().some(one => one.id === id) ? collectionOf(id) : null
const variablesOf = type => everyVariable().filter(one => !type || one.type === type).map(one => variableOf(one.id))
const boundPaint = (paint, field, variable) => { const { color, ...rest } = paint.boundVariables ?? {}; return { ...paint, boundVariables: variable ? { ...rest, [field]: { type: 'VARIABLE_ALIAS', id: variable.id } } : rest } }

export const variables = Object.freeze({
  createVariable(name, collection, type) { return variableOf(call('create_variable', { collection: typeof collection === 'string' ? collection : collection.id, name, type }).id) },
  createVariableCollection(name) { return collectionOf(call('create_collection', { name }).id) },
  createVariableAlias: ({ id }) => ({ type: 'VARIABLE_ALIAS', id }),
  getVariableById: variableById, getVariableByIdAsync: async id => variableById(id),
  getVariableCollectionById: collectionById, getVariableCollectionByIdAsync: async id => collectionById(id),
  getLocalVariables: variablesOf, getLocalVariablesAsync: async type => variablesOf(type),
  getLocalVariableCollections: () => collections().map(one => collectionOf(one.id)), getLocalVariableCollectionsAsync: async () => collections().map(one => collectionOf(one.id)),
  setBoundVariableForPaint: boundPaint, setBoundVariableForEffect: boundPaint,
})

const setId = collection => typeof collection === 'string' ? collection : collection.id
// The engine keeps the variables of paints and effects with them.
const listed = list => list?.map(one => one.variable ?? one.stops?.find(stop => stop.variable)?.variable).filter(Boolean).map(id => ({ type: 'VARIABLE_ALIAS', id }))
mix('base', {
  get boundVariables() {
    const { boundVariables = {}, fills, strokes, effects } = read(this.id), lists = { fills: listed(fills), strokes: listed(strokes), effects: listed(effects) }
    return { ...Object.fromEntries(Object.entries(boundVariables).map(([field, id]) => [field, { type: 'VARIABLE_ALIAS', id }])), ...Object.fromEntries(Object.entries(lists).filter(([, list]) => list?.length)) }
  },
  setBoundVariable(field, variable) { write(this.id, { boundVariables: { [field]: variable ? setId(variable) : null } }) },
  get explicitVariableModes() { return read(this.id).variableModes ?? {} },
  setExplicitVariableModeForCollection(collection, mode) { write(this.id, { variableModes: { [setId(collection)]: mode } }) },
  clearExplicitVariableModeForCollection(collection) { write(this.id, { variableModes: { [setId(collection)]: null } }) },
})
