// Fills, strokes and effects in the design tab.
import { ask, state } from './link.js'
import { h, iconButton, menu, t, topmost } from './dom.js'
import { change, changeText, live, run } from './edits.js'
import { MIXED, check, numberField, row, section, selectField } from './fields.js'
import { recipeOf } from './recipes.js'
import { BLENDS, KINDS, css, imageUrl, parse, pickPaint, seen, write } from './color.js'
import { typing } from './text.js'

export const same = (nodes, key, other) => {
  const values = nodes.map(n => n[key] ?? other), first = JSON.stringify(values[0])
  return values.every(v => JSON.stringify(v) === first) ? values[0] : MIXED
}

/** Color variables with the color they have now, for the picker. */
export async function colorVariables() {
  const { collections } = await ask('get_variables')
  const found = new Map()
  for (const set of collections) for (const v of set.variables ?? []) if (v.type === 'COLOR') found.set(v.id, v)
  const color = (v, left = 8) => { const value = v && Object.values(v.values ?? {})[0]; return typeof value === 'string' ? value : value?.alias && left ? color(found.get(value.alias) ?? [...found.values()].find(o => o.name === value.alias), left - 1) : null }
  return [...found.values()].map(v => ({ id: v.id, name: v.name, color: color(v) })).filter(v => v.color).slice(0, 300)
}

/** Fills or strokes as a list. */
export function paintList(nodes, key, title, extra) {
  const paints = same(nodes, key, []), list = paints === MIXED ? null : paints, isFill = key === 'fills'
  const store = value => isFill ? changeText({ [key]: value }) : change({ [key]: value })
  const styleKey = isFill ? 'fillStyle' : 'strokeStyle', style = same(nodes, styleKey, null)
  const add = () => {
    const more = { type: 'SOLID', color: isFill && !list?.length ? '#D9D9D9' : '#000000', ...(list?.length ? { opacity: .2 } : {}) }
    const set = { [key]: [...(list ?? []), more] }
    if (!isFill && nodes.every(n => !n.strokeWeight)) set.strokeWeight = 1
    if (isFill) changeText(set); else change(set)
  }
  const actions = h('span', iconButton('palette', t('공유 스타일'), event => styleMenu(event.currentTarget, 'FILL', styleKey, list)), iconButton('plus', t('{0} 추가', title), add))
  if (style && style !== MIXED) return section(title, actions, styled(style, styleKey, list), extra)
  if (!list) return section(title, actions, h('p.hint', t('서로 다른 값이 섞여 있습니다. 추가하면 모두 바뀝니다.')), extra)
  const rows = list.map((_, back) => {
    const index = list.length - 1 - back, paint = list[index]
    const swap = next => list.map((p, i) => i === index ? next : p)
    const chip = h('button.chip', { type: 'button', 'aria-label': t('색상 바꾸기') }, h('i', { style: { background: css(paint) } }))
    if (paint.type === 'IMAGE') imageUrl(paint.image).then(url => { if (url) chip.firstChild.style.background = `center/cover url(${url})` })
    let session = null
    chip.onclick = async () => pickPaint(chip, paint, {
      variables: await colorVariables(),
      set: next => { session ??= live(); session.set({ [key]: swap(next) }); chip.firstChild.style.background = css(next) },
      done: next => { const mine = session; session = null; if (mine) { mine.set({ [key]: swap(next) }); mine.end() } else store(swap(next)) },
    })
    const name = paint.type === 'SOLID' ? hexInput(paint, next => store(swap(next))) : h('span.name', t(KINDS.find(([k]) => k === paint.type)?.[1] ?? paint.type))
    if (paint.type === 'IMAGE') recipeOf(paint.image).then(made => { if (made) name.textContent = made.mesh ? t('메시 그라디언트') : t('셰이더') })
    const opacity = numberField({ label: t('불투명도'), mark: '%', key: key + index + 'opacity', value: (paint.opacity ?? 1) * 100, min: 0, max: 100, set: v => store(swap({ ...paint, opacity: v / 100 })) })
    const item = h('div.item', { draggable: true }, chip, name, opacity,
      iconButton(paint.visible === false ? 'eye-off' : 'eye', t('표시'), () => store(swap({ ...paint, visible: paint.visible === false }))),
      iconButton('minus', t('지우기'), () => store(list.filter((_, i) => i !== index))))
    item.ondragstart = event => event.dataTransfer.setData('text/x-paint', key + ':' + index)
    item.ondragover = event => { if (event.dataTransfer.types.includes('text/x-paint')) event.preventDefault() }
    item.ondrop = event => {
      const [from, at] = event.dataTransfer.getData('text/x-paint').split(':')
      if (from !== key || Number(at) === index) return
      event.preventDefault()
      const next = [...list], [moved] = next.splice(Number(at), 1)
      next.splice(index, 0, moved)
      store(next)
    }
    if (paint.variable) name.title = t('변수로 정한 색상')
    return item
  })
  return section(title, actions, rows, list.length > 0 || !isFill ? extra : null)
}

