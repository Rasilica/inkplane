// Looks with a name that can be given to any layer: kept from a layer, or read from the plugin
// files of the first Inkplane. A file only holds values; a WASM one is run by itself, without
// anything of the document, and may only answer with a color.
import { createPlugin, wasmPlugin } from './stock.js'
import { ask, state } from './link.js'
import { attempt, dialog, h, icon, iconButton, say, t } from './dom.js'
import { chooseFile, fromScreen } from './color.js'
import { download } from './files.js'
import { LOOK, lookOf, wear } from './clipboard.js'
import { queue } from './pointer.js'

const KEY = 'inkplane.plugins', MOST = 64, LARGEST = 64 * 1024

const BUILT_IN = [['Indigo', { color: '#5146cc', stroke: 0 }], ['Soft shadow', { shadow: 16 }], ['Half tone', { opacity: 50 }], ['Frost', { blur: 6 }], ['Outline', { stroke: 4, color: '#5146cc' }],
  ['Lagoon', { color: '#008877', shadow: 12 }], ['Sunset', { color: '#ff583b', opacity: 85 }], ['Mist', { blur: 3, opacity: 65 }], ['Ink', { color: '#191a20', stroke: 0 }]].map(([name, set]) => createPlugin(name, set))

/** Check a plugin of either version. The engine checks the values when they are used. */
export function readPlugin(data) {
  if (data?.version === 1) return createPlugin(data.name, data.set)
  const { version, name, set } = data ?? {}
  const known = set && typeof set === 'object' && Object.keys(set).length && Object.keys(set).every(key => key === 'isText' || LOOK.includes(key))
  if (version !== 2 || typeof name !== 'string' || !name.trim() || name.length > 48 || !known) throw Error(t('모양 프리셋 파일이 아닙니다.'))
  return { version, name, set: { ...set } }
}

const FONTS = { 'system-ui': 'Pretendard Variable', 'sans-serif': 'Inter', serif: 'Georgia', monospace: 'Menlo' }
const solid = color => [{ type: 'SOLID', color }]

/** What a preset of the first Inkplane means for this layer. */
export function modern({ color, stroke, opacity, shadow, blur, gradient, rotation, flipX, flipY, font, fontSize, leading, tracking, alignText }, node) {
  const set = {}, isText = node.type === 'TEXT', has = node.fills?.length
  const old = (has ? node.fills : node.strokes)?.find(p => p.color)?.color ?? '#808080', ink = color ?? old
  const drawn = !isText && (stroke === undefined ? !has && node.strokes?.length : stroke > 0)
  if (color !== undefined || (stroke !== undefined && !isText)) { set[drawn ? 'strokes' : 'fills'] = solid(ink); if (!isText && stroke !== undefined) set[drawn ? 'fills' : 'strokes'] = [] }
  if (drawn && stroke) set.strokeWeight = stroke
  if (gradient) set[drawn ? 'strokes' : 'fills'] = [{ type: 'GRADIENT_LINEAR', angle: 45, stops: [{ position: 0, color: ink }, { position: 1, color: gradient }] }]
  if (opacity !== undefined) set.opacity = opacity / 100
  if (shadow !== undefined || blur !== undefined) {
    const gone = [shadow !== undefined && 'DROP_SHADOW', blur !== undefined && 'LAYER_BLUR']
    set.effects = [...(node.effects ?? []).filter(e => !gone.includes(e.type)), ...(shadow ? [{ type: 'DROP_SHADOW', color: '#00000088', offset: { x: 0, y: shadow * .65 }, radius: shadow }] : []), ...(blur ? [{ type: 'LAYER_BLUR', radius: blur * 2 }] : [])]
  }
  // Mirroring from left to right is mirroring from top to bottom and half a turn.
  if (rotation !== undefined || flipX || flipY) set.rotation = (rotation ?? node.rotation ?? 0) + (flipX ? 180 : 0)
  if (flipX !== undefined || flipY !== undefined) set.flipped = !!flipX !== !!flipY
  if (isText) {
    if (font) set.fontFamily = FONTS[font]
    if (fontSize) set.fontSize = fontSize
    if (leading) set.lineHeight = leading + '%'
    if (tracking !== undefined) set.letterSpacing = tracking
    if (alignText) set.textAlignHorizontal = alignText.toUpperCase()
  }
  return set
}

