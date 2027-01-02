// Copying and pasting layers, pictures, SVG and text.
import { ask, state } from './link.js'
import { attempt, say, t, why } from './dom.js'
import { queue } from './pointer.js'
import { toPage, view } from './view.js'
import { bare, openAside } from './files.js'
import { importInto, isAnimation, isCode, isPart, isWhole } from './imports.js'

/** Between a layer of the page and its pasted copy. */
const GAP = 40

let look = null

const isField = el => el?.closest?.('input, textarea, select, [contenteditable], dialog')
// Code that is shown can be selected and copied like any text.
const isText = el => isField(el) || el?.closest?.('pre')

export function startClipboard(canvas) {
  document.addEventListener('copy', event => { if (isText(event.target)) return; copy(event, false) })
  document.addEventListener('cut', event => { if (isText(event.target)) return; copy(event, true) })
  // Safari sends the events above without selected text only when these say so.
  for (const name of ['beforecopy', 'beforecut', 'beforepaste']) document.addEventListener(name, event => { if (!isText(event.target)) event.preventDefault() })
  // Text selected in the code would stay selected beside the canvas, and be copied instead of layers.
  canvas.addEventListener('pointerdown', () => { const chosen = getSelection(); if (chosen.anchorNode?.parentElement?.closest('pre')) chosen.removeAllRanges() })
  document.addEventListener('paste', event => {
    if (isField(event.target)) return
    event.preventDefault()
    const data = event.clipboardData, files = [...data.files], html = data.getData('text/html'), text = data.getData('text/plain')
    queue(() => paste({ files, html, text }))
  })
  const over = event => { if ([...event.dataTransfer.types].some(type => type === 'Files' || type === 'text/x-asset')) { event.preventDefault(); event.dataTransfer.dropEffect = 'copy' } }
  document.addEventListener('dragover', over)
  document.addEventListener('drop', event => {
    if (event.dataTransfer.types.includes('text/x-asset')) return
    if (!event.dataTransfer.files.length) return
    event.preventDefault()
    const files = [...event.dataTransfer.files], box = canvas.getBoundingClientRect(), at = toPage(event.clientX - box.left, event.clientY - box.top)
    attempt(async () => {
      const kinds = await Promise.all(files.map(async f => /\.(fig|inkplane)$/i.test(f.name) || isWhole(f.name) || (/\.json$/i.test(f.name) && !await isAnimation(f))))
      const document_ = files[kinds.indexOf(true)]
      if (document_) await openAside(document_)
      else queue(() => paste({ files }, at))
    })
  })
}

// The event only takes text that is ready at once, so the engine's answer follows through the
// asynchronous clipboard.
function copy(event, cut) {
  if (!state.selection.length) return
  event.preventDefault()
  copyLayers(cut)
}

export const copyLayers = cut => queue(async () => {
  const ids = [...state.selection]
  if (!ids.length) return
  const { html } = await ask('copy_nodes', { ids }), nodes = await Promise.all(ids.slice(0, 200).map(id => ask('get_node', { id })))
  const text = nodes.map(n => n.characters ?? n.name).join('\n')
  held = html
  last = { ids: ids.join(), layers: layersIn(html) }
  try { await navigator.clipboard.write([new ClipboardItem({ 'text/html': new Blob([html], { type: 'text/html' }), 'text/plain': new Blob([text], { type: 'text/plain' }) })]) } catch (error) { console.warn(error); say(t('시스템 클립보드를 쓸 수 없어 이 창에서만 붙여넣을 수 있습니다.')) }
  if (cut) await ask('delete_node', { ids })
})

let held = null
/** Layers copied or pasted last, and what the clipboard held then. */
let last = {}

