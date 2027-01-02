// What layers look like and where they are.
import { find, idOf, mix } from './nodes.js'
import { call, fromBase64, read, world, write } from './world.js'
import { effectOut, effectsIn, guideIn, guideOut, mixed, paintsIn, paintsOut, reactionOut, reactionsIn, same } from './values.js'

const GROUPS = ['GROUP', 'BOOLEAN_OPERATION']
const round = value => Math.round(value * 1000) / 1000
const placed = id => call('placed', { id })
const fine = value => Math.round(value * 1e7) / 1e7 || 0
const rows = all => { const [a, b, c, d, e, f] = all.map(fine); return [[a, c, e], [b, d, f]] }
const box = b => b && { x: b[0], y: b[1], width: b[2], height: b[3] }

/** The group right around a layer, whose own place does not count for x and y. */
const groupOf = id => { const around = find(id)?.parent; return around && GROUPS.includes(around.type) ? around : null }

/** Put a layer to a place in the frame around it. */
function place(id, x, y) {
  const group = groupOf(id)
  if (!group) return write(id, { x, y })
  const now = placed(id).local, [a, b, c, d] = placed(group.id).local, raw = read(id), dx = x - now[4], dy = y - now[5], area = a * d - b * c
  return write(id, { x: raw.x + (d * dx - c * dy) / area, y: raw.y + (a * dy - b * dx) / area })
}

const isShape = type => !['FRAME', 'COMPONENT', 'INSTANCE', 'COMPONENT_SET', 'SECTION'].includes(type)
const SIDES = ['Top', 'Right', 'Bottom', 'Left'], AXES = ['Horizontal', 'Vertical']
/** Number of the axis that auto layout runs along, or -1. */
const along = id => ['HORIZONTAL', 'VERTICAL'].indexOf(read(id).layoutMode)
const around = id => { const { parent } = read(id); return parent ? along(parent) : -1 }
const sizing = (id, axis) => read(id)['layoutSizing' + AXES[axis]] ?? 'FIXED'

