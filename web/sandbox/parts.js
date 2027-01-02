// Components, their variants and properties, and instances.
import { find, idOf, mix, nodeOf } from './nodes.js'
import { call, read, world, write } from './world.js'

const definitions = id => read(id).componentPropertyDefinitions ?? []
/** The component or set whose properties a layer has. */
function ownerOf(node) {
  const main = node.type === 'INSTANCE' ? node.mainComponent : node
  return main?.parent?.type === 'COMPONENT_SET' ? main.parent : main
}
const called = ({ id, name, type }) => type === 'VARIANT' ? name : `${name}#${id}`
/** The engine's id of a property written as Name#1:2, or the name as it is. */
const known = name => name.includes('#') ? name.slice(name.lastIndexOf('#') + 1) : name
const variantOf = name => Object.fromEntries(name.split(',').map(part => part.split('=').map(text => text.trim())).filter(part => part.length === 2))

function groupsOf(set) {
  const out = {}
  for (const child of set.children) for (const [name, value] of Object.entries(variantOf(child.name))) { out[name] ??= { values: [] }; if (!out[name].values.includes(value)) out[name].values.push(value) }
  return out
}

function change(node, name, edit) {
  const id = known(name), all = definitions(node.id)
  if (!all.some(one => one.id === id)) throw Error(`there is no property ${name}`)
  write(node.id, { componentPropertyDefinitions: all.flatMap(one => one.id === id ? edit(one) : [one]) })
}

mix('component', {
  get key() { return this.id }, get remote() { return false }, get documentationLinks() { return [] },
  get componentPropertyDefinitions() {
    const groups = this.type === 'COMPONENT_SET' ? groupsOf(this) : {}
    const variants = Object.entries(groups).map(([name, { values }]) => [name, { type: 'VARIANT', defaultValue: values[0], variantOptions: values }])
    const own = definitions(this.id).filter(one => one.type !== 'VARIANT').map(one => [called(one), { type: one.type, defaultValue: one.defaultValue ?? '' }])
    return Object.fromEntries([...variants, ...own])
  },
  addComponentProperty(name, type, defaultValue) {
    const before = definitions(this.id)
    write(this.id, { componentPropertyDefinitions: [...before, { name, type, defaultValue }] })
    return called(definitions(this.id).find(one => !before.some(old => old.id === one.id)))
  },
  editComponentProperty(name, { name: next, defaultValue }) {
    change(this, name, one => [{ ...one, name: next ?? one.name, defaultValue: defaultValue ?? one.defaultValue }])
    return called(definitions(this.id).find(one => one.id === known(name)))
  },
  deleteComponentProperty(name) { change(this, name, () => []) },
}, { description: '' })

mix('main', {
  createInstance() { return find(call('create_instance', { component: this.id, parent: world.page, x: 0, y: 0 }).id) },
  get variantProperties() { return this.parent?.type === 'COMPONENT_SET' ? variantOf(this.name) : null },
  get instances() { return nodesWhere(this.id) },
  async getInstancesAsync() { return nodesWhere(this.id) },
})

function nodesWhere(component) {
  const out = []
  for (let offset = 0, total = 1; offset < total;) { const found = call('query_nodes', { in: 'document', component, limit: 1000, offset }); total = found.total; offset += 1000; out.push(...found.nodes) }
  return out.map(({ id, type }) => nodeOf(id, type))
}

mix('set', {
  get variantGroupProperties() { return groupsOf(this) },
  // The one at the top left, as Figma chooses it.
  get defaultVariant() { return this.children.toSorted((a, b) => a.y - b.y || a.x - b.x)[0] ?? null },
})

mix('instance', {
  get mainComponent() { const { mainComponent } = read(this.id); return mainComponent ? find(mainComponent) : null },
  set mainComponent(component) { write(this.id, { mainComponent: idOf(component, 'the component') }) },
  async getMainComponentAsync() { return this.mainComponent },
  swapComponent(component) { this.mainComponent = component },
  get scaleFactor() { return read(this.id).scaleFactor ?? 1 },
  get variantProperties() { return this.mainComponent?.variantProperties ?? null },
  get componentProperties() {
    const { componentProperties = {} } = read(this.id), owner = ownerOf(this)
    if (!owner) return {}
    const list = definitions(owner.id), variants = Object.entries(this.variantProperties ?? {}).map(([name, value]) => [name, { type: 'VARIANT', value, boundVariables: {} }])
    // The engine adds the id to a name only when another property has it too.
    const value = one => `${one.name}#${one.id}` in componentProperties ? componentProperties[`${one.name}#${one.id}`] : componentProperties[one.name]
    return Object.fromEntries([...variants, ...list.filter(one => one.type !== 'VARIANT').map(one => [called(one), { type: one.type, value: value(one) ?? '', boundVariables: {} }])])
  },
  setProperties(values) { write(this.id, { componentProperties: Object.fromEntries(Object.entries(values).map(([name, value]) => [known(name), value])) }) },
  detachInstance() { const { ids, id } = call('detach_instance', { id: this.id }); return find(id ?? ids?.[0] ?? this.id) },
  resetOverrides() { call('reset_instance', { id: this.id }) },
  removeOverrides() { call('reset_instance', { id: this.id }) },
})

// Which property of the component a layer follows.
mix('scene', {
  get componentPropertyReferences() {
    const { componentPropertyReferences: refs, component } = read(this.id)
    if (!refs) return null
    const all = component ? definitions(component) : []
    return Object.fromEntries(Object.entries(refs).map(([field, id]) => { const one = all.find(one => one.id === id); return [field, one ? called(one) : id] }))
  },
  set componentPropertyReferences(refs) { write(this.id, { componentPropertyReferences: Object.fromEntries(Object.entries(refs ?? { visible: null, characters: null, mainComponent: null }).map(([field, name]) => [field, name && known(name)])) }) },
})
