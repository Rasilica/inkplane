// Designs written as code: the layers of a JSX text, which is read as data and never run.
import { ask, state } from './link.js'
import { dialog, h, t, why } from './dom.js'
import { sayLost } from './imports.js'
import { queue } from './pointer.js'
import { free } from './specs.js'
import { fit } from './view.js'

const GAP = 80
const SAMPLE = `<Frame name="Card" flex="col" gap={8} p={16} w={280} bg="#FFF" rounded={12}>
  <Text size={16} weight="bold">Title</Text>
  <Text w="fill" color="#666">Body</Text>
</Frame>`

/** Make layers from a text, which begins as the code of the selected layers. */
export async function openJsx() {
  const ids = [...state.selection], box = state.box
  const before = ids.length ? (await ask('export_code', { ids, format: 'DESIGN_JSX' })).code : ''
  const input = h('textarea.code', { rows: 22, value: before, 'aria-label': t('JSX 코드'), spellcheck: false, placeholder: SAMPLE })
  const note = h('p.hint.warn', { role: 'status' })
  const go = h('button.primary', { type: 'button', onclick: make }, t('만들기'))
  const view = dialog(t('JSX로 만들기'), input, note, h('div.row', h('p.hint', ids.length ? t('선택한 레이어의 코드입니다. 고쳐서 만들면 원본은 그대로 두고 옆에 새로 만듭니다.') : t('Frame, Text, Rectangle, Instance 같은 요소를 적습니다. 코드는 실행하지 않고 값만 읽습니다.')), go))
  view.classList.add('large')
  input.addEventListener('keydown', event => { event.stopPropagation(); if (event.key === 'Enter' && (event.metaKey || event.ctrlKey)) make() })
  // What was written is not lost by a stray key.
  view.addEventListener('cancel', event => { if (input.value !== before && !confirm(t('고친 내용을 버릴까요?'))) event.preventDefault() })
  input.focus()

  function make() {
    if (go.disabled) return
    go.disabled = true
    return queue(async () => {
      note.textContent = ''
      try {
        const at = ids.length && box ? { x: Math.round(box[0] + box[2] + GAP), y: Math.round(box[1]) } : await free()
        const made = await ask('create_from_jsx', { jsx: input.value, ...at })
        view.close()
        await ask('set_selection', { ids: made.ids })
        if (state.box) fit(state.box)
        sayLost(made.skipped)
      } catch (error) { note.textContent = why(error) }
      finally { go.disabled = false }
    })
  }
}
