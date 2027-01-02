// Choosing a color, gradient or picture for a paint.
import { ask, state } from './link.js'
import { h, icon, iconButton, say, t, topmost, why } from './dom.js'
import { numberField, selectField } from './fields.js'
import { setLive } from './edits.js'
import { EXAMPLES, editRecipe, recipeOf } from './recipes.js'
import { choosePhoto, makePicture } from './photos.js'
import { fromScreen, parse, seen, write } from './rgb.js'

export { fromScreen, parse, seen, write }

export function toHsv([r, g, b]) {
  const most = Math.max(r, g, b), span = most - Math.min(r, g, b)
  const hue = !span ? 0 : most === r ? ((g - b) / span + 6) % 6 : most === g ? (b - r) / span + 2 : (r - g) / span + 4
  return [hue / 6, most ? span / most : 0, most]
}
export function fromHsv([h, s, v]) {
  const part = n => { const k = (n + h * 6) % 6; return v - v * s * Math.max(0, Math.min(k, 4 - k, 1)) }
  return [part(5), part(3), part(1)]
}

export const KINDS = [['SOLID', '단색'], ['GRADIENT_LINEAR', '선형 그라디언트'], ['GRADIENT_RADIAL', '원형 그라디언트'], ['GRADIENT_ANGULAR', '각도 그라디언트'], ['GRADIENT_DIAMOND', '마름모 그라디언트'], ['IMAGE', '이미지'], ['MESH', '메시 그라디언트'], ['SHADER', '셰이더']]
export const BLENDS = [['NORMAL', '보통'], ['DARKEN', '어둡게'], ['MULTIPLY', '곱하기'], ['LINEAR_BURN', '선형 번'], ['COLOR_BURN', '색상 번'], ['LIGHTEN', '밝게'], ['SCREEN', '스크린'], ['LINEAR_DODGE', '선형 닷지'], ['COLOR_DODGE', '색상 닷지'], ['OVERLAY', '오버레이'], ['SOFT_LIGHT', '소프트 라이트'], ['HARD_LIGHT', '하드 라이트'], ['DIFFERENCE', '차이'], ['EXCLUSION', '제외'], ['HUE', '색조'], ['SATURATION', '채도'], ['COLOR', '색상'], ['LUMINOSITY', '광도']]

const urls = new Map()
/** An address for a picture of the document. */
export async function imageUrl(hash) {
  if (!urls.has(hash)) urls.set(hash, ask('image', { hash }).then(blob => URL.createObjectURL(blob), () => ''))
  return urls.get(hash)
}
export function forgetImages() { for (const url of urls.values()) url.then(u => u && URL.revokeObjectURL(u)); urls.clear() }

/** How a paint looks, as a CSS background. */
export function css(paint) {
  if (paint.type === 'SOLID') { const [r, g, b, a] = parse(paint.color); return seen(write([r, g, b, a * (paint.opacity ?? 1)])) }
  if (!paint.stops) return '#888'
  const stops = paint.stops.map(s => `${seen(s.color)} ${s.position * 100}%`).join(', ')
  return paint.type === 'GRADIENT_LINEAR' ? `linear-gradient(${angleOf(paint) + 90}deg, ${stops})` : paint.type === 'GRADIENT_ANGULAR' ? `conic-gradient(${stops})` : `radial-gradient(${stops})`
}

export const angleOf = paint => paint.transform ? Math.round(Math.atan2(paint.transform[1], paint.transform[0]) / Math.PI * 180) : 0

const blend = (a, b, at) => { const [from, to] = [parse(a), parse(b)]; return write(from.map((v, i) => v + (to[i] - v) * at)) }
/** Nine colors around one, to start a mesh with. */
function firstMesh(color) {
  const [hue, s, v] = toHsv(parse(color)), near = (turn, light) => write(fromHsv([(hue + turn + 1) % 1, Math.min(1, Math.max(.35, s) * light), Math.min(1, Math.max(.75, v) * (1.5 - light / 2))]))
  const points = [[0, .5], [.08, .8], [.16, 1], [-.08, .8], [0, 1], [.08, .6], [-.16, 1], [-.08, .6], [0, .3]].map(([turn, light], i) => ({ at: [i % 3 / 2, Math.floor(i / 3) / 2], color: near(turn, light) }))
  return { mesh: { columns: 3, rows: 3, points } }
}

