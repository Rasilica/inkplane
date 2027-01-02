// Turning a layer into shapes of plain colors.
import { ask, latest, state } from './link.js'
import { attempt, dialog, h, t, why } from './dom.js'
import { run } from './edits.js'
import { check } from './fields.js'

/** Show what the selected layer would become, then replace it. */
export async function openTrace() {
  const [id] = state.selection
  const { name } = await ask('get_node', { id })
  let args = { id, colors: 12, simplify: .1, smooth: .5, dropBackground: false, keep: false }
  const picture = h('div.preview'), count = h('p.hint', { role: 'status' })
  const make = h('button.primary', { type: 'button', disabled: true, onclick: () => attempt(async () => { await run('vectorize', args); box.close() }) }, t('벡터로 변환'))
  const show = latest(async () => {
    try {
      const { shapes, svg } = await ask('vectorize', { ...args, preview: true })
      const src = URL.createObjectURL(new Blob([svg], { type: 'image/svg+xml' }))
      picture.replaceChildren(h('img', { src, alt: name, onload: () => URL.revokeObjectURL(src) }))
      count.textContent = t('도형 {0}개', shapes)
      make.disabled = false
    } catch (error) {
      picture.replaceChildren()
      count.textContent = why(error)
      make.disabled = true
    }
  })
  const set = more => { args = { ...args, ...more } }
  const slider = (label, key, min, max, scale = 1) => {
    const input = h('input', { type: 'range', min, max, value: args[key] * scale, 'aria-label': label })
    input.addEventListener('input', () => { set({ [key]: input.value / scale }); show() })
    return h('label.slider', h('span', label), input)
  }
  const box = dialog(t('벡터로 변환'), h('div.columns', picture, h('div',
    slider(t('색 수'), 'colors', 2, 64), slider(t('단순하게'), 'simplify', 0, 100, 100), slider(t('부드럽게'), 'smooth', 0, 100, 100),
    check(t('배경 제외'), args.dropBackground, dropBackground => { set({ dropBackground }); show() }), check(t('원본 유지'), args.keep, keep => set({ keep })),
    count, h('div.row', make))))
  box.classList.add('large')
  show()
}
