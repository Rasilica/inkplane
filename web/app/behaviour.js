// What a layer does as a control while the prototype plays: a switch, a field, tabs and so on.
import { ask } from './link.js'
import { h, t } from './dom.js'
import { change } from './edits.js'
import { check, numberField, row, section, selectField, textField } from './fields.js'
import { queue } from './pointer.js'
import { goTo } from './parts.js'
import { EASINGS, named } from './moves.js'

const KINDS = [['NONE', '없음'], ['BUTTON', '버튼'], ['TEXT_FIELD', '입력란'], ['TEXT_AREA', '여러 줄 입력란'], ['NUMBER_FIELD', '숫자 입력란'], ['TOGGLE', '토글 버튼'], ['SWITCH', '스위치'], ['CHECKBOX', '체크박스'], ['RADIO', '라디오 버튼'], ['RADIO_GROUP', '라디오 묶음'], ['TOGGLE_GROUP', '토글 묶음'], ['SLIDER', '슬라이더'], ['PROGRESS', '진행 막대'], ['TABS', '탭 묶음'], ['TAB', '탭 버튼'], ['COLLAPSIBLE', '접고 펴기'], ['ACCORDION', '아코디언'], ['MENU', '펼침 메뉴'], ['SELECT', '선택 상자'], ['POPOVER', '팝오버'], ['TOOLTIP', '툴팁'], ['HOVER_CARD', '호버 카드'], ['DIALOG', '대화상자']]
const PARTS = { items: '항목이 든 레이어', trigger: '누르는 레이어', content: '열리는 레이어', track: '막대', fill: '채워지는 부분', thumb: '손잡이', text: '글자 레이어', mark: '켜짐 표시', increase: '늘리는 버튼', decrease: '줄이는 버튼', close: '닫는 버튼' }
/** The parts each kind can have. */
const USES = {
  TEXT_FIELD: ['text'], TEXT_AREA: ['text'], NUMBER_FIELD: ['text', 'increase', 'decrease'], SWITCH: ['thumb'], CHECKBOX: ['mark'], RADIO: ['mark'], RADIO_GROUP: ['items'], TOGGLE_GROUP: ['items'],
  SLIDER: ['track', 'fill', 'thumb', 'text'], PROGRESS: ['track', 'fill', 'text'], TABS: ['items', 'content'], COLLAPSIBLE: ['trigger', 'content'], ACCORDION: ['items'], MENU: ['trigger', 'content', 'items'],
  SELECT: ['trigger', 'content', 'items', 'text'], POPOVER: ['trigger', 'content', 'close'], TOOLTIP: ['content'], HOVER_CARD: ['content'], DIALOG: ['trigger', 'content', 'close'],
}
const LOOKS = { ON: '켜짐', OFF: '꺼짐', REST: '평소', HOVER: '마우스를 올림', PRESSED: '누름', FOCUS: '초점', DISABLED: '사용 안 함' }
const TURNS = ['TOGGLE', 'SWITCH', 'CHECKBOX', 'RADIO', 'TAB']
const OPENS = ['MENU', 'SELECT', 'POPOVER', 'TOOLTIP', 'HOVER_CARD', 'DIALOG']
const NUMBERS = ['SLIDER', 'PROGRESS', 'NUMBER_FIELD']
const MOST = 200

/** Names of the layers below a layer, which is how the parts are named. */
async function namesBelow(id) {
  const found = new Set(), walk = node => { for (const child of node.children ?? []) { if (found.size < MOST) found.add(child.name); walk(child) } }
  walk(await ask('get_node', { id, depth: 6 }))
  return [...found]
}