let open = null
export const closePicker = () => { open?.remove(); open = null }

/**
 * Show the picker beside `anchor`. `set(paint)` gets every change while dragging, `done(paint)`
 * the last one. With `plain` only a color can be chosen.
 */
export async function pickPaint(anchor, paint, { set, done, plain = false, variables = [] }) {
  closePicker()
  let stop = 0
  const box = h('div.picker', { popover: 'auto', role: 'dialog', 'aria-label': t('색상 선택') })
  open = box
  let hsv, alpha, art = null
  const isFlat = () => paint.type === 'SOLID' || plain, isPicture = () => paint.type === 'IMAGE' && !plain && !art
  const edit = recipe => {
    art?.el.remove()
    art = recipe && editRecipe(recipe, blend, (image, finished) => { paint = { ...paint, image }; if (finished) done(paint); else set(paint); imageUrl(image).then(art?.shown) })
    if (!art) return
    art.picked = () => refresh()
    imageUrl(paint.image).then(art.shown)
    top.after(art.el)
  }
  const read = () => {
    const color = parse(art ? art.color ?? '#000000' : isFlat() ? paint.color : paint.stops?.[stop]?.color ?? '#000000')
    const next = toHsv(color)
    // Gray has no hue of its own; keep the one chosen.
    hsv = next[1] === 0 && hsv ? [hsv[0], next[2] === 0 ? hsv[1] : 0, next[2]] : next
    alpha = isPicture() || (isFlat() && !plain) ? paint.opacity ?? 1 : color[3]
  }
  const store = finished => {
    const color = fromHsv(hsv)
    if (art) { art.setColor(write([...color, alpha]), finished); refresh(); return }
    if (plain) paint = { ...paint, color: write([...color, alpha]) }
    else if (isPicture()) paint = { ...paint, opacity: alpha }
    else if (isFlat()) { paint = { ...paint, color: write(color), opacity: Math.round(alpha * 100) / 100 }; delete paint.variable }
    else paint = { ...paint, stops: paint.stops.map((s, i) => i === stop ? { position: s.position, color: write([...color, alpha]) } : s) }
    if (finished) done(paint); else set(paint)
    refresh()
  }
  const drag = (el, move) => el.addEventListener('pointerdown', event => {
    event.preventDefault()
    el.setPointerCapture(event.pointerId)
    setLive(true)
    const at = e => { const b = el.getBoundingClientRect(); move(Math.min(1, Math.max(0, (e.clientX - b.left) / b.width)), Math.min(1, Math.max(0, (e.clientY - b.top) / b.height))) }
    at(event); store(false)
    el.onpointermove = e => { at(e); store(false) }
    el.onpointerup = el.onpointercancel = () => { el.onpointermove = el.onpointerup = el.onpointercancel = null; setLive(false); store(true) }
  })
  const square = h('div.square', { tabIndex: 0, role: 'slider', 'aria-label': t('채도와 밝기') }, h('i')), hue = h('div.hue', { tabIndex: 0, role: 'slider', 'aria-label': t('색조') }, h('i')), clear = h('div.alpha', { tabIndex: 0, role: 'slider', 'aria-label': t('불투명도') }, h('i'))
  drag(square, (x, y) => { hsv = [hsv[0], x, 1 - y] })
  drag(hue, x => { hsv = [Math.min(x, .9999), hsv[1], hsv[2]] })
  drag(clear, x => { alpha = Math.round(x * 100) / 100 })
  const nudge = (el, f) => el.addEventListener('keydown', event => { const by = { ArrowLeft: [-1, 0], ArrowRight: [1, 0], ArrowUp: [0, 1], ArrowDown: [0, -1] }[event.key]; if (!by) return; event.preventDefault(); event.stopPropagation(); f(by[0] * .01, by[1] * .01); store(true) })
  const kept = v => Math.min(1, Math.max(0, v))
  nudge(square, (x, y) => { hsv = [hsv[0], kept(hsv[1] + x), kept(hsv[2] + y)] })
  nudge(hue, x => { hsv = [kept(hsv[0] + x), hsv[1], hsv[2]] })
  nudge(clear, x => { alpha = kept(alpha + x) })
  const hex = h('input', { 'aria-label': t('색상 코드'), spellcheck: false, maxLength: 9 })
  hex.addEventListener('keydown', event => { event.stopPropagation(); if (event.key === 'Enter') hex.blur() })
  hex.addEventListener('blur', () => {
    const text = hex.value.trim().replace('#', '')
    if (!/^([\da-f]{3,4}|[\da-f]{6}|[\da-f]{8})$/i.test(text)) { refresh(); return }
    const next = parse(text)
    if (write(next.slice(0, 3)) === write(fromHsv(hsv)) && (text.length % 4 || next[3] === alpha)) return
    hsv = toHsv(next)
    if (!(text.length % 4)) alpha = next[3]
    store(true)
  })
  const share = h('span')
  const top = h('div.row'), ramp = h('div.ramp'), extra = h('div.extra')

  const refresh = () => {
    read()
    const pure = seen(write(fromHsv([hsv[0], 1, 1]))), now = seen(write(fromHsv(hsv)))
    square.style.background = `linear-gradient(#0000,#000),linear-gradient(90deg,#fff,#fff0),${pure}`
    Object.assign(square.firstChild.style, { left: hsv[1] * 100 + '%', top: (1 - hsv[2]) * 100 + '%', background: now })
    hue.firstChild.style.left = hsv[0] * 100 + '%'
    clear.firstChild.style.left = alpha * 100 + '%'
    clear.style.setProperty('--color', now)
    if (document.activeElement !== hex) hex.value = write(fromHsv(hsv)).slice(1)
    share.replaceChildren(numberField({ label: t('불투명도'), mark: '%', value: Math.round(alpha * 100), min: 0, max: 100, set: v => { alpha = v / 100; store(true) } }))
    const flat = isFlat(), picture = isPicture()
    for (const el of [square, hue, clear, hex.closest('.row')]) if (el) el.hidden = picture || art && !art.color
    ramp.hidden = flat || picture || !!art
    if (!ramp.hidden) stops()
    more()
  }

  const stops = () => {
    ramp.style.setProperty('--ramp', `linear-gradient(90deg, ${paint.stops.map(s => `${seen(s.color)} ${s.position * 100}%`).join(', ')})`)
    ramp.replaceChildren(...paint.stops.map((s, i) => {
      const el = h('button', { type: 'button', 'aria-label': t('색상 지점 {0}', i + 1), 'aria-pressed': String(i === stop), style: { left: s.position * 100 + '%', background: seen(s.color) } })
      el.addEventListener('pointerdown', event => {
        event.stopPropagation()
        stop = i
        el.setPointerCapture(event.pointerId)
        let moved = false
        el.onpointermove = e => { const b = ramp.getBoundingClientRect(); moved = true; paint = { ...paint, stops: paint.stops.map((q, k) => k === i ? { ...q, position: kept((e.clientX - b.left) / b.width) } : q) }; el.style.left = paint.stops[i].position * 100 + '%'; set(paint) }
        el.onpointerup = () => { el.onpointermove = el.onpointerup = null; if (moved) { const mine = paint.stops[i]; paint = { ...paint, stops: [...paint.stops].sort((a, b) => a.position - b.position) }; stop = paint.stops.indexOf(mine); done(paint) } refresh() }
      })
      el.addEventListener('keydown', event => { if (!/Delete|Backspace/.test(event.key) || paint.stops.length < 3) return; event.stopPropagation(); paint = { ...paint, stops: paint.stops.filter((_, k) => k !== i) }; stop = 0; done(paint); refresh() })
      return el
    }))
  }
  ramp.addEventListener('pointerdown', event => {
    if (event.target !== ramp) return
    const b = ramp.getBoundingClientRect(), position = kept((event.clientX - b.left) / b.width), next = paint.stops.findIndex(s => s.position > position)
    const near = paint.stops[next < 0 ? paint.stops.length - 1 : Math.max(0, next - 1)]
    const list = [...paint.stops]
    stop = next < 0 ? list.length : next
    list.splice(stop, 0, { position, color: near.color })
    paint = { ...paint, stops: list }
    done(paint)
    refresh()
  })

  const area = anchor.getBoundingClientRect(), side = document.getElementById('right').getBoundingClientRect()
  /** Beside what it belongs to, and wholly inside the window. */
  const place = () => {
    box.style.left = Math.max(8, (area.left >= side.left ? side.left : area.right + 8 + box.offsetWidth < innerWidth ? area.right + box.offsetWidth + 16 : area.left) - box.offsetWidth - 8) + 'px'
    box.style.top = Math.max(8, Math.min(area.top - 40, innerHeight - box.offsetHeight - 8)) + 'px'
  }
  const kind = async type => {
    if (type === (art?.kind ?? paint.type)) return
    const { color, opacity, visible, blendMode, stops: old, image } = paint, keep = { ...(visible === false ? { visible } : {}), ...(blendMode ? { blendMode } : {}) }
    if (type === 'MESH' || type === 'SHADER') {
      const recipe = type === 'MESH' ? firstMesh(art?.color ?? old?.[0]?.color ?? color ?? '#7B61FF') : { shader: { code: EXAMPLES[0][1], values: {} } }
      try { paint = { type: 'IMAGE', image: (await ask('make_picture', recipe)).image, scaleMode: 'CROP', opacity, ...keep } } catch (error) { say(why(error), true); return }
      edit(await recipeOf(paint.image))
    } else if (type === 'IMAGE') { if (image && !art) paint = { type, image, scaleMode: 'FILL', ...keep }; else { extra.replaceChildren(sources()); return } }
    else if (type === 'SOLID') paint = { type, color: write(parse(art?.color ?? old?.[0]?.color ?? color ?? '#888888').slice(0, 3)), ...keep }
    else { const start = art?.color ?? color ?? '#888888'; paint = { type, stops: old ?? [{ position: 0, color: write([...parse(start).slice(0, 3), opacity ?? 1]) }, { position: 1, color: write([...parse(start).slice(0, 3), 0]) }], ...(type === 'GRADIENT_LINEAR' ? { angle: 90 } : {}), ...keep } }
    if (type !== 'MESH' && type !== 'SHADER') edit(null)
    stop = 0
    done(paint)
    build()
    place()
  }
  const choose = async from => {
    const file = await from()
    if (!file) return
    try {
      const { image } = await ask('take_image', { data: await file.arrayBuffer() })
      paint = { type: 'IMAGE', image, scaleMode: art ? 'FILL' : paint.scaleMode ?? 'FILL' }
      edit(null)
      done(paint)
      build()
    } catch (error) { say(why(error), true) }
  }
  const sources = () => h('div.sources', [
    ['파일에서…', () => chooseFile('image/png,image/jpeg,image/webp,image/gif')], ['사진 검색…', choosePhoto], ['AI로 그리기…', () => makePicture(state.box?.slice(2))],
  ].map(([name, from]) => h('button', { type: 'button', onclick: () => choose(from) }, t(name))))
  const more = () => {
    extra.replaceChildren()
    if (plain) return
    if (paint.type === 'GRADIENT_LINEAR') extra.append(h('div.row', numberField({ label: t('각도'), mark: 'rotate-cw', value: angleOf(paint), suffix: '°', set: angle => { const { transform, ...rest } = paint; paint = { ...rest, angle }; done(paint) } }), iconButton('arrow-left-right', t('방향 뒤집기'), () => { paint = { ...paint, stops: paint.stops.map(s => ({ ...s, position: 1 - s.position })).reverse() }; done(paint); refresh() })))
    if (isPicture()) {
      const picture = h('div.picture')
      imageUrl(paint.image).then(url => { picture.style.backgroundImage = `url(${url})` })
      extra.append(picture, h('div.row', selectField({ label: t('채우는 방식'), value: paint.scaleMode, options: [['FILL', t('채우기')], ['FIT', t('맞추기')], ['CROP', t('자르기')], ['TILE', t('반복')]], set: scaleMode => { paint = { ...paint, scaleMode }; done(paint); refresh() } })), sources())
      if (paint.scaleMode === 'TILE') extra.append(numberField({ label: t('배율'), mark: '%', value: (paint.scale ?? 1) * 100, min: 1, suffix: '%', set: v => { paint = { ...paint, scale: v / 100 }; done(paint) } }))
      const names = { exposure: t('노출'), contrast: t('대비'), saturation: t('채도'), temperature: t('색온도'), tint: t('색조'), highlights: t('밝은 영역'), shadows: t('어두운 영역') }
      Object.entries(names).forEach(([key, name]) => {
        const input = h('input', { type: 'range', min: -100, max: 100, value: (paint.filters?.[key] ?? 0) * 100, 'aria-label': name })
        const next = () => ({ ...paint, filters: { ...paint.filters, [key]: input.value / 100 } })
        input.addEventListener('input', () => { setLive(true); set(next()) })
        input.addEventListener('change', () => { setLive(false); paint = next(); done(paint) })
        extra.append(h('label.slider', h('span', name), input))
      })
    }
    extra.append(selectField({ label: t('혼합 모드'), value: paint.blendMode ?? 'NORMAL', options: BLENDS.map(([v, n]) => [v, t(n)]), set: blendMode => { paint = { ...paint, blendMode }; done(paint) } }))
    if (paint.type === 'SOLID' && variables.length) extra.append(h('div.swatches', variables.map(v => h('button', { type: 'button', title: v.name, 'aria-label': v.name, 'aria-pressed': String(paint.variable === v.id), style: { background: seen(v.color) }, onclick: () => { paint = { ...paint, color: v.color.slice(0, 7), variable: v.id }; done(paint); refresh() } }))))
  }

  const build = () => {
    top.replaceChildren(plain ? '' : selectField({ label: t('종류'), value: art?.kind ?? paint.type, options: KINDS.map(([v, n]) => [v, t(n)]), set: kind }))
    if (globalThis.EyeDropper) top.append(iconButton('pipette', t('화면에서 색상 고르기'), async () => { try { const { sRGBHex } = await new EyeDropper().open(); hsv = toHsv(parse(fromScreen(sRGBHex))); store(true) } catch { /* closed without a color */ } }))
    art?.refresh()
    refresh()
  }
  box.append(top, ramp, square, hue, clear, h('div.row', h('label.field', h('span.mark', '#'), hex), share), extra)
  topmost().append(box)
  if (isPicture()) edit(await recipeOf(paint.image))
  if (open !== box) return
  build()
  box.showPopover()
  place()
  box.addEventListener('toggle', event => { if (event.newState === 'closed') { box.remove(); if (open === box) open = null } })
  box.addEventListener('keydown', event => { if (event.key !== 'Escape') event.stopPropagation() })
}

/** Ask for a file. Resolves to null when nothing was chosen. */
/** A chip that opens the picker for one color with its opacity. */
export function colorChip(color, label, set) {
  const chip = h('button.chip', { type: 'button', 'aria-label': label, title: label }, h('i', { style: { background: seen(color) } }))
  chip.onclick = () => pickPaint(chip, { color }, { plain: true, set: next => { chip.firstChild.style.background = seen(next.color) }, done: next => set(next.color) })
  return chip
}

export function chooseFile(accept, multiple = false) {
  return new Promise(done => {
    const input = h('input', { type: 'file', accept, multiple, hidden: true })
    const end = () => { input.remove(); done(multiple ? [...input.files] : input.files[0] ?? null) }
    input.addEventListener('change', end)
    input.addEventListener('cancel', end)
    // WebKit forgets an input outside the page while the panel is open, and the answer with it.
    topmost().append(input)
    input.click()
  })
}

export { icon }