const layersIn = html => html.match(/\(figma\)([^(]*)/)?.[1]

/** Layers pasted while they are still selected go beside themselves: in place, or on the page to the right. */
async function beside(html) {
  if (!state.selection.length || state.selection.join() !== last.ids || layersIn(html) !== last.layers) return null
  const { parent } = await ask('get_node', { id: state.selection[0] }), [x, y, w, h] = state.box
  if (parent.startsWith('I')) return null
  return parent === state.page ? { parent, at: [x + w * 1.5 + GAP, y + h / 2] } : { parent, at: [x + w / 2, y + h / 2] }
}

/** Where something pasted goes: into the selected frame, or the middle of the view. */
export async function target(at) {
  if (at) return { at, into: true }
  const point = toPage(view.width / 2, view.height / 2)
  if (state.selection.length !== 1) return { at: point }
  const node = await ask('get_node', { id: state.selection[0] })
  if (/^(FRAME|COMPONENT|SECTION)$/.test(node.type)) { const [x, y, w, h] = state.box; return { at: [x + w / 2, y + h / 2], parent: node.id } }
  // An instance takes nothing more, so it goes beside the one the layer is in.
  const { parent } = node.id.startsWith('I') ? await ask('get_node', { id: node.id.slice(1).split(';')[0] }) : node
  return { at: point, ...(parent ? { parent } : {}) }
}

export async function paste({ files = [], html = '', text = '' }, at) {
  const place = !at && html.includes('(figma)') && await beside(html) || await target(at)
  if (html.includes('(figma)')) {
    const { ids } = await ask('paste_nodes', { html, ...(place.parent ? { parent: place.parent } : {}), at: place.at })
    last = { ids: ids.join(), layers: layersIn(html) }
    await ask('set_selection', { ids })
    return
  }
  const made = []
  const add = async (source, name) => {
    const ids = await importInto(source, name, place.parent)
    await ask('drop_nodes', { ids, at: place.at, into: !!place.into })
    made.push(...ids)
  }
  // Code with a mistake stays text, where it can be corrected.
  const added = code => add(code, t('다이어그램')).then(() => true, error => { say(why(error), true); return false })
  for (const file of files) {
    if (isPart(file.name) || await isAnimation(file)) await add(file, bare(file.name))
    else if (/svg/.test(file.type) || /\.svg$/i.test(file.name)) made.push(await svg(await file.text(), place, file.name.replace(/\.svg$/i, '')))
    else if (file.type.startsWith('image/')) made.push(await picture(file, place, made.length * 20))
    else say(t('{0} 파일은 넣을 수 없습니다.', file.name), true)
  }
  if (!files.length && /^\s*(<\?xml[^>]*>\s*)?(<!--[\s\S]*?-->\s*)*<svg[\s>]/i.test(text)) made.push(await svg(text, place, 'SVG'))
  else if (!files.length && text && !(isCode(text) && await added(text))) {
    const { id } = await ask('create_node', { type: 'TEXT', characters: text.slice(0, 200000), ...(place.parent ? { parent: place.parent } : {}) })
    await drop(id, place)
    made.push(id)
  }
  if (made.length) await ask('set_selection', { ids: made })
}

/** Center something new on a point as part of the step that made it, with `into` in the frame there. */
export const drop = (id, { at, into = false }) => ask('drop_nodes', { ids: [id], at, into })

export async function svg(source, place, name) {
  const { id, skipped } = await ask('import_svg', { svg: source, name, ...(place.parent ? { parent: place.parent } : {}) })
  await drop(id, place)
  const lost = Object.values(skipped ?? {}).reduce((a, b) => a + (typeof b === 'number' ? b : 0), 0)
  if (lost) say(t('SVG에서 지원하지 않는 요소 {0}개를 제외했습니다.', lost), true)
  return id
}

export async function picture(file, place, shift = 0) {
  const { image, size } = await ask('take_image', { data: await file.arrayBuffer() })
  const { id } = await ask('create_node', { type: 'RECTANGLE', name: (file.name ?? t('이미지')).replace(/\.\w+$/, ''), width: size[0], height: size[1], fills: [{ type: 'IMAGE', image, scaleMode: 'FILL' }], ...(place.parent ? { parent: place.parent } : {}) })
  await drop(id, { ...place, at: [place.at[0] + shift, place.at[1] + shift] })
  return id
}

export const LOOK = ['fills', 'strokes', 'strokeWeight', 'strokeAlign', 'dashPattern', 'effects', 'cornerRadius', 'opacity', 'blendMode', 'fontFamily', 'fontStyle', 'fontSize', 'lineHeight', 'letterSpacing', 'textCase', 'textDecoration']

export async function lookOf(id) {
  const node = await ask('get_node', { id })
  const look = Object.fromEntries(LOOK.filter(key => node[key] !== undefined).map(key => [key, node[key]]))
  for (const key of ['fills', 'strokes', 'effects']) if (look[key]) look[key] = look[key].map(({ origin, ...rest }) => rest); else if (node.type !== 'GROUP') look[key] = []
  look.isText = node.type === 'TEXT'
  return look
}

export const copyLook = () => queue(async () => {
  if (!state.selection.length) return
  look = await lookOf(state.selection[0])
  say(t('모양을 복사했습니다.'))
})

/** Give a look to the selected layers. */
export async function wear({ isText, ...all }) {
  const commands = []
  for (const id of state.selection) {
    const { type } = await ask('get_node', { id }), set = { ...all }
    if (type !== 'TEXT' || !isText) for (const key of LOOK.slice(9)) delete set[key]
    if (!/FRAME|COMPONENT|INSTANCE|RECTANGLE/.test(type)) delete set.cornerRadius
    commands.push({ name: 'update_node', args: { id, set } })
  }
  await ask('apply_transaction', { commands, label: 'paste look', allowProblems: true })
}

export const pasteLook = () => queue(async () => {
  if (look) await wear(look)
  else say(t('먼저 레이어의 모양을 복사해 주세요.'))
})

export const pasteHeld = () => queue(async () => {
  try {
    const [item] = await navigator.clipboard.read()
    if (!item) return
    const get = async type => item.types.includes(type) ? (await item.getType(type)).text() : ''
    const image = item.types.find(type => type.startsWith('image/'))
    await paste({ html: await get('text/html'), text: await get('text/plain'), files: image ? [new File([await item.getType(image)], 'image.png', { type: image })] : [] })
  } catch (error) { if (held) await paste({ html: held }); else throw error }
})