function hexInput(paint, set) {
  const input = h('input.name', { value: paint.color.slice(1), 'aria-label': t('색상 코드'), spellcheck: false, maxLength: 9 })
  input.addEventListener('focus', () => input.select())
  input.addEventListener('keydown', event => { event.stopPropagation(); if (event.key === 'Enter') input.blur(); if (event.key === 'Escape') { input.value = paint.color.slice(1); input.blur() } })
  input.addEventListener('blur', () => {
    const text = input.value.trim().replace('#', '')
    if (!/^([\da-f]{3}|[\da-f]{6}|[\da-f]{8})$/i.test(text) || '#' + text.toUpperCase() === paint.color) { input.value = paint.color.slice(1); return }
    const [r, g, b, a] = parse(text), { variable, ...rest } = paint
    set({ ...rest, color: write([r, g, b]), ...(text.length === 8 ? { opacity: Math.round(a * 100) / 100 } : {}) })
  })
  return input
}

export function styled(style, key, list) {
  const name = h('span.name', style)
  ask('get_styles').then(({ styles }) => { const found = styles.find(s => s.id === style); if (found) name.textContent = found.name })
  return h('div.item.style', list?.[0] && h('span.chip', h('i', { style: { background: css(list[0]) } })), name, iconButton('unlink', t('스타일 연결 끊기'), () => change({ [key]: null })))
}

/** Choose a shared style or make one from the first selected layer. */
export async function styleMenu(anchor, type, key, value) {
  const { styles } = await ask('get_styles'), ids = [...state.selection]
  const prop = { FILL: 'fills', EFFECT: 'effects', GRID: 'layoutGrids' }[type]
  menu(anchor, [
    [t('새 스타일 만들기…'), async () => {
      const name = prompt(t('스타일 이름'), t('새 스타일'))
      if (!name) return
      let look = { [prop]: value ?? [] }
      if (type === 'TEXT') { const n = await ask('get_node', { id: ids[0] }); look = Object.fromEntries(['fontFamily', 'fontStyle', 'fontSize', 'lineHeight', 'letterSpacing', 'textCase', 'textDecoration'].filter(k => n[k] !== undefined).map(k => [k, n[k]])) }
      await run('create_style', { type, name, ...look })
      const made = (await ask('get_styles')).styles.findLast(s => s.name === name)
      if (made) change({ [key]: made.id }, ids)
    }],
    ...(styles.some(s => (s.styleType ?? s.type) === type) ? [null] : []),
    ...styles.filter(s => (s.styleType ?? s.type) === type).slice(0, 40).map(s => [s.name, () => change({ [key]: s.id }, ids)]),
  ])
}

const JOINS = [['MITER', '각지게'], ['BEVEL', '깎기'], ['ROUND', '둥글게']]
export const CAPS = [['NONE', '없음'], ['SQUARE', '사각'], ['ROUND', '둥글게'], ['ARROW_LINES', '선 화살표'], ['ARROW_EQUILATERAL', '삼각 화살표'], ['TRIANGLE_FILLED', '채운 삼각형'], ['CIRCLE_FILLED', '채운 원'], ['DIAMOND_FILLED', '채운 마름모']]

