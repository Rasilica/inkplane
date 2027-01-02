// Text properties in the design tab.
import { addFont, ask } from './link.js'
import { h, iconButton, t } from './dom.js'
import { change, changeText, live } from './edits.js'
import { MIXED, check, numberField, row, section, segments, selectField } from './fields.js'
import { styleMenu } from './looks.js'
import { typing } from './text.js'

const WEIGHTS = [[100, 'Thin'], [200, 'ExtraLight'], [300, 'Light'], [400, 'Regular'], [500, 'Medium'], [600, 'SemiBold'], [700, 'Bold'], [800, 'ExtraBold'], [900, 'Black']]
/** Fonts of this computer the browser let us use, by family. */
export const system = new Map()
let fonts = null
export const forgetFonts = () => { fonts = null }

/** Values of the texts, or of the selected characters while typing. */
function values(nodes) {
  const now = typing(), lists = nodes.flatMap(node => {
    const ranges = node.styledRanges ?? []
    if (now && node.id === now.id && now.end > now.start) {
      const within = ranges.filter(r => r.start < now.end && r.end > now.start)
      const covered = within.reduce((n, r) => n + Math.min(r.end, now.end) - Math.max(r.start, now.start), 0)
      return [...within.map(r => ({ ...node, ...r })), ...(covered < now.end - now.start ? [node] : [])]
    }
    return [node, ...ranges.map(r => ({ ...node, ...r }))]
  })
  return (key, other) => { const all = lists.map(n => n[key] ?? other), first = JSON.stringify(all[0]); return all.every(v => JSON.stringify(v) === first) ? all[0] : MIXED }
}

/** A length is a number of pixels or a text such as `120%`. */
const isShare = v => typeof v === 'string' && v.endsWith('%')
const percent = (value, size) => isShare(value) ? parseFloat(value) : value / size * 100
const weightOf = style => { const name = style.replace(/ ?Italic/i, '').replace(/[ -]/g, '').toLowerCase(); return WEIGHTS.find(([, n]) => n.toLowerCase() === name)?.[0] ?? 400 }

