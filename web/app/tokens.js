// Variables: colors, numbers, words and switches by mode.
import { ask, onState } from './link.js'
import { attempt, dialog, h, icon, iconButton, menu, say, t } from './dom.js'
import { run } from './edits.js'
import { saveDesignFile } from './specs.js'
import { calculate } from './fields.js'
import { chooseFile, parse, pickPaint, seen, write } from './color.js'

const KINDS = [['COLOR', '색상'], ['FLOAT', '숫자'], ['STRING', '글자'], ['BOOLEAN', '켜고 끄기']]
let chosen = 0

export async function openVariables() {
  const table = h('div.tokens'), box = dialog(t('변수'), table)
  box.classList.add('large')
  const draw = async () => {
    const { collections } = await ask('get_variables')
    chosen = Math.min(chosen, Math.max(0, collections.length - 1))
    table.replaceChildren(...view(collections))
  }
  const stop = onState((now, before) => { if (now.version !== before.version) attempt(draw) })
  box.addEventListener('close', stop)
  await attempt(draw)
}

function view(collections) {
  const set = collections[chosen]
  const add = async () => { const name = prompt(t('컬렉션 이름'), t('기본')); if (name) { chosen = collections.length; await run('create_collection', { name, modes: [t('라이트'), t('다크')] }) } }
  const bar = h('div.row', collections.map((c, i) => h('button', { type: 'button', 'aria-pressed': String(i === chosen), onclick: event => { chosen = i; event.currentTarget.closest('.tokens').replaceChildren(...view(collections)) } }, c.name)), iconButton('plus', t('컬렉션 추가'), add), h('span.grow'), h('button', { type: 'button', onclick: load }, icon('upload', 14), t('토큰 가져오기')), h('button', { type: 'button', onclick: event => menu(event.currentTarget, [['JSON (W3C)', () => save('JSON')], ['CSS', () => save('CSS')], ['DESIGN.md', () => attempt(saveDesignFile)]]) }, icon('download', 14), t('토큰 내보내기')))
  if (!set) return [bar, h('p.empty', t('변수가 없습니다. 컬렉션을 추가하거나 디자인 토큰 파일을 가져와 주세요.'))]
  const all = collections.flatMap(c => c.variables)
  const more = event => menu(event.currentTarget, KINDS.map(([type, name]) => [t(name), () => {
    const label = prompt(t('변수 이름'), t(name) + '/' + (set.variables.length + 1))
    if (label) run('create_variable', { collection: set.id, name: label, type, value: { COLOR: '#7B61FF', FLOAT: 8, STRING: '', BOOLEAN: true }[type] })
  }]))
  const mode = m => h('th', h('button', { type: 'button', onclick: event => menu(event.currentTarget, [
    [t('이름 바꾸기'), () => { const name = prompt(t('모드 이름'), m.name); if (name) run('edit_mode', { collection: set.id, mode: m.name, name }) }],
    [t('모드 지우기'), () => run('edit_mode', { collection: set.id, mode: m.name, remove: true }), '', set.modes.length < 2],
  ]) }, m.name))
  return [bar, h('table', h('thead', h('tr', h('th', t('이름')), set.modes.map(mode), h('th', iconButton('plus', t('모드 추가'), () => { const name = prompt(t('모드 이름'), t('다크')); if (name) run('edit_mode', { collection: set.id, name }) })))),
    h('tbody', set.variables.map(v => h('tr', h('td', rename(v)), set.modes.map(m => h('td', cell(v, m, all))), h('td', iconButton('trash-2', t('지우기'), () => run('delete_node', { id: v.id }))))))),
  h('button.wide', { type: 'button', onclick: more }, icon('plus', 14), t('변수 추가'))]
}

function field(value, set, label) {
  const input = h('input', { value, 'aria-label': label, spellcheck: false })
  input.addEventListener('keydown', event => { event.stopPropagation(); if (event.key === 'Enter' && !event.isComposing) input.blur() })
  input.addEventListener('blur', () => { if (input.value !== value) set(input.value, () => { input.value = value }) })
  return input
}