export function strokeExtras(nodes) {
  if (!nodes.some(n => n.strokes?.length)) return null
  const four = nodes.every(n => /FRAME|COMPONENT|INSTANCE|RECTANGLE/.test(n.type)), sides = same(nodes, 'strokeWeights', null)
  const weight = same(nodes, 'strokeWeight', 1), dash = same(nodes, 'dashPattern', [])
  const each = i => numberField({ label: [t('위쪽'), t('오른쪽'), t('아래쪽'), t('왼쪽')][i], mark: ['panel-top', 'panel-right', 'panel-bottom', 'panel-left'][i], key: 'weight' + i, min: 0, value: Array.isArray(sides) ? sides[i] : weight, set: v => change({ [['strokeTopWeight', 'strokeRightWeight', 'strokeBottomWeight', 'strokeLeftWeight'][i]]: v }) })
  const flat = nodes.every(n => /LINE|VECTOR/.test(n.type))
  const box = h('div', { hidden: !dash.length && !Array.isArray(sides) },
    four && row(each(0), each(2)), four && row(each(3), each(1)),
    row(numberField({ label: t('점선 길이'), mark: 'grip-horizontal', min: 0, value: dash === MIXED ? MIXED : dash[0] ?? 0, set: v => change({ dashPattern: v ? [v, dash[1] ?? v] : [] }) }), numberField({ label: t('점선 간격'), mark: 'space', min: 0, value: dash === MIXED ? MIXED : dash[1] ?? dash[0] ?? 0, set: v => change({ dashPattern: [dash[0] || v, v] }) })),
    row(selectField({ label: t('이음새'), mark: 'corner-up-right', value: same(nodes, 'strokeJoin', 'MITER'), options: JOINS.map(([v, n]) => [v, t(n)]), set: strokeJoin => change({ strokeJoin }) }), selectField({ label: t('끝 모양'), mark: 'move-up-right', value: same(nodes, 'strokeCap', 'NONE'), options: CAPS.map(([v, n]) => [v, t(n)]), set: strokeCap => change({ strokeCap }) })))
  return h('div', row(
    numberField({ label: t('두께'), mark: 'align-justify', key: 'strokeWeight', value: weight, min: 0, set: strokeWeight => change({ strokeWeight }), live: () => { const session = live(); return { set: strokeWeight => session.set({ strokeWeight }), end: session.end } } }),
    !flat && selectField({ label: t('테두리 위치'), value: same(nodes, 'strokeAlign', 'CENTER'), options: [['INSIDE', t('안쪽')], ['CENTER', t('가운데')], ['OUTSIDE', t('바깥쪽')]], set: strokeAlign => change({ strokeAlign }) }),
    iconButton('ellipsis', t('테두리 더보기'), () => { box.hidden = !box.hidden })), box)
}

// ── Effects ──────────────────────────────────────────────────────────────

export const EFFECTS = [['DROP_SHADOW', '그림자'], ['INNER_SHADOW', '안쪽 그림자'], ['LAYER_BLUR', '레이어 흐림'], ['BACKGROUND_BLUR', '배경 흐림'], ['GLASS', '리퀴드 글라스'], ['NOISE', '노이즈'], ['TEXTURE', '질감']]
const FRESH = {
  DROP_SHADOW: { type: 'DROP_SHADOW', offset: { x: 0, y: 4 }, radius: 12, spread: 0, color: '#00000040' }, INNER_SHADOW: { type: 'INNER_SHADOW', offset: { x: 0, y: 2 }, radius: 4, spread: 0, color: '#00000040' },
  LAYER_BLUR: { type: 'LAYER_BLUR', radius: 8 }, BACKGROUND_BLUR: { type: 'BACKGROUND_BLUR', radius: 20 },
  GLASS: { type: 'GLASS', radius: 6, refraction: .6, depth: 24, dispersion: .3, lightIntensity: .7, lightAngle: -45, splay: .2 },
  NOISE: { type: 'NOISE', noiseType: 'MONOTONE', noiseSize: 1, density: .5, color: '#00000040' }, TEXTURE: { type: 'TEXTURE', noiseSize: 4, radius: 8, clipToShape: false },
}
const GLASSES = [['맑은 유리', { radius: 2, refraction: .7, depth: 30, dispersion: .2 }], ['서리 유리', { radius: 24, refraction: .3, depth: 16, dispersion: 0 }], ['프리즘', { radius: 4, refraction: .8, depth: 36, dispersion: .9 }], ['얇은 물방울', { radius: 0, refraction: 1, depth: 14, dispersion: .4 }]]