mix('scene', {
  get x() { return groupOf(this.id) ? round(placed(this.id).local[4]) : read(this.id).x },
  set x(x) { place(this.id, x, this.y) },
  get y() { return groupOf(this.id) ? round(placed(this.id).local[5]) : read(this.id).y },
  set y(y) { place(this.id, this.x, y) },
  get width() { return read(this.id).width },
  get height() { return read(this.id).height },
  // Figma counts against the clock and turns around the corner.
  get rotation() { const { rotation = 0 } = read(this.id); return rotation === 180 ? 180 : -rotation || 0 },
  set rotation(rotation) { const { x, y } = read(this.id); write(this.id, { rotation: -rotation, x, y }) },
  get relativeTransform() { return rows(placed(this.id).local) },
  set relativeTransform([[a, c, e], [b, d, f]]) {
    write(this.id, { rotation: Math.atan2(b, a) * 180 / Math.PI, flipped: a * d - b * c < 0 })
    place(this.id, e, f)
  },
  get absoluteTransform() { return rows(placed(this.id).world) },
  get absoluteBoundingBox() { return box(placed(this.id).box) },
  get absoluteRenderBounds() { return box(placed(this.id).ink) ?? null },
  resize(width, height) {
    if (!(width >= 0) || !(height >= 0)) throw RangeError('resize needs a width and a height')
    // What keeps its size goes on hugging, and a text that grows downwards goes on growing.
    const grows = this.textAutoResize === 'HEIGHT', set = { ...width === this.width ? {} : { width }, ...height === this.height || grows ? {} : { height } }
    if (Object.keys(set).length) write(this.id, set)
  },
  resizeWithoutConstraints(width, height) { this.resize(width, height) },
  rescale(by) { const { x, y } = this; call('scale', { id: this.id, by }); place(this.id, x, y) },
  /** A copy on the page in sight, as Figma makes it. */
  clone() {
    const { x, y } = this, made = find(call('duplicate_node', { id: this.id, parent: world.page }).ids[0])
    place(made.id, x, y)
    return made
  },
  get effects() { return (read(this.id).effects ?? []).map(effectOut) },
  set effects(list) { write(this.id, { effects: effectsIn(list) }) },
  get constrainProportions() { return read(this.id).lockAspectRatio ?? false },
  set constrainProportions(on) { write(this.id, { lockAspectRatio: on }) },
  get layoutSizingHorizontal() { return sizing(this.id, 0) }, set layoutSizingHorizontal(mode) { write(this.id, { layoutSizingHorizontal: mode }) },
  get layoutSizingVertical() { return sizing(this.id, 1) }, set layoutSizingVertical(mode) { write(this.id, { layoutSizingVertical: mode }) },
  get layoutGrow() { const axis = around(this.id); return axis >= 0 && sizing(this.id, axis) === 'FILL' ? 1 : 0 },
  set layoutGrow(grow) { write(this.id, { layoutGrow: grow }) },
  get layoutAlign() { const axis = around(this.id); return axis >= 0 && sizing(this.id, 1 - axis) === 'FILL' ? 'STRETCH' : 'INHERIT' },
  set layoutAlign(align) { write(this.id, { layoutAlign: align === 'INHERIT' ? 'AUTO' : align }) },
  get reactions() { return (read(this.id).reactions ?? []).map(reactionOut) },
  set reactions(list) { write(this.id, { reactions: reactionsIn(list) }) },
  async setReactionsAsync(list) { this.reactions = list },
  get exportSettings() { return (read(this.id).exportSettings ?? []).map(({ format, suffix, scale }) => ({ format, suffix, contentsOnly: true, constraint: { type: 'SCALE', value: scale } })) },
  set exportSettings(list) { write(this.id, { exportSettings: list.map(({ format, suffix = '', constraint }) => ({ format, suffix, scale: constraint?.type === 'SCALE' ? constraint.value : 1 })) }) },
  /** A picture or a file of the layer, as bytes, or as text with SVG_STRING. */
  async exportAsync({ format = 'PNG', constraint, contentsOnly = true, useAbsoluteBounds = false, svgOutlineText = true, svgIdAttribute = false } = {}) {
    if (!['PNG', 'JPG', 'SVG', 'SVG_STRING', 'PDF'].includes(format)) throw Error(`exportAsync cannot write ${format}; use PNG, JPG, SVG, SVG_STRING or PDF`)
    const size = { SCALE: 'scale', WIDTH: 'width', HEIGHT: 'height' }[constraint?.type], isText = format === 'SVG_STRING'
    const { data } = call('export_image', { id: this.id, format: isText ? 'SVG' : format, ...size ? { [size]: constraint.value } : {}, ...useAbsoluteBounds ? { cropped: true } : {}, ...format.startsWith('SVG') ? { outlineText: svgOutlineText, names: svgIdAttribute } : {} })
    const bytes = fromBase64(data)
    return isText ? new TextDecoder().decode(bytes) : bytes
  },
  get devStatus() { const type = { ready: 'READY_FOR_DEV', done: 'COMPLETED' }[read(this.id).status]; return type ? { type } : null },
  set devStatus(status) { write(this.id, { status: status ? status.type === 'COMPLETED' ? 'done' : 'ready' : null }) },
}, {
  visible: true, locked: false, opacity: 1, blendMode: 'PASS_THROUGH', isMask: false, maskType: 'ALPHA',
  layoutPositioning: 'AUTO', minWidth: null, maxWidth: null, minHeight: null, maxHeight: null, constraints: { horizontal: 'MIN', vertical: 'MIN' },
})
for (const key of ['gridChildHorizontalAlign', 'gridChildVerticalAlign']) mix('scene', {}, { [key]: 'AUTO' })

// ── Fills and strokes ────────────────────────────────────────────────────