let own = null
function mine() {
  if (own) return own
  try { own = JSON.parse(localStorage.getItem(KEY) ?? '[]').slice(0, MOST).map(readPlugin) } catch (error) { console.warn(error); own = [] }
  return own
}

function keep(list) {
  own = list
  try { localStorage.setItem(KEY, JSON.stringify(list)) } catch (error) { console.warn(error); say(t('브라우저에 저장할 수 없어 이 창에서만 유지됩니다.'), true) }
}

function add(plugin) {
  const taken = new Set([...BUILT_IN, ...mine()].map(p => p.name))
  if (mine().length >= MOST) throw Error(t('모양 프리셋은 {0}개까지 보관할 수 있습니다.', MOST))
  let name = plugin.name
  for (let i = 2; taken.has(name); i++) name = `${plugin.name.slice(0, 44)} ${i}`
  keep([...mine(), { ...plugin, name }])
}

export const applyPlugin = ({ version, name, set }) => queue(async () => {
  if (!state.selection.length) { say(t('먼저 레이어를 선택해 주세요.')); return }
  if (version === 2) { await wear(set); return }
  const nodes = await Promise.all(state.selection.map(id => ask('get_node', { id })))
  const commands = nodes.map(node => ({ name: 'update_node', args: { id: node.id, set: modern(set, node) } })).filter(c => Object.keys(c.args.set).length)
  if (commands.length) await ask('apply_transaction', { commands, label: name, allowProblems: true })
})

async function keepLook() {
  if (!state.selection.length) { say(t('먼저 레이어를 선택해 주세요.')); return }
  const [look, { name }] = await Promise.all([lookOf(state.selection[0]), ask('get_node', { id: state.selection[0] })])
  // A picture belongs to its document.
  for (const key of ['fills', 'strokes']) if (look[key]) look[key] = look[key].filter(p => !p.image).map(({ variable, ...paint }) => paint)
  if (look.effects) look.effects = look.effects.map(({ variable, ...effect }) => effect)
  add(readPlugin({ version: 2, name: name.slice(0, 48).trim() || t('모양'), set: look }))
}

async function openPlugin() {
  for (const file of await chooseFile('.json,.wasm', true)) {
    if (file.size > LARGEST) throw Error(t('모양 프리셋 파일이 아닙니다.'))
    if (/\.wasm$/i.test(file.name)) { add(await wasmPlugin(file)); continue }
    let data
    try { data = JSON.parse(await file.text()) } catch { throw Error(t('모양 프리셋 파일이 아닙니다.')) }
    add(readPlugin(data))
  }
}

export function openPlugins() {
  const rows = h('div'), then = work => () => attempt(async () => { await work(); draw() })
  const row = (one, removable) => h('div.item', h('button.wide', { type: 'button', onclick: () => applyPlugin(one) }, icon('swatch-book', 15), h('span.name', one.name)),
    iconButton('download', t('{0} 내보내기', one.name), () => download(new Blob([JSON.stringify(one)], { type: 'application/json' }), one.name.replace(/[\\/:*?"<>|]/g, '-') + '.plugin.json')),
    removable && iconButton('trash-2', t('지우기'), then(() => keep(mine().filter(p => p !== one)))))
  const draw = () => rows.replaceChildren(...mine().map(p => row(p, true)), ...BUILT_IN.map(p => row(p)))
  draw()
  dialog(t('모양 프리셋'), h('div', h('p.hint', t('이름을 누르면 선택한 레이어의 채우기, 테두리, 효과가 바뀝니다.')), rows, h('div.row', h('button', { type: 'button', onclick: then(openPlugin) }, t('파일 열기…')), h('button.primary', { type: 'button', onclick: then(keepLook) }, t('선택한 레이어의 모양 보관')))))
}

/** Take a color from the screen for the selected layers, or for the page. */
export async function pickColor() {
  if (!globalThis.EyeDropper) { say(t('이 브라우저에서는 화면에서 색상을 고를 수 없습니다.'), true); return }
  let color
  try { color = fromScreen((await new EyeDropper().open()).sRGBHex) } catch { return /* closed without a color */ }
  if (state.selection.length) applyPlugin({ version: 1, name: 'color', set: { color } })
  else queue(() => ask('update_node', { id: state.page, set: { background: color } }))
}