export function effectList(nodes) {
  const effects = same(nodes, 'effects', []), list = effects === MIXED ? null : effects, style = same(nodes, 'effectStyle', null)
  const store = value => change({ effects: value })
  const actions = h('span', iconButton('palette', t('공유 스타일'), event => styleMenu(event.currentTarget, 'EFFECT', 'effectStyle', list)), iconButton('plus', t('효과 추가'), event => menu(event.currentTarget, EFFECTS.map(([type, name]) => [t(name), () => store([...(list ?? []), FRESH[type]])]))))
  if (style && style !== MIXED) return section(t('효과'), actions, styled(style, 'effectStyle'))
  if (!list) return section(t('효과'), actions, h('p.hint', t('서로 다른 값이 섞여 있습니다. 추가하면 모두 바뀝니다.')))
  return section(t('효과'), actions, backdropFields(nodes, list), list.map((effect, index) => {
    const swap = next => list.map((e, i) => i === index ? next : e)
    const open = h('button.icon', { type: 'button', title: t('효과 설정'), 'aria-label': t('효과 설정') }, h('span.name', t(EFFECTS.find(([k]) => k === effect.type)?.[1] ?? effect.type)))
    open.className = 'wide'
    open.onclick = () => effectBox(open, effect, next => store(swap(next)), swap)
    return h('div.item', open, iconButton(effect.visible === false ? 'eye-off' : 'eye', t('표시'), () => store(swap({ ...effect, visible: effect.visible === false }))), iconButton('minus', t('지우기'), () => store(list.filter((_, i) => i !== index))))
  }))
}

/** How glass changes what is behind it: larger and with more or less color. */
function backdropFields(nodes, effects) {
  const now = same(nodes, 'backdrop', null)
  if (!now && !effects.some(e => e.type === 'GLASS' || e.type === 'BACKGROUND_BLUR')) return null
  const field = (key, label, mark, min, max) => numberField({ label, mark, key, min, max, suffix: '%', value: now === MIXED ? MIXED : Math.round((now?.[key] ?? 1) * 100), set: v => change({ backdrop: { magnification: 1, saturation: 1, ...(now === MIXED ? null : now), [key]: v / 100 } }) })
  return row(field('magnification', t('뒤쪽 확대'), 'zoom-in', 100, 300), field('saturation', t('뒤쪽 채도'), 'droplets', 0, 200))
}

