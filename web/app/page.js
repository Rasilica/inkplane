// The design tab when nothing is selected: the page, shared styles and variables.
import { ask, state } from './link.js'
import { h, icon, iconButton, t } from './dom.js'
import { change, run } from './edits.js'
import { check, row, section, selectField, textField } from './fields.js'
import { css, parse, pickPaint, seen, write } from './color.js'
import { setPaper } from './overlay.js'
import { openVariables } from './tokens.js'

// Whether colors keep their look, rather than their numbers, when the space changes.
let convert = true

export async function pageSection() {
  const [page, { styles }] = await Promise.all([ask('get_node', { id: state.page }), ask('get_styles')])
  const color = page.background ?? '#1E1E1E', ids = [state.page]
  const chip = h('button.chip', { type: 'button', 'aria-label': t('페이지 배경색') }, h('i', { style: { background: seen(color) } }))
  chip.onclick = () => pickPaint(chip, { color }, { plain: true, set: next => { chip.firstChild.style.background = seen(next.color) }, done: next => change({ background: write(parse(next.color).slice(0, 3)) }, ids) })
  const group = (type, name) => {
    const list = styles.filter(s => (s.styleType ?? s.type) === type)
    return list.length > 0 && h('div', h('h4', name), list.map(s => h('div.item', type === 'FILL' ? h('span.chip', h('i', { style: { background: css(s.fills?.[0] ?? { type: 'SOLID', color: '#888888' }) } })) : icon({ TEXT: 'type', GRID: 'grid-3x3' }[type] ?? 'sparkles', 14),
      textField({ label: t('스타일 이름'), key: s.id, value: s.name, set: name => change({ name }, [s.id]) }),
      type === 'FILL' && s.fills?.length > 0 && iconButton('pencil', t('스타일 바꾸기'), event => pickPaint(event.currentTarget, s.fills[0], { set() {}, done: next => change({ fills: [next, ...s.fills.slice(1)] }, [s.id]) })),
      iconButton('trash-2', t('지우기'), () => run('delete_node', { id: s.id })))))
  }
  return [
    section(t('페이지'), null, row(h('label.field', chip, h('span', color)))),
    section(t('문서 색 공간'), null,
      selectField({ label: t('문서 색 공간'), value: state.wide ? 'DISPLAY_P3' : 'SRGB', options: [['SRGB', 'sRGB'], ['DISPLAY_P3', 'Display P3']], set: profile => run('set_color_profile', { profile, convert }) }),
      check(t('바꿀 때 보이는 색 유지'), convert, v => { convert = v })),
    section(t('변수'), iconButton('sliders-horizontal', t('변수 편집'), openVariables), h('button.wide', { type: 'button', onclick: openVariables }, icon('variable', 15), t('색상·숫자 변수와 모드 편집'))),
    section(t('공유 스타일'), null, styles.length ? [group('FILL', t('색상')), group('TEXT', t('텍스트')), group('EFFECT', t('효과')), group('GRID', t('레이아웃 가이드'))] : h('p.hint', t('레이어를 선택하고 스타일 버튼에서 새 스타일을 만들 수 있습니다.'))),
  ]
}

/** Keep the color around the tiles the same as the page. */
export async function followPaper() {
  const page = await ask('get_node', { id: state.page }).catch(() => null)
  if (page) setPaper(seen(page.background ?? '#1E1E1E'))
}