mix('paint', {
  get fills() {
    const { fills, styledRanges } = read(this.id)
    return styledRanges?.some(range => range.fills && !same(range.fills, fills)) ? mixed : paintsOut(fills)
  },
  set fills(list) { write(this.id, { fills: paintsIn(list) }) },
  get strokes() { return paintsOut(read(this.id).strokes) },
  set strokes(list) { write(this.id, { strokes: paintsIn(list) }) },
  get strokeWeight() { const { strokeWeight, strokeWeights } = read(this.id); return strokeWeights ? mixed : strokeWeight ?? 1 },
  set strokeWeight(weight) { write(this.id, { strokeWeight: weight }) },
  get strokeAlign() { return read(this.id).strokeAlign ?? (isShape(this.type) && !['RECTANGLE', 'ELLIPSE', 'POLYGON', 'STAR'].includes(this.type) ? 'CENTER' : 'INSIDE') },
  set strokeAlign(align) { write(this.id, { strokeAlign: align }) },
  /** The stroke as a shape of its own, beside the layer. */
  outlineStroke() {
    if (!read(this.id).strokes) return null
    return find(call('outline_stroke', { id: this.clone().id }).ids[0])
  },
}, { strokeCap: 'NONE', strokeJoin: 'MITER', strokeMiterLimit: 4, dashPattern: [] })
for (const [at, side] of SIDES.entries()) mix('paint', { get [`stroke${side}Weight`]() { const { strokeWeight, strokeWeights } = read(this.id); return strokeWeights?.[at] ?? strokeWeight ?? 1 }, set [`stroke${side}Weight`](weight) { write(this.id, { [`stroke${side}Weight`]: weight }) } })

mix('corner', {
  get cornerRadius() { const { cornerRadius } = read(this.id); return Array.isArray(cornerRadius) ? mixed : cornerRadius ?? 0 },
  set cornerRadius(radius) { write(this.id, { cornerRadius: radius }) },
}, { cornerSmoothing: 0 })
for (const [at, corner] of ['topLeft', 'topRight', 'bottomRight', 'bottomLeft'].entries()) mix('corner', { get [corner + 'Radius']() { const { cornerRadius } = read(this.id); return Array.isArray(cornerRadius) ? cornerRadius[at] : cornerRadius ?? 0 }, set [corner + 'Radius'](radius) { write(this.id, { [corner + 'Radius']: radius }) } })

// ── Frames ───────────────────────────────────────────────────────────────

/** AUTO hugs what is inside. */
const mode = (main, name) => ({
  get [name]() { const axis = along(this.id); return axis >= 0 && sizing(this.id, main ? axis : 1 - axis) === 'HUG' ? 'AUTO' : 'FIXED' },
  set [name](value) {
    const axis = along(this.id)
    if (axis < 0) throw Error(`${name} needs layoutMode HORIZONTAL or VERTICAL`)
    write(this.id, { ['layoutSizing' + AXES[main ? axis : 1 - axis]]: value === 'AUTO' ? 'HUG' : 'FIXED' })
  },
})

mix('frame', {
  get layoutMode() { return read(this.id).layoutMode ?? 'NONE' },
  set layoutMode(next) {
    const before = this.layoutMode, axis = ['HORIZONTAL', 'VERTICAL'].indexOf(next)
    if (before === next) return
    // A frame that begins to lay out hugs along its axis and keeps its size across.
    // The engine would take its gaps from where the layers stand.
    const first = axis < 0 ? { padding: 0 } : { padding: 0, itemSpacing: 0, primaryAxisAlignItems: 'MIN', counterAxisAlignItems: 'MIN', ['layoutSizing' + AXES[axis]]: 'HUG', ['layoutSizing' + AXES[1 - axis]]: 'FIXED' }
    write(this.id, { layoutMode: next, ...before === 'NONE' ? first : {} })
  },
  get layoutGrids() { return (read(this.id).layoutGrids ?? []).map(guideOut) },
  set layoutGrids(list) { write(this.id, { layoutGrids: list.map(guideIn) }) },
  get counterAxisSpacing() { const { layoutWrap, counterAxisSpacing } = read(this.id); return layoutWrap === 'WRAP' ? counterAxisSpacing : null },
  set counterAxisSpacing(space) { write(this.id, { counterAxisSpacing: space ?? this.itemSpacing }) },
}, { clipsContent: false, layoutWrap: 'NO_WRAP', itemSpacing: 0, primaryAxisAlignItems: 'MIN', counterAxisAlignItems: 'MIN', itemReverseZIndex: false, strokesIncludedInLayout: false, overflowDirection: 'NONE', overlayPositionType: 'CENTER', gridRowGap: 0, gridColumnGap: 0 })
mix('frame', mode(true, 'primaryAxisSizingMode'))
mix('frame', mode(false, 'counterAxisSizingMode'))
for (const [at, side] of SIDES.entries()) mix('frame', { get ['padding' + side]() { const { padding } = read(this.id); return Array.isArray(padding) ? padding[at] : padding ?? 0 }, set ['padding' + side](value) { write(this.id, { ['padding' + side]: value }) } })
for (const [name, key] of [['gridRowCount', 'gridRows'], ['gridColumnCount', 'gridColumns']]) mix('frame', { get [name]() { return read(this.id)[key]?.length ?? 0 }, set [name](count) { write(this.id, { [key]: count }) } })

