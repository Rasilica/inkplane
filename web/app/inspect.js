// The inspect tab: problems of the design, and code for what is selected.
import { ask, state } from './link.js'
import { attempt, h, icon, iconButton, say, t, why } from './dom.js'
import { queue } from './pointer.js'
import { clean } from './export.js'
import { section, selectField } from './fields.js'
import { download } from './files.js'
import { addTab, refresh } from './panel.js'
import { goTo } from './parts.js'
import { usageSection } from './usage.js'

export const CHECKS = {
  'text-cut': '글자가 상자 밖으로 잘립니다', 'covered-text': '다른 레이어가 글자를 가립니다', outside: '프레임 밖에 있습니다', overflow: '내용이 프레임보다 큽니다',
  misaligned: '거의 맞지만 조금 어긋나 있습니다', 'uneven-gap': '간격이 서로 다릅니다', contrast: '글자와 배경의 명암비가 낮습니다', 'off-style': '공유 스타일이나 변수와 다른 값입니다',
  'component-copy': '컴포넌트와 같은 모양을 따로 만들었습니다', 'missing-image': '이미지가 없습니다', 'missing-font': '글꼴이 없습니다', unneeded: '보이지 않거나 비어 있는 레이어입니다',
  'touch-target': '누르는 영역이 작습니다', responsive: '크기가 바뀌면 내용이 넘칩니다',
}
const SIGNS = { ERROR: 'circle-alert', WARNING: 'triangle-alert', INFO: 'info' }

let found = null

async function look() {
  const id = state.selection[0]
  found = { version: state.version, for: id ?? state.page, ...await ask('inspect_design', { ...(id ? { id } : {}), limit: 300 }) }
  refresh()
}

const KINDS = [
  ['CSS', 'CSS'], ['HTML', 'HTML'], ['REACT', 'React'], ['VUE', 'Vue'], ['STORYBOOK', 'Storybook'], ['DESIGN_JSX', '레이어 JSX'],
  ['HTML TAILWIND', 'HTML + Tailwind'], ['REACT TAILWIND', 'React + Tailwind'], ['VUE TAILWIND', 'Vue + Tailwind'], ['STORYBOOK TAILWIND', 'Storybook + Tailwind'],
]
const ENDINGS = { HTML: 'html', REACT: 'jsx', VUE: 'vue', STORYBOOK: 'stories.jsx', DESIGN_JSX: 'design.jsx' }
const NOTES = {
  'a fill CSS cannot draw is left out': 'CSS로 그릴 수 없는 채우기를 제외했습니다',
  'the border has one color instead of several or a gradient': '여러 색이나 그라디언트로 된 테두리를 한 가지 색으로 바꿨습니다',
  'glass is only blurred, and grain is left out': '유리 효과는 흐림만 적용하고 노이즈는 제외했습니다',
}
/** Longest code that is shown. Copying and saving give all of it. */
const SHOWN = 20000

let kind = 'CSS'

/** Code for the selected layers. What is shown names pictures; a saved file has them inside. */
async function codeSection(nodes) {
  // The panel fetches full details for only the first 100 layers.
  const [format, styles = 'CSS'] = kind.split(' '), args = { ids: [...state.selection], format, styles }
  const picker = selectField({ label: t('코드 형식'), key: 'code', value: kind, options: KINDS.map(([v, n]) => [v, t(n)]), set: v => { kind = v; refresh() } })
  let result
  try { result = await ask('export_code', args) }
  catch (error) { return section(t('코드'), null, picker, h('p.hint', { role: 'status' }, why(error))) }
  const { code, notes } = result
  const save = () => attempt(async () => {
    const text = format === 'STORYBOOK' ? code : (await ask('export_code', { ...args, embed: true })).code
    download(new Blob([text], { type: 'text/plain' }), clean(nodes[0].name) + '.' + ENDINGS[format])
  })
  return section(t('코드'), [ENDINGS[format] && iconButton('download', t('파일로 저장'), save), iconButton('copy', t('복사'), () => attempt(async () => { await navigator.clipboard.writeText(code); say(t('복사했습니다.')) }))],
    picker,
    h('pre', { tabIndex: 0 }, code.length > SHOWN ? code.slice(0, SHOWN) + '\n…' : code),
    notes.map(note => { const at = note.lastIndexOf(': '); return h('p.hint', note.slice(0, at + 2) + t(NOTES[note.slice(at + 2)] ?? note.slice(at + 2))) }))
}

const fixes = () => found.problems.filter(p => p.fix)
const apply = list => queue(async () => { await ask('apply_transaction', { commands: list.map(p => p.fix), label: 'fix problems', allowProblems: true }); await look() })

async function build(nodes) {
  const isOld = found && (found.version !== state.version || found.for !== (state.selection[0] ?? state.page))
  return [
    section(t('디자인 검사'), iconButton('refresh-cw', t('다시 검사'), look),
      !found || isOld ? h('button.wide', { type: 'button', onclick: () => queue(look) }, icon('scan-search', 15), nodes.length ? t('선택한 레이어 검사') : t('이 페이지 검사'))
        : h('div', h('p.hint', found.total ? t('문제 {0}개', found.total) : t('찾은 문제가 없습니다.')),
          fixes().length > 0 && h('button.wide', { type: 'button', onclick: () => apply(fixes()) }, icon('wand-sparkles', 15), t('고칠 수 있는 문제 {0}개 모두 고치기', fixes().length)),
          found.problems.map(p => h('div.problem', { 'data-severity': p.severity }, h('button.text', { type: 'button', title: p.message, onclick: () => queue(() => goTo(p.id)) }, icon(SIGNS[p.severity], 14), h('span', h('b', t(CHECKS[p.check] ?? p.check)), h('small', p.layer))), p.fix && iconButton('wrench', t('고치기'), () => apply([p])))))),
    usageSection(nodes),
    nodes.length > 0 && await codeSection(nodes),
  ]
}

export const startInspect = () => addTab('inspect', build)
