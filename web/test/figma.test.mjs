// The objects scripts work with, on a real engine.
import assert from 'node:assert/strict'
import test from 'node:test'
import { engine } from './engine.mjs'
import { figmaApi, waits } from '../sandbox/figma.js'
import { textOf } from '../sandbox/say.js'
import { call, enter, world } from '../sandbox/world.js'

const one = await engine(), heard = []
enter({ ask: one.ask, picture: hash => one.call('image', hash), page: '0:1', say: (level, parts) => heard.push([level, ...parts]) })
const figma = figmaApi(), { mixed } = figma
const red = { r: 1, g: 0, b: 0 }, solid = color => [{ type: 'SOLID', color }]
const PIXEL = 'iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNkYPhfDwAChwGA60e6kgAAAABJRU5ErkJggg=='
const near = (a, b) => assert.ok(Math.abs(a - b) < 0.01, `${a} is not ${b}`)
/** Only the named properties of an object. */
const some = (object, ...names) => Object.fromEntries(names.map(name => [name, object[name]]))

test('new layers are as Figma makes them', () => {
  const rect = figma.createRectangle(), frame = figma.createFrame(), line = figma.createLine(), text = figma.createText(), section = figma.createSection()
  assert.deepEqual([rect.type, rect.name, rect.x, rect.width, rect.height, rect.parent === figma.currentPage], ['RECTANGLE', 'Rectangle', 0, 100, 100, true])
  near(rect.fills[0].color.r, 217 / 255)
  assert.deepEqual([frame.clipsContent, frame.fills[0].color, line.height, line.strokes.length, text.fontSize, text.characters, section.width], [true, { r: 1, g: 1, b: 1 }, 0, 1, 12, '', 496])
  assert.deepEqual(['createEllipse', 'createPolygon', 'createStar', 'createVector', 'createComponent', 'createSlice'].map(make => figma[make]().type), ['ELLIPSE', 'POLYGON', 'STAR', 'VECTOR', 'COMPONENT', 'SLICE'])
  assert.deepEqual(['fills' in rect, 'children' in rect, 'characters' in text], [true, false, true])
  assert.throws(() => { 'use strict'; rect.colour = 3 }, TypeError)
})

test('layers stand in frames, groups and turned around', () => {
  const frame = figma.createFrame(), box = figma.createRectangle()
  frame.x = 50; box.x = 120
  frame.appendChild(box)
  assert.deepEqual([box.x, box.parent === frame, frame.children[0] === box], [120, true, true])
  box.rotation = 90
  assert.deepEqual([box.rotation, box.relativeTransform], [90, [[0, 1, 120], [-1, 0, 0]]])
  box.relativeTransform = [[-1, 0, 60], [0, 1, 5]]
  assert.deepEqual([box.relativeTransform, box.absoluteTransform[0][2]], [[[-1, 0, 60], [0, 1, 5]], 110])

  const [a, b] = [100, 300].map(x => Object.assign(figma.createRectangle(), { x })), group = figma.group([a, b], figma.currentPage, 0)
  assert.deepEqual([group.x, group.width, a.x, b.x, figma.currentPage.children[0] === group], [100, 300, 100, 300, true])
  b.x = 400
  group.x = 0
  assert.deepEqual([group.width, a.x, b.x], [400, 0, 300])
  assert.deepEqual([figma.ungroup(group), a.parent === figma.currentPage, a.x], [[a, b], true, 0])
  assert.throws(() => a.appendChild(b), TypeError)
  assert.throws(() => frame.appendChild({}), /has to be a layer/)
  assert.throws(() => box.resize(-1, 2), RangeError)
})

