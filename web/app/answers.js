// How a talk with a model looks: what was said, and the tools that were used.
import { h, icon, t } from './dom.js'

const TOOLS = {
  get_document: '문서 살펴보기', get_page: '페이지 살펴보기', get_selection: '선택한 레이어 읽기', get_node: '레이어 읽기', query_nodes: '레이어 찾기', get_layout: '배치 읽기', get_styles: '스타일 읽기', get_variables: '변수 읽기',
  get_components: '컴포넌트 읽기', inspect_design: '디자인 검사', render_node: '화면 확인', create_node: '레이어 만들기', update_node: '레이어 바꾸기', delete_node: '레이어 지우기', move_node: '레이어 옮기기', duplicate_node: '레이어 복제',
  set_text: '글자 바꾸기', set_auto_layout: '자동 배치 설정', create_component: '컴포넌트 만들기', create_instance: '인스턴스 만들기', apply_design_tokens: '변수 연결', import_svg: 'SVG 넣기', create_from_jsx: '레이어 만들기', export_code: '코드 만들기',
  list_commands: '명령 찾아보기', run_commands: '여러 명령 실행', run_script: '스크립트 실행', create_spec: '문서 쓰기', set_spec: '문서 고치기',
  search_photos: '사진 찾기', place_photo: '사진 넣기', generate_image: '이미지 그리기', generate_vector: '벡터 그리기', search_web: '웹 검색',
}
const SHOWN = 4_000

const PARTS = /(\*\*[^*]+\*\*|`[^`]+`|(?<![*\w])\*[^*\s](?:[^*]*[^*\s])?\*(?![*\w]))/
const inline = text => text.split(PARTS).map((part, i) => i % 2 === 0 ? part : part[0] === '`' ? h('code', part.slice(1, -1)) : part[1] === '*' ? h('strong', part.slice(2, -2)) : h('em', part.slice(1, -1)))

/** The few marks of Markdown that answers use, as elements. Nothing in a text becomes HTML. */
export function rich(text) {
  const out = []
  text.split(/^```[^\n]*(?:\n|$)/m).forEach((part, i) => {
    if (i % 2) { out.push(h('pre', part.replace(/\n$/, ''))); return }
    let list = null, table = null
    for (const line of part.split('\n')) {
      if (/^\s*\|.+\|\s*$/.test(line)) {
        if (/^[\s|:-]+$/.test(line)) continue
        if (!table) out.push(h('div.sheet', { tabIndex: 0, role: 'group' }, table = h('table')))
        const cell = table.children.length ? 'td' : 'th'
        table.append(h('tr', line.trim().slice(1, -1).split('|').map(one => h(cell, inline(one.trim())))))
        continue
      }
      table = null
      const [, mark, item] = /^\s*([-*•]|\d+[.)])\s+(.*)$/.exec(line) ?? [], title = /^#{1,6}\s+(.*)$/.exec(line)
      if (mark) {
        const tag = /\d/.test(mark) ? 'ol' : 'ul'
        if (list?.tagName.toLowerCase() !== tag) out.push(list = h(tag, tag === 'ol' ? { start: parseInt(mark) } : {}))
        list.append(h('li', inline(item)))
        continue
      }
      list = null
      if (/^(-{3,}|\*{3,})\s*$/.test(line)) out.push(h('hr'))
      else if (title) out.push(h('p.title', inline(title[1])))
      else if (line.trim()) out.push(h('p', inline(line)))
    }
  })
  return out
}

const source = ({ type, data }) => `data:${type};base64,${data}`
export const pictures = (images, drop) => h('div.pictures', images.map((one, i) => drop ? h('button', { type: 'button', title: t('첨부 취소'), 'aria-label': t('첨부 취소'), onclick: () => drop(i) }, h('img', { src: source(one), alt: '' })) : h('img', { src: source(one), alt: t('첨부한 이미지') })))

const cut = text => text.length > SHOWN ? text.slice(0, SHOWN) + '\n…' : text

const titleOf = ({ name, input }) => {
  const called = name === 'run_command' && typeof input?.name === 'string' ? input.name : name
  return TOOLS[called] ? t(TOOLS[called]) : called
}

/** What a model is at, from what there is of its answer. */
export function doing(blocks = []) {
  const tool = blocks.find(one => one.type === 'tool' && !one.result)
  return tool ? titleOf(tool) + '…' : blocks.at(-1)?.type === 'text' && blocks.at(-1).text ? t('답변을 쓰는 중…') : t('생각하는 중…')
}

/** Fill an element when it is unfolded, and remember that in `open`. */
function unfolds(el, id, open, fill) {
  const show = () => { if (el.children.length === 1) el.append(...fill()) }
  if (open.has(id)) show()
  el.addEventListener('toggle', () => { if (el.open) { open.add(id); show() } else open.delete(id) })
  return el
}

/** A tool that was used. `open` holds the ids of those that are unfolded. */
function toolView(tool, { open, isRunning }) {
  const { id, input, text, result } = tool, title = titleOf(tool)
  const state = result ? result.isError ? 'failed' : 'done' : isRunning ? 'running' : 'stopped', words = { failed: t('실패'), running: t('진행 중'), stopped: t('중단됨') }
  const el = h('details.tool', { open: open.has(id), 'data-state': state }, h('summary', icon(state === 'done' ? 'check' : state === 'running' ? 'loader' : 'circle-alert', 13), h('span', title), words[state] && h('small', words[state])))
  return unfolds(el, id, open, () => {
    const code = typeof input.code === 'string' ? input.code : typeof input.jsx === 'string' ? input.jsx : Object.keys(input).length ? JSON.stringify(input, null, 1) : text
    return [h('pre', cut(code)), ...result ? [result.image && h('img', { src: source(result.image), alt: t('모델이 확인한 화면') }), h('pre', cut(result.text))].filter(Boolean) : []]
  })
}

/** Tools that were used one after the other, in one line until somebody wants to see them. */
function toolsView(tools, more) {
  if (tools.length === 1) return toolView(tools[0], more)
  const id = 'all ' + tools[0].id, titles = [...new Set(tools.map(titleOf))].join(', '), isLost = tools.every(one => one.result?.isError)
  const el = h('details.tools', { open: more.open.has(id) }, h('summary', icon(isLost ? 'circle-alert' : 'list-checks', 13), h('span', { title: titles }, titles), h('small', t('{0}개', tools.length))))
  return unfolds(el, id, more.open, () => tools.map(one => toolView(one, more)))
}

/** A talk in the pieces that are shown, each a list: what a person wrote, words of the model, or tools it used one after the other. */
export function piecesOf(messages) {
  const out = []
  for (const one of messages.flatMap(message => message.role === 'user' ? [message] : message.blocks)) {
    if (one.type === 'text' && !one.text.trim()) continue
    if (one.type === 'tool' && out.at(-1)?.[0].type === 'tool') out.at(-1).push(one)
    else out.push([one])
  }
  return out
}

export function pieceView(piece, more) {
  const [{ role, type, text, images }] = piece
  if (role === 'user') return h('div.mine', images?.length > 0 && pictures(images), h('p', text))
  return type === 'text' ? h('div.answer', rich(text)) : toolsView(piece, more)
}

/** The words of the model since the person wrote last. */
export const wordsOf = messages => messages.slice(messages.findLastIndex(one => one.role === 'user') + 1).flatMap(one => one.blocks).filter(one => one.type === 'text' && one.text.trim()).map(one => one.text.trim()).join('\n\n')
