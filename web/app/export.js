// Saving layers as pictures and documents.
import { ask, state } from './link.js'
import { attempt, dialog, h, icon, iconButton, say, t } from './dom.js'
import { change } from './edits.js'
import { check, numberField, row, section, selectField, textField } from './fields.js'
import { download } from './files.js'
import { saveMarkdown } from './specs.js'

const FORMATS = ['PNG', 'JPG', 'WEBP', 'SVG', 'PDF', 'PPTX'], MIMES = { PNG: 'image/png', JPG: 'image/jpeg', WEBP: 'image/webp', SVG: 'image/svg+xml', PDF: 'application/pdf', PPTX: 'application/vnd.openxmlformats-officedocument.presentationml.presentation', LOTTIE: 'application/json', DOTLOTTIE: 'application/zip+dotlottie' }
const ENDINGS = { LOTTIE: 'json', DOTLOTTIE: 'lottie' }, ending = format => ENDINGS[format] ?? format.toLowerCase()
// Figma files have no name for these, so a layer cannot remember them.
const KEPT = FORMATS.filter(f => !/WEBP|PPTX/.test(f))
const isPicture = format => !/SVG|PDF|PPTX|MD|LOTTIE/.test(format), isTogether = format => /PDF|PPTX/.test(format)
/** A name for a file. */
export const clean = name => name.replace(/[\\/:*?"<>|\u0000-\u001f]/g, '-').trim().slice(0, 120) || 'layer'

export function exportSection(nodes) {
  const list = nodes[0].exportSettings ?? [], store = exportSettings => change({ exportSettings })
  return section(t('내보내기'), iconButton('plus', t('내보내기 설정 추가'), () => store([...list, { format: 'PNG', scale: list.length ? 2 : 1, suffix: list.length ? '@2x' : '' }])),
    list.map((one, index) => {
      const set = more => store(list.map((e, i) => i === index ? { ...e, ...more } : e))
      return h('div.item', numberField({ label: t('배율'), mark: '×', key: 'scale' + index, value: one.scale ?? 1, min: .01, max: 16, set: scale => set({ scale }) }), textField({ label: t('이름 뒤에 붙일 글자'), key: 'suffix' + index, value: one.suffix, placeholder: '@2x', set: suffix => set({ suffix }) }),
        selectField({ label: t('형식'), key: 'format' + index, value: one.format, options: KEPT.map(f => [f, f]), set: format => set({ format }) }), iconButton('minus', t('지우기'), () => store(list.filter((_, i) => i !== index))))
    }),
    list.length > 0 && h('button.wide', { type: 'button', onclick: () => attempt(() => saveAll(nodes)) }, icon('download', 15), nodes.length > 1 ? t('레이어 {0}개 내보내기', nodes.length) : t('{0} 내보내기', nodes[0].name)))
}

async function saveAll(nodes) {
  for (const node of nodes) for (const one of node.exportSettings ?? []) await saveOne(node, one)
}

async function saveOne(node, { format, scale = 1, suffix = '' }, more = {}) {
  const data = await ask('export', { args: { id: node.id, format, ...(isPicture(format) ? { scale } : {}), ...more } })
  download(new Blob([data], { type: MIMES[format] }), clean(node.name + suffix) + '.' + ending(format))
}

/** Ask how to save the selection, or the whole page when nothing is selected. */
export async function openExport() {
  const ids = state.selection.length ? [...state.selection] : null
  const nodes = ids ? await Promise.all(ids.map(id => ask('get_node', { id }))) : [{ ...await ask('get_node', { id: state.page }), id: state.page }]
  let format = 'PNG', scale = 2, cropped = false, outline = true, plain = false, moves = false
  const picture = h('div.preview'), form = h('div')
  const show = () => attempt(async () => {
    const data = await ask('export', { args: { id: nodes[0].id, format: 'PNG', maxSize: 640 } })
    const src = URL.createObjectURL(new Blob([data], { type: 'image/png' }))
    picture.replaceChildren(h('img', { src, alt: nodes[0].name, onload: () => URL.revokeObjectURL(src) }))
  })
  const box = dialog(t('내보내기'), h('div.columns', picture, form)), isFilm = () => /LOTTIE/.test(format) || format === 'SVG' && moves
  const draw = () => form.replaceChildren(
    selectField({ label: t('형식'), value: format, options: [...FORMATS.map(f => [f, f]), ['LOTTIE', 'Lottie (.json)'], ['DOTLOTTIE', 'dotLottie (.lottie)'], ['MD', 'Markdown']], set: v => { format = v; draw() } }),
    ...(isPicture(format) ? [numberField({ label: t('배율'), mark: '×', value: scale, min: .01, max: 16, set: v => { scale = v } })] : []),
    ...(isPicture(format) || isFilm() ? [check(t('레이어 밖의 그림자와 테두리 제외'), cropped, v => { cropped = v })] : []),
    ...(isPicture(format) ? [...(state.wide ? [check(t('sRGB로 변환해서 저장'), plain, v => { plain = v })] : [])] : []),
    ...(format === 'SVG' ? [check(t('움직임 포함'), moves, v => { moves = v; draw() }), ...(moves ? [h('p.hint', t('웹 브라우저에서 저절로 움직이는 SVG로 저장합니다. 글자는 도형으로 변환됩니다.'))] : [check(t('글자를 도형으로 변환'), outline, v => { outline = v })])] : []),
    ...(/LOTTIE/.test(format) ? [h('p.hint', t('타임라인의 움직임을 웹과 앱에서 재생하는 애니메이션으로 저장합니다. 글자는 도형으로 변환됩니다.'))] : []),
    ...(format === 'PDF' && nodes.length > 1 ? [h('p.hint', t('레이어마다 한 쪽씩 하나의 PDF로 저장합니다.'))] : []),
    ...(format === 'PPTX' ? [h('p.hint', t(ids ? '선택한 레이어마다 슬라이드를 하나씩 만듭니다. PowerPoint에서 글자와 도형을 수정할 수 있습니다.' : '페이지의 프레임마다 슬라이드를 하나씩 만듭니다. PowerPoint에서 글자와 도형을 수정할 수 있습니다.'))] : []),
    ...(format === 'MD' ? [h('p.hint', t('글자와 이미지를 문서 하나로 저장합니다. 큰 글자는 제목이 됩니다.'))] : []),
    h('div.row', h('button', { type: 'button', onclick: copy }, t('이미지 복사')), h('button.primary', { type: 'button', onclick: save }, t('내보내기'))))
  const save = () => attempt(async () => {
    if (format === 'MD') await saveMarkdown(nodes.map(n => n.id), nodes[0].name)
    else if (isTogether(format)) download(new Blob([await ask('export', { args: { ids: nodes.map(n => n.id), format } })], { type: MIMES[format] }), clean(nodes[0].name) + '.' + format.toLowerCase())
    else for (const node of nodes) await saveOne(node, { format, scale }, { ...(isPicture(format) || isFilm() ? { cropped } : {}), ...(isPicture(format) && plain ? { colorProfile: 'SRGB' } : {}), ...(format === 'SVG' ? moves ? { animated: true } : { outlineText: outline } : {}) })
    box.close()
  })
  const copy = () => attempt(async () => {
    const blob = ask('export', { args: { id: nodes[0].id, format: 'PNG', scale } }).then(data => new Blob([data], { type: 'image/png' }))
    await navigator.clipboard.write([new ClipboardItem({ 'image/png': blob })])
    say(t('이미지를 복사했습니다.'))
  })
  draw()
  show()
}

export { row }