test('auto layout follows the words of Figma', () => {
  const list = figma.createAutoLayout('VERTICAL', { itemSpacing: 6 }), [a, b] = [1, 2].map(() => figma.createRectangle())
  assert.deepEqual(some(list, 'layoutMode', 'itemSpacing', 'paddingTop', 'primaryAxisSizingMode', 'counterAxisSizingMode'), { layoutMode: 'VERTICAL', itemSpacing: 6, paddingTop: 0, primaryAxisSizingMode: 'AUTO', counterAxisSizingMode: 'AUTO' })
  Object.assign(list, { paddingLeft: 8, paddingRight: 8, paddingTop: 4, counterAxisAlignItems: 'CENTER' })
  list.appendChild(a); list.appendChild(b)
  a.resize(40, 20)
  b.layoutAlign = 'STRETCH'
  assert.deepEqual([list.width, list.height, a.x, b.y, b.layoutAlign, b.layoutGrow], [116, 130, 38, 30, 'STRETCH', 0])
  list.resize(300, list.height)
  assert.deepEqual([list.counterAxisSizingMode, list.primaryAxisSizingMode, b.width], ['FIXED', 'AUTO', 284])
  list.primaryAxisSizingMode = 'FIXED'
  list.resize(300, 400)
  b.layoutGrow = 1
  assert.deepEqual([b.height, b.layoutSizingVertical, a.y], [370, 'FILL', 4])
  a.layoutPositioning = 'ABSOLUTE'
  a.x = 200
  assert.deepEqual([a.x, b.y], [200, 4])

  const wrap = figma.createAutoLayout()
  Object.assign(wrap, { layoutWrap: 'WRAP', itemSpacing: 5, counterAxisSpacing: 9 })
  wrap.resize(210, 50)
  for (let i = 0; i < 3; i++) wrap.appendChild(figma.createRectangle())
  wrap.counterAxisSizingMode = 'AUTO'
  assert.deepEqual([wrap.height, wrap.counterAxisSpacing, wrap.children[2].y], [209, 9, 109])
  const grid = figma.createFrame()
  Object.assign(grid, { layoutMode: 'GRID', gridColumnCount: 2, gridRowCount: 2 })
  assert.deepEqual([grid.gridColumnCount, grid.gridRowCount, grid.layoutMode], [2, 2, 'GRID'])
  assert.throws(() => { figma.createFrame().primaryAxisSizingMode = 'AUTO' }, /needs layoutMode/)
})

test('colors, strokes, corners and effects go both ways', () => {
  const frame = figma.createFrame()
  frame.fills = [{ type: 'GRADIENT_RADIAL', gradientTransform: [[1, 0, 0], [0, 1, 0]], gradientStops: [{ position: 0, color: { ...red, a: 1 } }, { position: 1, color: { r: 0, g: 0, b: 1, a: 0 } }] }, { ...figma.util.solidPaint('#0f0'), opacity: 0.5 }]
  assert.deepEqual([frame.fills[0].type, frame.fills[0].gradientTransform, frame.fills[0].gradientStops[1].color, frame.fills[1].color, frame.fills[1].opacity], ['GRADIENT_RADIAL', [[1, 0, 0], [0, 1, 0]], { r: 0, g: 0, b: 1, a: 0 }, { r: 0, g: 1, b: 0 }, 0.5])
  frame.strokes = solid(red)
  frame.strokeTopWeight = 4
  assert.deepEqual([frame.strokeWeight === mixed, frame.strokeTopWeight, frame.strokeLeftWeight, frame.strokeAlign], [true, 4, 1, 'INSIDE'])
  frame.strokeWeight = 2
  frame.cornerRadius = 8
  frame.topLeftRadius = 0
  assert.deepEqual([frame.strokeTopWeight, frame.cornerRadius === mixed, frame.topLeftRadius, frame.topRightRadius], [2, true, 0, 8])
  frame.effects = [{ type: 'DROP_SHADOW', color: { r: 0, g: 0, b: 0, a: 1 }, offset: { x: 0, y: 4 }, radius: 4, spread: 1, visible: true, blendMode: 'NORMAL' }, { type: 'LAYER_BLUR', radius: 3, visible: false }]
  assert.deepEqual(frame.effects.map(e => some(e, 'type', 'offset', 'spread', 'radius', 'visible')), [{ type: 'DROP_SHADOW', offset: { x: 0, y: 4 }, spread: 1, radius: 4, visible: true }, { type: 'LAYER_BLUR', offset: undefined, spread: undefined, radius: 3, visible: false }])
  frame.effects = frame.effects.slice(0, 1)
  assert.deepEqual([frame.absoluteBoundingBox, frame.absoluteRenderBounds], [{ x: 0, y: 0, width: 100, height: 100 }, { x: -7, y: -3, width: 114, height: 114 }])
  frame.layoutGrids = [{ pattern: 'GRID', sectionSize: 8, visible: true, color: { ...red, a: 1 } }]
  assert.deepEqual(frame.layoutGrids, [{ pattern: 'GRID', sectionSize: 8, visible: true, color: { ...red, a: 1 } }])
  assert.throws(() => { frame.fills = [{ type: 'NOPE' }] }, /NOPE/)
  assert.throws(() => { frame.fills = red }, /have to be a list/)
  assert.throws(() => figma.util.rgb('blue'), /is not a color/)
  assert.deepEqual([figma.util.rgba('#ff000000').a, figma.util.rgb('#F00')], [0, red])
})