/** The section of the prototype tab for one layer. */
export async function controlSection(node) {
  const { behaviour, from, parts = {}, looks = [], properties = [], missing = [] } = await ask('get_control', { id: node.id })
  const pick = kind => change({ behaviour: kind === 'NONE' ? null : { kind } }, [node.id])
  const kinds = selectField({ label: t('컨트롤 종류'), key: 'control', value: behaviour?.kind ?? 'NONE', options: named(KINDS), set: pick })
  if (!behaviour) return section(t('컨트롤'), null, kinds)
  if (from) {
    const name = named(KINDS).find(([kind]) => kind === behaviour.kind)[1]
    return section(t('컨트롤'), null, h('p.hint', t('컴포넌트에서 정한 동작입니다: {0}', name)),
      h('button.wide', { type: 'button', onclick: () => queue(() => goTo(from)) }, t('컴포넌트 선택')))
  }
  const { kind } = behaviour, set = more => change({ behaviour: Object.fromEntries(Object.entries({ ...behaviour, ...more }).filter(([, v]) => v !== undefined)) }, [node.id])
  const number = (key, label, or) => numberField({ label, key: 'control-' + key, mark: label, value: behaviour[key] ?? null, empty: String(or), min: key === 'step' ? 1e-6 : -1e9, max: 1e9, set: v => set({ [key]: v ?? undefined }) })
  const below = USES[kind] || TURNS.includes(kind) ? await namesBelow(node.id) : [], frames = OPENS.includes(kind) ? (await ask('labels')).filter(l => /^(FRAME|COMPONENT|INSTANCE)$/.test(l.type)).map(l => l.name) : []
  const partField = part => {
    const own = behaviour.parts?.[part], all = [...new Set([...below, ...(part === 'content' ? frames : [])])], auto = parts[part] && !own ? t('자동: {0}', parts[part].name) : t('자동')
    return h('div.part-row', h('span', t(PARTS[part])), selectField({ label: t(PARTS[part]), key: 'part-' + part, value: own ?? '', options: [['', auto], ...all.map(name => [name, name])], set: name => { const { [part]: _, ...rest } = behaviour.parts ?? {}, next = name ? { ...rest, [part]: name } : rest; set({ parts: Object.keys(next).length ? next : undefined }) } }))
  }
  return section(t('컨트롤'), null, kinds,
    missing.length > 0 && h('p.hint.warn', missing.includes('state') ? t('켜짐과 꺼짐을 구분할 수 없습니다. "On=True"와 "On=False" 같은 변형을 만들거나 표시 레이어를 정해 주세요.') : t('필요한 레이어를 찾지 못했습니다: {0}', missing.map(part => t(PARTS[part])).join(t(' 또는 ')))),
    (USES[kind] ?? []).map(partField),
    TURNS.includes(kind) && stateFields(behaviour, properties, set),
    NUMBERS.includes(kind) && [row(number('min', t('최소'), kind === 'NUMBER_FIELD' ? t('없음') : 0), number('max', t('최대'), kind === 'NUMBER_FIELD' ? t('없음') : 100)), row(number('value', t('값'), t('자동')), kind !== 'PROGRESS' && number('step', t('간격'), 1))],
    /^TEXT_|^NUMBER_/.test(kind) && textField({ label: t('자리 표시 글'), key: 'control-placeholder', value: behaviour.placeholder ?? '', placeholder: t('비어 있을 때 보이는 글'), set: text => set({ placeholder: text || undefined }) }),
    kind === 'TEXT_FIELD' && check(t('비밀번호처럼 가리기'), behaviour.secret === true, on => set({ secret: on || undefined })),
    ['TOGGLE_GROUP', 'ACCORDION'].includes(kind) && check(t('여러 개를 함께 켤 수 있음'), behaviour.multiple === true, on => set({ multiple: on || undefined })),
    kind !== 'PROGRESS' && check(t('사용 안 함'), behaviour.disabled === true, on => set({ disabled: on || undefined })),
    row(numberField({ label: t('바뀌는 시간'), mark: 'timer', key: 'control-time', value: (behaviour.duration ?? .15) * 1000, min: 0, max: 10000, suffix: 'ms', set: v => set({ duration: v / 1000 }) }),
      selectField({ label: t('속도 변화'), key: 'control-easing', value: behaviour.easing ?? 'OUT_CUBIC', options: named(EASINGS), set: easing => set({ easing }) })),
    looks.length > 0 && h('ul.looks', looks.map(({ property, value, shows }) => h('li', h('span', `${property}=${value}`), h('b', t(LOOKS[shows]))))))
}

/** Which property says whether it is on, when its name does not tell. */
function stateFields(behaviour, properties, set) {
  if (!properties.length) return null
  const values = properties.find(p => p.name === behaviour.property)?.values ?? []
  return [
    h('div.part-row', h('span', t('켜짐을 나타내는 속성')), selectField({ label: t('켜짐을 나타내는 속성'), key: 'control-property', value: behaviour.property ?? '', options: [['', t('자동')], ...properties.map(({ name }) => [name, name])], set: property => set({ property: property || undefined, yes: undefined, no: undefined }) })),
    values.length > 1 && h('div.part-row', h('span', t('켜졌을 때의 값')), selectField({ label: t('켜졌을 때의 값'), key: 'control-yes', value: behaviour.yes ?? '', options: [['', t('자동')], ...values.map(v => [v, v])], set: yes => set({ yes: yes || undefined, no: yes ? values.find(v => v !== yes) : undefined }) })),
  ]
}