mix('section', { get sectionContentsHidden() { return false } })

// ── Shapes ───────────────────────────────────────────────────────────────

const WHOLE = { startingAngle: 0, endingAngle: 2 * Math.PI, innerRadius: 0 }
/** Angles come rounded, and a ring must not get a gap from it. */
const unrounded = angle => [0, 1, 2, 4].flatMap(part => part ? [2 * Math.PI / part, -2 * Math.PI / part] : [0]).find(exact => Math.abs(exact - angle) < 0.001) ?? angle
mix('ellipse', { get arcData() { const arc = { ...WHOLE, ...read(this.id).arcData }; return { ...arc, startingAngle: unrounded(arc.startingAngle), endingAngle: unrounded(arc.endingAngle) } }, set arcData(arc) { write(this.id, { arcData: arc }) } })
mix('polygon', {}, { pointCount: 3 })
mix('star', {}, { innerRadius: 0.382 })
mix('boolean', {}, { booleanOperation: 'UNION' })

const ZERO = { x: 0, y: 0 }, pair = at => at ? { x: at[0], y: at[1] } : ZERO
mix('vector', {
  get vectorNetwork() {
    const { vertices, segments, regions } = call('get_vector', { id: this.id })
    return { vertices: vertices.map(({ style, ...vertex }) => vertex), segments: segments.map(s => ({ start: s.start, end: s.end, tangentStart: pair(s.tangentStart), tangentEnd: pair(s.tangentEnd) })), regions: regions.map(({ windingRule, loops }) => ({ windingRule, loops })) }
  },
  set vectorNetwork({ vertices, segments, regions = [] }) { write(this.id, { vectorNetwork: { vertices: vertices.map(({ x, y, strokeCap }) => strokeCap ? { x, y, strokeCap } : { x, y }), segments, regions: regions.map(({ windingRule, loops }) => ({ windingRule, loops })) } }) },
  async setVectorNetworkAsync(network) { this.vectorNetwork = network },
  get vectorPaths() { return pathsOf(this.vectorNetwork) },
  set vectorPaths(paths) { write(this.id, { svgPath: paths.map(path => path.data).join(' '), fillRule: paths.some(path => path.windingRule === 'EVENODD') ? 'EVENODD' : 'NONZERO' }) },
})

/** Path data of each region, or of every line when nothing is filled. */
function pathsOf({ vertices, segments, regions }) {
  const walk = loop => {
    let out = '', at = null, first = null
    for (const number of loop) {
      const { start, end, tangentStart, tangentEnd } = segments[number], isBack = at === end && at !== start
      const [from, to, leave, reach] = isBack ? [end, start, tangentEnd, tangentStart] : [start, end, tangentStart, tangentEnd]
      const a = vertices[from], b = vertices[to]
      if (at !== from) { out += `M ${a.x} ${a.y} `; first = from }
      out += same(leave, ZERO) && same(reach, ZERO) ? `L ${b.x} ${b.y} ` : `C ${a.x + leave.x} ${a.y + leave.y} ${b.x + reach.x} ${b.y + reach.y} ${b.x} ${b.y} `
      at = to
    }
    return at !== null && at === first ? out + 'Z' : out.trim()
  }
  if (regions.length) return regions.map(({ windingRule, loops }) => ({ windingRule, data: loops.map(walk).join(' ') }))
  return segments.length ? [{ windingRule: 'NONE', data: walk(segments.keys()) }] : []
}

/** Combine layers, and put the result into `parent`. */
export function combine(command, args, nodes, parent, index) {
  if (!nodes?.length) throw Error('at least one layer is needed')
  const ids = nodes.map(node => idOf(node)), { id, ids: many } = call(command, { ids, ...args }), made = find(id ?? many[0])
  if (parent && (index !== undefined || made.parent?.id !== idOf(parent, 'the parent'))) call('move_node', { id: made.id, parent: parent.id, ...index === undefined ? {} : { index } })
  return made
}