test('everything a layer has of its own can be read back', () => {
  const box = figma.createRectangle()
  box.strokes = solid(red)
  const set = { name: 'x', opacity: 0.5, blendMode: 'MULTIPLY', locked: true, visible: false, constrainProportions: true, isMask: true, maskType: 'LUMINANCE', cornerSmoothing: 0.6, strokeCap: 'ROUND', strokeJoin: 'BEVEL', dashPattern: [4, 2], minWidth: null, exportSettings: [{ format: 'PNG', suffix: '@2x', contentsOnly: true, constraint: { type: 'SCALE', value: 2 } }] }
  Object.assign(box, set)
  assert.deepEqual(some(box, ...Object.keys(set)), set)
  const star = figma.createStar(), ring = figma.createEllipse()
  Object.assign(star, { pointCount: 7, innerRadius: 0.5 })
  ring.arcData = { ...ring.arcData, innerRadius: 0.5 }
  assert.deepEqual([star.pointCount, star.innerRadius, ring.arcData], [7, 0.5, { startingAngle: 0, endingAngle: 2 * Math.PI, innerRadius: 0.5 }])
  const frame = figma.createFrame(), corner = figma.createRectangle()
  frame.appendChild(corner)
  corner.resize(20, 20)
  corner.constraints = { horizontal: 'MAX', vertical: 'STRETCH' }
  frame.resize(200, 200)
  frame.devStatus = { type: 'READY_FOR_DEV' }
  assert.deepEqual([frame.devStatus, box.devStatus], [{ type: 'READY_FOR_DEV' }, null])
  assert.deepEqual([corner.x, corner.height, corner.constraints], [100, 120, { horizontal: 'MAX', vertical: 'STRETCH' }])
})