function effectBox(anchor, effect, set, swap) {
  const box = h('div.picker', { popover: 'auto', role: 'dialog', 'aria-label': t('효과 설정') })
  const put = more => { effect = { ...effect, ...more }; set(effect) }
  // `next` gives what a value of the field means for the effect.
  const field = (label, mark, value, next, more) => numberField({ label, mark, value, ...more, set: v => put(next(v)), live: () => { const session = live(); return { set: v => { effect = { ...effect, ...next(v) }; session.set({ effects: swap(effect) }) }, end: session.end } } })
  const number = (key, label, mark, more = {}) => { const by = more.scale ?? 1; return field(label, mark, (effect[key] ?? 0) * by, v => ({ [key]: v / by }), more) }
  const offset = axis => field(axis.toUpperCase(), axis.toUpperCase(), effect.offset?.[axis] ?? 0, v => ({ offset: { ...effect.offset, [axis]: v } }))
  const color = (key, label) => {
    const chip = h('button.chip', { type: 'button', 'aria-label': label }, h('i', { style: { background: seen(effect[key]) } }))
    chip.onclick = event => { event.stopPropagation(); colorBox.hidden = !colorBox.hidden }
    const hex = h('input', { value: effect[key].slice(1, 7), 'aria-label': label, spellcheck: false })
    hex.addEventListener('keydown', e => { e.stopPropagation(); if (e.key === 'Enter') hex.blur() })
    hex.addEventListener('blur', () => { const code = hex.value.trim().replace('#', ''); if (/^[\da-f]{6}$/i.test(code)) { put({ [key]: '#' + code.toUpperCase() + effect[key].slice(7) }); chip.firstChild.style.background = seen(effect[key]) } hex.value = effect[key].slice(1, 7) })
    const [r, g, b, a] = parse(effect[key])
    const well = h('input', { type: 'color', value: write([r, g, b]).toLowerCase(), 'aria-label': label })
    const colorBox = h('div.row', { hidden: true }, well)
    well.addEventListener('change', () => { put({ [key]: write([...parse(well.value).slice(0, 3), parse(effect[key])[3]]) }); hex.value = effect[key].slice(1, 7); chip.firstChild.style.background = seen(effect[key]) })
    return h('div', row(h('label.field', chip, hex), field(t('불투명도'), '%', Math.round(a * 100), v => ({ [key]: write([...parse(effect[key]).slice(0, 3), v / 100]) }), { min: 0, max: 100 })), colorBox)
  }
  const percent = { min: 0, max: 100, suffix: '%', scale: 100 }, blur = effect.type === 'LAYER_BLUR' || effect.type === 'BACKGROUND_BLUR'
  const draw = () => box.replaceChildren(h('h3', t(EFFECTS.find(([k]) => k === effect.type)?.[1] ?? '')), ...[
    effect.offset && row(offset('x'), offset('y')),
    effect.type !== 'NOISE' && row(number('radius', effect.type === 'GLASS' ? t('흐림') : t('반경'), 'droplet', { min: 0, max: 500 }), effect.offset && number('spread', t('확산'), 'expand')),
    effect.color && effect.noiseType !== 'MULTITONE' && color('color', t('색상')),
    effect.noiseType === 'DUOTONE' && color('secondaryColor', t('두 번째 색상')),
    effect.offset && check(t('투명한 부분 뒤에도 표시'), effect.showShadowBehindNode === true, on => put({ showShadowBehindNode: on })),
    blur && check(t('점점 흐리게'), effect.blurType === 'PROGRESSIVE', on => { put(on ? { blurType: 'PROGRESSIVE', startRadius: 0, startOffset: { x: .5, y: 0 }, endOffset: { x: .5, y: 1 } } : { blurType: 'NORMAL' }); draw() }),
    effect.blurType === 'PROGRESSIVE' && row(number('startRadius', t('시작 반경'), 'droplet', { min: 0 }), selectField({ label: t('방향'), value: `${effect.endOffset.x - effect.startOffset.x},${effect.endOffset.y - effect.startOffset.y}`, options: [['0,1', t('아래로')], ['0,-1', t('위로')], ['1,0', t('오른쪽으로')], ['-1,0', t('왼쪽으로')]], set: v => { const [x, y] = v.split(',').map(Number); put({ startOffset: { x: .5 - x / 2, y: .5 - y / 2 }, endOffset: { x: .5 + x / 2, y: .5 + y / 2 } }) } })),
    effect.type === 'GLASS' && [h('div.presets', GLASSES.map(([name, look]) => h('button', { type: 'button', onclick: () => { put(look); draw() } }, t(name)))),
      row(number('refraction', t('굴절'), 'waves', percent), number('depth', t('두께'), 'box', { min: 0, max: 500 })), row(number('dispersion', t('색 번짐'), 'rainbow', percent), number('splay', t('퍼짐'), 'expand', percent)), row(number('lightIntensity', t('빛 세기'), 'sun', percent), number('lightAngle', t('빛 각도'), 'rotate-cw', { suffix: '°' }))],
    effect.noiseSize !== undefined && row(number('noiseSize', t('입자 크기'), 'grip', { min: .1, max: 100 }), effect.type === 'NOISE' && number('density', t('밀도'), 'chart-scatter', percent)),
    effect.noiseType === 'MULTITONE' && row(number('opacity', t('불투명도'), '%', percent)),
    effect.type === 'TEXTURE' && check(t('모양의 윤곽 유지'), effect.clipToShape === true, on => put({ clipToShape: on })),
    effect.type === 'NOISE' && selectField({ label: t('노이즈 종류'), value: effect.noiseType, options: [['MONOTONE', t('한 색')], ['DUOTONE', t('두 색')], ['MULTITONE', t('여러 색')]], set: noiseType => { put({ noiseType }); draw() } }),
    (effect.offset || effect.type === 'NOISE') && selectField({ label: t('혼합 모드'), value: effect.blendMode ?? 'NORMAL', options: BLENDS.map(([v, n]) => [v, t(n)]), set: blendMode => put({ blendMode }) }),
  ].flat().filter(Boolean))
  draw()
  topmost().append(box)
  box.showPopover()
  const area = anchor.getBoundingClientRect(), side = document.getElementById('right').getBoundingClientRect()
  box.style.left = Math.max(8, side.left - box.offsetWidth - 8) + 'px'
  box.style.top = Math.max(8, Math.min(area.top - 20, innerHeight - box.offsetHeight - 8)) + 'px'
  box.addEventListener('toggle', event => { if (event.newState === 'closed') box.remove() })
}

export { typing }
