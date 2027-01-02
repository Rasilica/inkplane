// Where designs stand on their way to being built: the statuses of a document and what has them.
import { ask, onState, state } from './link.js'
import { attempt, dialog, h, icon, iconButton, menu, t } from './dom.js'
import { change, run } from './edits.js'
import { section, selectField, textField } from './fields.js'
import { pickPaint, seen } from './color.js'
import { statusName } from './overlay.js'
import { goTo } from './parts.js'
import { queue } from './pointer.js'
import { common } from './panel.js'

const HAS = /^(FRAME|COMPONENT|INSTANCE|SECTION)$/, HOLDS = /^(PAGE|SECTION)$/
const dot = color => h('i.dot', { style: { background: seen(color) } })

/** The status of the selected frames, when all of them stand on the page. */
export async function statusSection(nodes, parent) {
  if (!HOLDS.test(parent?.type) || !nodes.every(n => HAS.test(n.type))) return null
  const { statuses } = await ask('get_statuses', { page: state.page }), now = common(nodes, 'status', '')
  const color = statuses.find(s => s.id === now)?.color
  return section(t('개발 상태'), iconButton('settings-2', t('상태 편집…'), openStatuses),
    selectField({ label: t('개발 상태'), key: 'status', mark: color ? dot(color) : undefined, value: now, options: [['', t('없음')], ...statuses.map(s => [s.id, statusName(s.name)])], set: status => change({ status: status || null }) }))
}

export async function openStatuses() {
  const list = h('div.statuses'), box = dialog(t('개발 상태'), list)
  const draw = async () => { const { statuses, layers } = await ask('get_statuses'); list.replaceChildren(...view(statuses, layers, box)) }
  box.addEventListener('close', onState((now, before) => { if (now.version !== before.version) attempt(draw) }))
  await attempt(draw)
}

function view(statuses, layers, box) {
  const store = (next, moves) => run('set_statuses', { statuses: next, ...(moves ? { moves } : {}) })
  const line = (one, index) => {
    const name = statusName(one.name), has = layers.filter(l => l.status === one.id), rest = statuses.filter(s => s !== one)
    const set = more => store(statuses.map(s => s === one ? { ...s, ...more } : s))
    const move = by => store(rest.toSpliced(index + by, 0, one))
    const chip = h('button.chip', { type: 'button', title: t('{0} 색상', name), 'aria-label': t('{0} 색상', name) }, h('i', { style: { background: seen(one.color) } }))
    chip.onclick = () => pickPaint(chip, { color: one.color }, { plain: true, set: next => { chip.firstChild.style.background = seen(next.color) }, done: next => set({ color: next.color }) })
    const remove = event => has.length
      ? menu(event.currentTarget, [[t('레이어의 상태도 없애기'), () => store(rest)], ...rest.map(s => [t('레이어를 ‘{0}’(으)로 바꾸기', statusName(s.name)), () => store(rest, { [one.id]: s.id })])])
      : store(rest)
    return h('li', h('div.row', chip, textField({ label: t('상태 이름'), key: 'status-' + one.id, value: name, set: next => next.trim() && set({ name: next.trim() }) }),
      iconButton('chevron-up', t('{0} 앞으로', name), () => move(-1), { disabled: index === 0 }), iconButton('chevron-down', t('{0} 뒤로', name), () => move(1), { disabled: index === rest.length }),
      iconButton('trash-2', t('{0} 지우기', name), remove, { disabled: !rest.length })),
    has.map(l => h('button.text', { type: 'button', onclick: () => queue(async () => { box.close(); await goTo(l.id) }) }, l.name)))
  }
  return [h('ul', statuses.map(line)),
    h('button.wide', { type: 'button', onclick: () => store([...statuses, { name: t('새 상태'), color: '#9747FF' }]) }, icon('plus', 14), t('상태 추가')),
    h('p.hint', t('상태는 페이지에 바로 놓은 프레임과 섹션에 붙습니다. 처음 두 상태는 Figma에서도 보입니다.'))]
}