test('texts are styled as a whole and in parts', async () => {
  const text = figma.createText()
  text.characters = 'Hello world'
  text.textAutoResize = 'HEIGHT'
  text.resize(50, 10)
  assert.deepEqual([text.width, text.textAutoResize, text.height > 20], [50, 'HEIGHT', true])
  Object.assign(text, { fontName: { family: 'Inter', style: 'Bold' }, textAlignHorizontal: 'CENTER', textCase: 'UPPER', letterSpacing: { unit: 'PERCENT', value: 5 }, lineHeight: { unit: 'PIXELS', value: 20 } })
  assert.deepEqual([text.fontName, text.fontWeight, text.letterSpacing, text.lineHeight, text.hasMissingFont], [{ family: 'Inter', style: 'Bold' }, 700, { unit: 'PERCENT', value: 5 }, { unit: 'PIXELS', value: 20 }, false])
  text.setRangeFontSize(0, 5, 30)
  text.setRangeFills(0, 5, solid(red))
  text.setRangeHyperlink(6, 11, { type: 'URL', value: 'https://a.b' })
  assert.deepEqual([text.fontSize === mixed, text.fills === mixed, text.getRangeFontSize(0, 5), text.getRangeFontSize(4, 7) === mixed, text.getRangeHyperlink(6, 11)], [true, true, 30, true, { type: 'URL', value: 'https://a.b' }])
  assert.deepEqual(text.getStyledTextSegments(['fontSize', 'hyperlink']), [{ characters: 'Hello', start: 0, end: 5, fontSize: 30, hyperlink: null }, { characters: ' ', start: 5, end: 6, fontSize: 12, hyperlink: null }, { characters: 'world', start: 6, end: 11, fontSize: 12, hyperlink: { type: 'URL', value: 'https://a.b' } }])
  text.insertCharacters(5, '!!')
  text.deleteCharacters(0, 1)
  assert.equal(text.characters, 'ello!! world')
  text.characters = 'a\nb\nc'
  text.setRangeListOptions(0, 3, { type: 'ORDERED' })
  text.setRangeIndentation(2, 3, 2)
  assert.deepEqual([text.getRangeListOptions(0, 3), text.getRangeListOptions(0, 5) === mixed, text.getRangeIndentation(2, 3)], [{ type: 'ORDERED' }, true, 2])
  assert.deepEqual(text.getStyledTextSegments(['listOptions', 'indentation']).map(s => [s.characters, s.listOptions.type, s.indentation]), [['a\n', 'ORDERED', 1], ['b\n', 'ORDERED', 2], ['c', 'NONE', 0]])
  assert.deepEqual(text.getRangeAllFontNames(0, 5), [{ family: 'Inter', style: 'Bold' }])
  assert.throws(() => text.getRangeFontSize(3, 30), RangeError)
  assert.throws(() => text.getStyledTextSegments(['nope']), /no segments of nope/)
  assert.throws(() => { text.lineHeight = { unit: 'EM', value: 1 } }, /\{unit, value\}/)
  assert.throws(() => { text.fontName = 'Inter' }, /\{family, style\}/)
  await figma.loadFontAsync({ family: 'Inter', style: 'Bold' })
  await figma.loadFontAsync({ family: 'Nope', style: 'Bold' })
  assert.deepEqual([heard.splice(0), (await figma.listAvailableFontsAsync()).some(f => f.fontName.family === 'Inter' && f.fontName.style === 'Bold')], [[['warn', 'the font Nope is not here; another one takes its place']], true])
})