export async function textSection(nodes) {
  fonts ??= await ask('get_fonts')
  const of = values(nodes), family = of('fontFamily'), size = of('fontSize', 12)
  const families = [...new Set([...(family === MIXED || !family ? [] : [family]), ...fonts.available, ...system.keys()])]
  const number = (key, label, mark, more = {}) => numberField({ label, mark, key, value: more.value ?? of(key, more.other), set: v => changeText({ [key]: v }), live: () => { const session = live(); return { set: v => session.set({ [key]: v }), end: session.end } }, ...more })
  const high = of('lineHeight', 'AUTO'), spacing = of('letterSpacing', 0), style = of('fontStyle', 'Regular'), weight = style === MIXED ? MIXED : weightOf(style)
  const missing = family !== MIXED && fonts.used.some(f => f.family === family && f.missing)
  const showLine = high === MIXED ? MIXED : high === 'AUTO' ? null : parseFloat(high)
  const align = of('textAlignHorizontal', 'LEFT'), valign = of('textAlignVertical', 'TOP'), resize = of('textAutoResize', 'NONE')
  const lists = nodes[0].lists?.[0]?.type ?? 'NONE', decoration = of('textDecoration', 'NONE')
  const more = h('div', { hidden: true },
    row(number('paragraphSpacing', t('문단 간격'), 'between-horizontal-start', { min: 0, other: 0 }), number('paragraphIndent', t('첫 줄 들여쓰기'), 'indent-increase', { other: 0 })),
    segments({ label: t('목록'), value: lists, options: [['NONE', 'text', t('목록 없음')], ['UNORDERED', 'list', t('글머리표 목록')], ['ORDERED', 'list-ordered', t('번호 목록')]], set: listType => change({ listType }) }),
    segments({ label: t('대소문자'), value: of('textCase', 'ORIGINAL'), options: [['ORIGINAL', 'type', t('원래대로')], ['UPPER', 'case-upper', t('대문자')], ['LOWER', 'case-lower', t('소문자')], ['TITLE', 'case-sensitive', t('첫 글자 대문자')]], set: textCase => changeText({ textCase }) }),
    row(check(t('넘치면 줄임표'), of('textTruncation', 'DISABLED') === 'ENDING', on => change({ textTruncation: on ? 'ENDING' : 'DISABLED' })), numberField({ label: t('최대 줄 수'), mark: 'text', empty: t('없음'), min: 1, value: of('maxLines', null), set: maxLines => change({ maxLines }) })),
    check(t('글자 높이에 맞춰 위아래 여백 제거'), of('leadingTrim', 'NONE') === 'CAP_HEIGHT', on => change({ leadingTrim: on ? 'CAP_HEIGHT' : 'NONE' })))
  return section(t('텍스트'), h('span', iconButton('palette', t('공유 스타일'), event => styleMenu(event.currentTarget, 'TEXT', 'textStyle')), iconButton('ellipsis', t('텍스트 더보기'), () => { more.hidden = !more.hidden })),
    missing && h('p.hint.warn', t('편집기에 없는 글꼴입니다. 비슷한 글꼴로 표시하고 원래 이름은 유지합니다. 파일 메뉴에서 글꼴을 불러올 수 있습니다.')),
    selectField({ label: t('글꼴'), mark: 'type', value: family, options: families.map(name => [name, name]), set: async fontFamily => { await useSystem(fontFamily); changeText({ fontFamily }) } }),
    row(selectField({ label: t('굵기'), key: 'fontWeight', value: weight, options: WEIGHTS.map(([v, n]) => [v, n]), set: fontWeight => changeText({ fontWeight }) }), number('fontSize', t('글자 크기'), 'a-large-small', { value: size, min: 1, max: 5000 })),
    row(numberField({ label: t('줄 높이'), mark: 'unfold-vertical', key: 'lineHeight', value: showLine, empty: t('자동'), min: 0, suffix: isShare(high) ? '%' : '', set: v => changeText({ lineHeight: v === null ? 'AUTO' : isShare(high) ? v + '%' : v }) }),
      numberField({ label: t('자간'), mark: 'a-arrow-up', key: 'letterSpacing', value: spacing === MIXED ? MIXED : percent(spacing, size === MIXED ? 16 : size), suffix: '%', step: .5, set: v => changeText({ letterSpacing: v + '%' }) })),
    row(segments({ label: t('가로 정렬'), value: align, options: [['LEFT', 'align-left', t('왼쪽 정렬')], ['CENTER', 'align-center', t('가운데 정렬')], ['RIGHT', 'align-right', t('오른쪽 정렬')], ['JUSTIFIED', 'align-justify', t('양쪽 정렬')]], set: textAlignHorizontal => change({ textAlignHorizontal }) }),
      segments({ label: t('세로 정렬'), value: valign, options: [['TOP', 'arrow-up-to-line', t('위쪽 정렬')], ['CENTER', 'fold-vertical', t('가운데 정렬')], ['BOTTOM', 'arrow-down-to-line', t('아래쪽 정렬')]], set: textAlignVertical => change({ textAlignVertical }) })),
    row(segments({ label: t('상자 크기'), value: resize, options: [['WIDTH_AND_HEIGHT', 'move-horizontal', t('너비 자동')], ['HEIGHT', 'move-vertical', t('높이 자동')], ['NONE', 'square', t('고정 크기')]], set: textAutoResize => change({ textAutoResize }) }),
      h('span.pair', iconButton('italic', t('기울임'), () => changeText({ italic: !/Italic/.test(style === MIXED ? '' : style) }), { 'aria-pressed': String(style !== MIXED && /Italic/.test(style)) }), iconButton('underline', t('밑줄'), () => changeText({ textDecoration: decoration === 'UNDERLINE' ? 'NONE' : 'UNDERLINE' }), { 'aria-pressed': String(decoration === 'UNDERLINE') }), iconButton('strikethrough', t('취소선'), () => changeText({ textDecoration: decoration === 'STRIKETHROUGH' ? 'NONE' : 'STRIKETHROUGH' }), { 'aria-pressed': String(decoration === 'STRIKETHROUGH') }))),
    more)
}

/** Load a font of this computer into the engine before it is used. */
export async function useSystem(family) {
  const files = system.get(family)
  if (!files) return
  for (const file of files) await addFont(await (await file.blob()).arrayBuffer())
  system.delete(family)
  forgetFonts()
}

/** Ask the browser for the fonts of this computer. Those the document lacks are loaded at once. */
export async function findSystemFonts() {
  if (!globalThis.queryLocalFonts) throw Error(t('이 브라우저는 컴퓨터의 글꼴을 읽을 수 없습니다. 글꼴 파일을 직접 추가해 주세요.'))
  const found = Map.groupBy(await queryLocalFonts(), font => font.family)
  for (const [family, files] of found) system.set(family, files)
  const { used } = await ask('get_fonts')
  for (const family of new Set(used.filter(font => font.missing).map(font => font.family))) await useSystem(family)
  forgetFonts()
  return found.size
}