const rename = v => field(v.name, name => run('set_variable', { id: v.id, name }), t('변수 이름'))

function cell(v, mode, all) {
  const value = v.values[mode.name], store = next => run('set_variable', { id: v.id, values: { [mode.name]: next } })
  const others = all.filter(o => o.type === v.type && o.id !== v.id)
  const link = iconButton('link', t('다른 변수와 연결'), event => { const box = event.currentTarget.parentNode; menu(event.currentTarget, [[t('수식으로 정하기'), () => { const input = typed('= ', () => {}); box.replaceChildren(input); input.focus(); input.setSelectionRange?.(2, 2) }], ...others.slice(0, 50).map(o => [o.name, () => store({ alias: o.id })])]) })
  // What starts with = is worked out from other variables, for every kind of value.
  const formula = value && typeof value === 'object' && 'formula' in value
  const typed = (text, plain) => field(text, (next, undo) => /^\s*=/.test(next) ? store({ formula: next.replace(/^\s*=/, '') }) : formula && v.type !== 'STRING' && !next.trim() ? store(value.value) : plain(next, undo), v.name)
  if (value?.alias) return h('span.alias', icon('link', 12), all.find(o => o.id === value.alias)?.name ?? value.alias, iconButton('unlink', t('연결 끊기'), () => store({ COLOR: '#888888', FLOAT: 0, STRING: '', BOOLEAN: false }[v.type])))
  if (formula) {
    const result = value.value
    return h('span', typed('= ' + (value.formula ?? '?'), (next, undo) => { const plain = plainOf(v, next); if (plain === null) undo(); else store(plain) }), v.type === 'COLOR' ? h('span.chip', { title: result }, h('i', { style: { background: seen(result ?? '#0000') } })) : h('small', result === null ? '?' : String(result)), link)
  }
  if (v.type === 'COLOR') {
    const chip = h('button.chip', { type: 'button', 'aria-label': v.name }, h('i', { style: { background: seen(value ?? '#0000') } }))
    chip.onclick = () => pickPaint(chip, { color: value ?? '#888888' }, { plain: true, set: next => { chip.firstChild.style.background = seen(next.color) }, done: next => store(next.color) })
    return h('span', chip, typed(value ?? '', (next, undo) => { const plain = plainOf(v, next); if (plain === null) undo(); else store(plain) }), link)
  }
  if (v.type === 'BOOLEAN') { const input = h('input', { type: 'checkbox', checked: value === true, 'aria-label': v.name }); input.onchange = () => store(input.checked); return h('span', input, link) }
  return h('span', typed(String(value ?? ''), (next, undo) => { const plain = plainOf(v, next); if (plain === null) undo(); else store(plain) }), link)
}

/** The value a person typed for a variable, or nothing when it is of another kind. */
function plainOf(v, text) {
  if (v.type === 'STRING') return text
  if (v.type === 'FLOAT') return calculate(text)
  if (v.type === 'BOOLEAN') return { true: true, false: false }[text.trim()] ?? null
  return /^#?([\da-f]{3}|[\da-f]{6}|[\da-f]{8})$/i.test(text) ? write(parse(text)) : null
}

async function load() {
  const file = await chooseFile('application/json,.json')
  if (!file) return
  await attempt(async () => {
    const tokens = JSON.parse(await file.text()), modes = tokens.modes && typeof tokens.modes === 'object' ? { modes: tokens.modes } : { tokens }
    await run('apply_design_tokens', { ...modes, collection: file.name.replace(/\.json$/i, '') })
    say(t('토큰을 가져왔습니다.'))
  })
}

const save = format => attempt(async () => {
  const out = await ask('export_tokens', { format }), { download } = await import('./files.js')
  download(new Blob([format === 'CSS' ? out.css : JSON.stringify(out, null, 2)]), format === 'CSS' ? 'tokens.css' : 'tokens.json')
})
