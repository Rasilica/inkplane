// Documents beside the designs: Markdown as layers that can be edited, and designs as Markdown.
import { ask, state } from './link.js'
import { attempt, dialog, h, icon, iconButton, say, t } from './dom.js'
import { run } from './edits.js'
import { section, textField } from './fields.js'
import { sayMissing } from './imports.js'
import { toPage } from './view.js'

const download = async (text, name) => { const { download: save } = await import('./files.js'), { clean } = await import('./export.js'); save(new Blob([text], { type: 'text/markdown' }), clean(name) + '.md') }

/** The Markdown of layers in a file, with their pictures. */
export async function saveMarkdown(ids, name) {
  const { markdown, omitted } = await ask('get_markdown', { ids, pictures: true })
  await download(markdown, name)
  if (omitted) say(t('글로 옮길 수 없는 레이어 {0}개를 뺐습니다.', omitted))
}

export async function saveDesignFile() {
  const { markdown } = await ask('export_tokens', { format: 'DESIGN_MD', name: (await import('./files.js')).file.name })
  await download(markdown, 'DESIGN')
}

/** Write a text and see it as layers. `id` is the spec to change; without it a new one is made. */
export async function openSpec(id) {
  const before = id ? (await ask('get_markdown', { id })).markdown : ''
  const input = h('textarea.code', { rows: 22, value: before, 'aria-label': t('Markdown'), spellcheck: false, placeholder: t('제목 앞에는 #을, 목록 앞에는 -를 적습니다.') })
  input.addEventListener('keydown', event => { event.stopPropagation(); if (event.key === 'Enter' && (event.metaKey || event.ctrlKey)) store() })
  const store = () => attempt(async () => {
    if (input.value === before) { box.close(); return }
    const out = id ? await run('set_spec', { id, markdown: input.value }) : await run('create_spec', { markdown: input.value, ...await free() })
    // What was wrong has been said, and the text stays.
    if (!out) return
    box.close()
    sayMissing(out.missing)
  })
  const box = dialog(id ? t('스펙 편집') : t('새 스펙 문서'), input, h('div.row', h('p.hint', t('::instance{component="이름"}을 한 줄에 적으면 컴포넌트가, ::tokens{collection="이름"}을 적으면 변수 목록이 들어갑니다.')), h('button.primary', { type: 'button', onclick: store }, id ? t('적용') : t('만들기'))))
  box.classList.add('large')
  // What was written is not lost by a stray key.
  box.addEventListener('cancel', event => { if (input.value !== before && !confirm(t('고친 내용을 버릴까요?'))) event.preventDefault() })
  input.focus()
}

/** Beside everything on the page, or where the view is when nothing is there. */
export async function free() {
  const { box } = await ask('page_box') ?? {}
  const [x, y] = box ? [box[0] + box[2] + 80, box[1]] : toPage(80, 80)
  return { x: Math.round(x), y: Math.round(y) }
}

/** What a frame made of a text can do. */
export const specSection = node => node.spec && section(t('스펙 문서'), iconButton('download', t('Markdown으로 저장'), () => attempt(() => saveMarkdown([node.id], node.name))),
  h('button.wide', { type: 'button', onclick: () => attempt(() => openSpec(node.id)) }, icon('type', 14), t('Markdown 편집…')))
