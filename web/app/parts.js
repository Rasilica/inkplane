// Components and instances in the design tab.
import { ask, state } from './link.js'
import { h, iconButton, menu, shownKeys, t } from './dom.js'
import { change, run } from './edits.js'
import { check, section, selectField, textField } from './fields.js'
import { fit } from './view.js'

const KINDS = { BOOLEAN: '표시 여부', TEXT: '글자', INSTANCE_SWAP: '인스턴스 교체', VARIANT: '변형', SLOT: '슬롯' }

export async function goTo(id) {
  await ask('set_selection', { ids: [id] })
  if (state.box) fit(state.box, 120)
}

export async function instanceSection(node) {
  const { components } = await ask('get_components')
  const flat = components.flatMap(c => c.variants ? c.variants.map(v => ({ ...v, set: c.name })) : [c])
  const set = components.find(c => c.variants?.some(v => v.id === node.mainComponent)), props = node.componentProperties ?? {}
  const definitions = set?.properties ?? components.find(c => c.id === node.mainComponent)?.properties ?? []
  const options = name => [...new Set((set?.variants ?? []).map(v => v.name.split(',').map(p => p.trim().split('=')).find(([k]) => k === name)?.[1]).filter(Boolean))]
  // A property that shares its name with an earlier one goes by its name and id.
  const of = key => definitions.find(d => d.name === key || d.name + '#' + d.id === key)
  const frames = Object.keys(props).some(key => of(key)?.type === 'SLOT') ? (await ask('query_nodes', { type: 'FRAME' })).nodes : []
  const named = (name, field) => h('div.named', h('span', { title: name }, name), field)
  const fields = Object.entries(props).map(([key, value]) => {
    const { type: kind, name = key } = of(key) ?? {}, give = value => change({ componentProperties: { [key]: value } })
    if (kind === 'SLOT') return named(name, selectField({ label: name, value, options: [[null, t('기본 내용')], value && [value, t('직접 넣은 내용')], ...frames.map(f => [f.id, t('{0} 복사해 넣기', f.name)])].filter(Boolean), set: v => v !== value && give(v) }))
    if (kind === 'VARIANT') return named(name, selectField({ label: name, value, options: options(name).map(v => [v, v]), set: give }))
    if (typeof value === 'boolean') return check(name, value, give)
    if (kind === 'INSTANCE_SWAP') return named(name, selectField({ label: name, value, options: flat.map(c => [c.id, c.set ? c.set + ' / ' + c.name : c.name]), set: give }))
    return named(name, textField({ label: name, value: value ?? '', set: give }))
  })
  return section(t('인스턴스'), h('span', iconButton('component', t('원본 컴포넌트로 이동'), () => goTo(node.mainComponent)), iconButton('ellipsis', t('인스턴스 메뉴'), event => menu(event.currentTarget, [
    [t('변경한 내용 초기화'), () => run('reset_instance', { ids: state.selection }), '', !node.overrideCount], [t('연결 끊기'), () => run('detach_instance', { ids: state.selection }), shownKeys('Mod+Alt+B')],
  ]))),
    selectField({ label: t('컴포넌트'), mark: 'component', value: node.mainComponent, options: flat.map(c => [c.id, c.set ? c.set + ' / ' + c.name : c.name]), set: mainComponent => change({ mainComponent }) }), fields,
    node.overrideCount > 0 && h('p.hint', t('원본과 다르게 바꾼 곳 {0}개', node.overrideCount)))
}

export function componentSection(node) {
  const props = node.componentPropertyDefinitions ?? [], isSet = node.type === 'COMPONENT_SET'
  const store = list => change({ componentPropertyDefinitions: list })
  const add = event => menu(event.currentTarget, isSet
    ? [[t('변형 속성'), () => { const name = prompt(t('속성 이름'), 'State'); if (name) store([...props, { name, type: 'VARIANT' }]) }]]
    : [['BOOLEAN', true], ['TEXT', '']].map(([type, defaultValue]) => [t(KINDS[type]), () => { const name = prompt(t('속성 이름'), t(KINDS[type])); if (name) store([...props, { name, type, defaultValue }]) }]))
  const variant = !isSet && /=/.test(node.name) ? Object.fromEntries(node.name.split(',').map(p => p.split('=').map(s => s.trim()))) : null
  return section(isSet ? t('변형 묶음') : t('컴포넌트'), h('span', iconButton('copy-plus', t('인스턴스 만들기'), () => run('create_instance', { component: node.id, x: node.x + node.width + 40, y: node.y })), iconButton('plus', t('속성 추가'), add)),
    variant && Object.entries(variant).map(([name, value]) => h('div.named', h('span', name), textField({ label: name, value, set: v => run('set_variant', { id: node.id, values: { [name]: v } }) }))),
    props.map((prop, index) => h('div.item', textField({ label: t('속성 이름'), key: 'prop' + index, value: prop.name, set: name => store(props.map((p, i) => i === index ? { ...p, name } : p)) }), h('small', t(KINDS[prop.type] ?? prop.type)), iconButton('minus', t('지우기'), () => store(props.filter((_, i) => i !== index))))),
    textField({ label: t('설명'), value: node.description, placeholder: t('사용 방법을 적어 두면 검사와 AI 편집에 함께 전달됩니다.'), area: true, set: description => change({ description }) }))
}

/** Lets a layer inside a component follow properties of it. */
export async function exposeSection(node) {
  const owner = await ask('get_node', { id: node.component }), known = owner.componentPropertyDefinitions ?? [], refs = node.componentPropertyReferences ?? {}
  const parts = [['visible', '표시 여부'], node.type === 'TEXT' && ['characters', '글자'], node.type === 'INSTANCE' && ['mainComponent', '인스턴스 교체'], node.type === 'FRAME' && ['slot', '슬롯']].filter(Boolean)
  const add = event => menu(event.currentTarget, parts.map(([property, label]) => [t(label), () => run('expose_property', { id: node.id, property }), '', property in refs]))
  return section(t('컴포넌트 속성으로 노출'), iconButton('plus', t('속성 추가'), add, { disabled: parts.every(([property]) => property in refs) }),
    parts.filter(([property]) => property in refs).map(([property, label]) => h('div.item', h('span.name', known.find(p => p.id === refs[property])?.name ?? ''), h('small', t(label)),
      iconButton('minus', t('노출 해제'), () => change({ componentPropertyReferences: { [property]: null } })))))
}