test('components have properties that their instances set', async () => {
  const card = figma.createComponent(), label = figma.createText(), dot = figma.createEllipse()
  card.name = 'Card'
  label.characters = 'Title'
  card.appendChild(label); card.appendChild(dot)
  const title = card.addComponentProperty('Text', 'TEXT', 'Title'), shows = card.addComponentProperty('Dot', 'BOOLEAN', true)
  assert.match(title, /^Text#\d+:\d+$/)
  label.componentPropertyReferences = { characters: title }
  dot.componentPropertyReferences = { visible: shows }
  assert.deepEqual([card.componentPropertyDefinitions, label.componentPropertyReferences], [{ [title]: { type: 'TEXT', defaultValue: 'Title' }, [shows]: { type: 'BOOLEAN', defaultValue: true } }, { characters: title }])
  const copy = card.createInstance()
  copy.setProperties({ [title]: 'Changed', [shows]: false })
  assert.deepEqual([copy.componentProperties[title].value, copy.componentProperties[shows].value, copy.children.map(n => n.visible), copy.findOne(n => n.type === 'TEXT').characters], ['Changed', false, [true, false], 'Changed'])
  assert.deepEqual([copy.mainComponent === card, await card.getInstancesAsync(), copy.children[0].parent === copy], [true, [copy], true])
  figma.skipInvisibleInstanceChildren = true
  assert.equal(copy.findAll().length, 1)
  figma.skipInvisibleInstanceChildren = false
  copy.children[0].fontSize = 20
  const next = card.editComponentProperty(title, { name: 'Label', defaultValue: 'New' })
  card.deleteComponentProperty(shows)
  assert.deepEqual([next.split('#')[0], Object.keys(card.componentPropertyDefinitions), copy.componentProperties[next].value, copy.children[0].fontSize], ['Label', [next], 'Changed', 20])
  copy.resetOverrides()
  assert.equal(copy.children[0].fontSize, 12)
  const free = copy.clone().detachInstance()
  assert.deepEqual([free.type, free.children.length, free.id === copy.id], ['FRAME', 2, false])
  assert.throws(() => card.deleteComponentProperty('Nope'), /no property Nope/)
  const frame = figma.createFrame(), made = figma.createComponentFromNode(frame)
  assert.deepEqual([made.type, made.id === frame.id], ['COMPONENT', true])
})

test('variants are one set, and instances change between them', () => {
  const [small, large] = ['S', 'L'].map((size, i) => Object.assign(figma.createComponent(), { name: `Size=${size}`, x: 200 * i }))
  const set = figma.combineAsVariants([small, large], figma.currentPage), copy = small.createInstance()
  assert.deepEqual([set.type, set.children, set.defaultVariant === small, set.componentPropertyDefinitions], ['COMPONENT_SET', [small, large], true, { Size: { type: 'VARIANT', defaultValue: 'S', variantOptions: ['S', 'L'] } }])
  copy.setProperties({ Size: 'L' })
  assert.deepEqual([copy.mainComponent === large, copy.variantProperties, large.variantProperties, set.variantGroupProperties], [true, { Size: 'L' }, { Size: 'L' }, { Size: { values: ['S', 'L'] } }])
  copy.swapComponent(small)
  assert.deepEqual(copy.componentProperties, { Size: { type: 'VARIANT', value: 'S', boundVariables: {} } })
})

test('styles are made, used, found and removed', async () => {
  const paint = figma.createPaintStyle(), type = figma.createTextStyle(), effect = figma.createEffectStyle(), guide = figma.createGridStyle()
  Object.assign(paint, { name: 'Brand/Main', paints: solid(red), description: 'd' })
  Object.assign(type, { fontSize: 33, fontName: { family: 'Inter', style: 'Bold' }, lineHeight: { unit: 'PERCENT', value: 120 } })
  effect.effects = [{ type: 'LAYER_BLUR', radius: 4, visible: true }]
  guide.layoutGrids = [{ pattern: 'COLUMNS', alignment: 'STRETCH', gutterSize: 10, count: 3, offset: 0, visible: true, color: { ...red, a: 1 } }]
  const box = figma.createFrame(), text = figma.createText()
  text.characters = 'q'
  box.fillStyleId = paint.id
  await box.setStrokeStyleIdAsync(paint.id)
  box.effectStyleId = effect.id
  text.textStyleId = type.id
  assert.deepEqual([paint.name, paint.description, box.fills[0].color, box.strokes[0].color, box.fillStyleId === paint.id, text.fontSize, text.lineHeight, box.effects.length, guide.layoutGrids[0].count], ['Brand/Main', 'd', red, red, true, 33, { unit: 'PERCENT', value: 120 }, 1, 3])
  assert.deepEqual([figma.getLocalPaintStyles().length, (await figma.getLocalTextStylesAsync()).length, figma.getStyleById(paint.id).name, figma.getStyleById('9:9')], [1, 1, 'Brand/Main', null])
  assert.deepEqual((await paint.getStyleConsumersAsync()).map(one => one.node), [box])
  paint.remove()
  assert.deepEqual([figma.getLocalPaintStyles(), box.fills[0].color], [[], red])
})

test('variables have values in modes and are bound to layers', async () => {
  const theme = figma.variables.createVariableCollection('Theme'), dark = theme.addMode('Dark'), light = theme.defaultModeId
  theme.renameMode(light, 'Light')
  const back = figma.variables.createVariable('bg', theme, 'COLOR'), front = figma.variables.createVariable('surface', theme, 'COLOR'), gap = figma.variables.createVariable('gap', theme, 'FLOAT')
  back.setValueForMode(light, { r: 1, g: 1, b: 1 })
  back.setValueForMode(dark, { r: 0, g: 0, b: 0, a: 1 })
  for (const mode of [light, dark]) front.setValueForMode(mode, figma.variables.createVariableAlias(back))
  gap.setValueForMode(light, 12)
  assert.deepEqual([theme.modes.map(m => m.name), back.valuesByMode[dark], front.valuesByMode[light], gap.resolvedType], [['Light', 'Dark'], { r: 0, g: 0, b: 0, a: 1 }, { type: 'VARIABLE_ALIAS', id: back.id }, 'FLOAT'])
  const frame = figma.createAutoLayout()
  frame.setBoundVariable('itemSpacing', gap)
  frame.fills = [figma.variables.setBoundVariableForPaint(figma.util.solidPaint('#123456'), 'color', front)]
  assert.deepEqual([frame.itemSpacing, frame.fills[0].color, frame.boundVariables], [12, { r: 1, g: 1, b: 1 }, { itemSpacing: { type: 'VARIABLE_ALIAS', id: gap.id }, fills: [{ type: 'VARIABLE_ALIAS', id: front.id }] }])
  frame.setExplicitVariableModeForCollection(theme, dark)
  assert.deepEqual([frame.fills[0].color, frame.explicitVariableModes, front.resolveForConsumer(frame)], [{ r: 0, g: 0, b: 0 }, { [theme.id]: dark }, { value: { r: 0, g: 0, b: 0, a: 1 }, resolvedType: 'COLOR' }])
  frame.setBoundVariable('itemSpacing', null)
  assert.deepEqual([(await figma.variables.getLocalVariablesAsync('FLOAT')).map(v => v.name), frame.boundVariables.itemSpacing], [['gap'], undefined])
})

test('shapes are joined, drawn from paths and read from SVG', () => {
  const [a, b] = [0, 50].map(x => Object.assign(figma.createRectangle(), { x })), union = figma.union([a, b], figma.currentPage)
  assert.deepEqual([union.type, union.booleanOperation, union.width, union.children.length], ['BOOLEAN_OPERATION', 'UNION', 150, 2])
  const flat = figma.flatten([union])
  assert.deepEqual([flat.type, flat.width, union.removed, a.removed], ['VECTOR', 150, true, true])
  assert.throws(() => union.name, /does not exist/)
  const path = figma.createVector()
  path.vectorPaths = [{ windingRule: 'EVENODD', data: 'M 0 100 L 100 100 L 50 0 Z' }]
  assert.deepEqual([path.width, path.height, path.vectorPaths], [100, 100, [{ windingRule: 'EVENODD', data: 'M 0 100 L 100 100 L 50 0 L 0 100 Z' }]])
  path.vectorNetwork = { vertices: [{ x: 0, y: 0 }, { x: 50, y: 0 }], segments: [{ start: 0, end: 1, tangentStart: { x: 0, y: 20 }, tangentEnd: { x: 0, y: 20 } }] }
  assert.deepEqual([path.vectorNetwork.regions, path.vectorPaths[0].windingRule, path.vectorPaths[0].data.includes('C')], [[], 'NONE', true])
  const icon = figma.createNodeFromSvg('<svg width="24" height="24"><path d="M2 2L20 2L11 20Z" fill="red"/></svg>')
  assert.deepEqual([icon.type, icon.width, icon.findOne(n => n.type === 'VECTOR').vectorNetwork.regions.length], ['FRAME', 24, 1])
  const line = figma.createFrame()
  line.strokes = solid(red)
  assert.deepEqual([line.outlineStroke().type, line.type, figma.createRectangle().outlineStroke()], ['VECTOR', 'FRAME', null])
})

test('pictures go in and out', async () => {
  const image = figma.createImage(figma.base64Decode(PIXEL)), box = figma.createRectangle()
  box.fills = [{ type: 'IMAGE', imageHash: image.hash, scaleMode: 'FILL' }]
  assert.deepEqual([box.fills[0].imageHash, await figma.getImageByHash(image.hash).getSizeAsync(), figma.base64Encode(await image.getBytesAsync())], [image.hash, { width: 1, height: 1 }, PIXEL])
  const png = await box.exportAsync({ format: 'PNG', constraint: { type: 'SCALE', value: 2 } })
  assert.deepEqual([[...png.slice(1, 4)], new DataView(png.buffer, png.byteOffset).getUint32(16)], [[80, 78, 71], 200])
  assert.match(await box.exportAsync({ format: 'SVG_STRING' }), /^<svg /)
  await assert.rejects(box.exportAsync({ format: 'GIF' }), /cannot write GIF/)
  assert.throws(() => figma.createImage([1]), TypeError)
  assert.throws(() => figma.createImageAsync('https://a.b/c.png'), /no network/)
  assert.throws(() => figma.ui.postMessage(1), /no window/)
})

test('prototypes keep what a click does', () => {
  const from = figma.createFrame(), to = figma.createFrame()
  const reactions = [{ trigger: { type: 'ON_CLICK' }, actions: [{ type: 'NODE', destinationId: to.id, navigation: 'NAVIGATE', transition: { type: 'PUSH', direction: 'LEFT', matchLayers: false, easing: { type: 'EASE_IN' }, duration: 0.4 }, preserveScrollPosition: false }] }, { trigger: { type: 'ON_HOVER' }, actions: [{ type: 'URL', url: 'https://a.b' }] }]
  from.reactions = reactions
  assert.deepEqual(from.reactions.map(({ trigger, actions }) => ({ trigger, actions })), reactions)
  assert.deepEqual(call('get_node', { id: from.id }).reactions[0].transition, 'PUSH_FROM_RIGHT')
})

test('data of plugins stays with a layer and can be searched for', () => {
  const box = figma.createRectangle()
  box.setPluginData('a', '1')
  box.setSharedPluginData('ns', 'b', '2')
  assert.deepEqual([box.getPluginData('a'), box.getPluginData('z'), box.getPluginDataKeys(), box.getSharedPluginData('ns', 'b'), box.getSharedPluginDataKeys('ns')], ['1', '', ['a'], '2', ['b']])
  assert.deepEqual([figma.currentPage.findAllWithCriteria({ pluginData: {} }), figma.currentPage.findAllWithCriteria({ types: ['RECTANGLE'], sharedPluginData: { namespace: 'ns', keys: ['b'] } })], [[box], [box]])
  box.setPluginData('a', '')
  box.setSharedPluginData('ns', 'b', '')
  assert.equal(call('get_node', { id: box.id }).pluginData, undefined)
  assert.throws(() => box.setPluginData('a', 1), TypeError)
})

test('pages, copies and the selection', async () => {
  const page = figma.createPage(), first = figma.currentPage
  page.name = 'Two'
  await figma.setCurrentPageAsync(page)
  const box = figma.createFrame(), inner = figma.createText()
  inner.characters = 'ab'
  box.x = 30
  box.appendChild(inner)
  inner.x = 5
  page.selection = [box]
  assert.deepEqual([box.parent === page, figma.root.children, page.selection, first.selection], [true, [first, page], [box], []])
  const copy = inner.clone()
  assert.deepEqual([copy.parent === page, copy.x, box.children.length], [true, 5, 1])
  box.rescale(2)
  assert.deepEqual([box.x, box.width, inner.fontSize, figma.getNodeById(inner.id) === inner, figma.getNodeById('9:9')], [30, 200, 24, true, null])
  page.backgrounds = solid(red)
  assert.deepEqual([page.backgrounds[0].color, page.findChildren(n => n.type === 'TEXT'), page.findChild(() => false)], [red, [copy], null])
  box.remove()
  assert.deepEqual([page.selection, world.selection], [[], [box.id]])
  figma.viewport.center = { x: 10, y: 20 }
  figma.viewport.zoom = 2
  figma.viewport.scrollAndZoomIntoView([copy])
  assert.deepEqual([figma.viewport.bounds, world.shows], [{ x: -240, y: -180, width: 500, height: 400 }, [copy.id]])
})

test('values are told in a way people can read', () => {
  const box = Object.assign(figma.createRectangle(), { name: '상자' }), ring = { a: 1 }
  ring.self = ring
  assert.deepEqual([textOf('a'), textOf(['a', 1, null]), textOf(box), textOf(ring), textOf(new Map([['k', 2]])), textOf(new Uint8Array(3)), textOf(Error('no')), textOf(10n), textOf(mixed)],
    ['a', '["a", 1, null]', `RECTANGLE "상자" (${box.id})`, '{ a: 1, self: (itself) }', '{ k: 2 }', 'Uint8Array of 3', 'Error: no', '10n', 'Symbol(figma.mixed)'])
  box.remove()
  assert.equal(textOf(box), `RECTANGLE that is gone (${box.id})`)
  figma.closePlugin('bye')
  assert.deepEqual(waits, { closed: true, message: 'bye' })
})
