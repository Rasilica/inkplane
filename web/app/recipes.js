// Mesh gradients and shaders: pictures the engine draws from what is set here.
import { ask, state } from './link.js'
import { debounce, english, h, t, why } from './dom.js'
import { setLive } from './edits.js'
import { check, numberField, selectField } from './fields.js'

const known = new Map()
/** What a picture is made from, or null for one that was brought in. */
export async function recipeOf(image) {
  if (!known.has(image)) known.set(image, ask('get_recipe', { image }).catch(() => null))
  return known.get(image)
}

const ends = [0, 1], kept = v => Math.min(1, Math.max(0, v)), short = v => Math.round(v * 1e4) / 1e4

/** The colors of a mesh over a grid of another size. */
export function resample({ columns, rows, points }, across, down, mix) {
  const color = (x, y) => {
    const [u, v] = [x * (columns - 1), y * (rows - 1)], i = Math.min(columns - 2, Math.floor(u)), j = Math.min(rows - 2, Math.floor(v))
    const line = r => mix(points[r * columns + i].color, points[r * columns + i + 1].color, u - i)
    return mix(line(j), line(j + 1), v - j)
  }
  const list = Array.from({ length: across * down }, (_, i) => [i % across / (across - 1), Math.floor(i / across) / (down - 1)])
  return { columns: across, rows: down, points: list.map(([x, y]) => ({ at: [short(x), short(y)], color: color(x, y) })) }
}

const SIDES = { left: ['right', 0, -1], right: ['left', 0, 1], up: ['down', 1, -1], down: ['up', 1, 1] }

/** Where a handle leaves its point: as it was set, or the smooth curve the engine makes. Null at the border. */
export function handleOf({ columns, rows, points }, i, side) {
  const [, down, way] = SIDES[side], step = down ? columns : 1, place = down ? Math.floor(i / columns) : i % columns, count = down ? rows : columns
  if (place + way < 0 || place + way >= count) return null
  if (points[i][side]) return points[i][side]
  const before = place > 0 ? i - step : i, after = place + 1 < count ? i + step : i, by = way / ((after - before) / step * 3)
  return ends.map(k => (points[after].at[k] - points[before].at[k]) * by)
}

const drag = (el, area, move, end) => el.addEventListener('pointerdown', event => {
  event.preventDefault()
  event.stopPropagation()
  el.setPointerCapture(event.pointerId)
  let moved = false
  el.onpointermove = e => { const b = area.getBoundingClientRect(); if (!moved) setLive(true); moved = true; move([(e.clientX - b.left) / b.width, (e.clientY - b.top) / b.height], e) }
  el.onpointerup = el.onpointercancel = () => { el.onpointermove = el.onpointerup = el.onpointercancel = null; if (moved) { setLive(false); end() } }
})

function meshEditor(recipe, send, mix) {
  let mesh = recipe.mesh, at = 0
  const el = h('div.art'), box = h('div.mesh'), size = h('div.row')
  const store = finished => { send({ mesh }, finished); refresh() }
  const swap = (i, next) => { mesh = { ...mesh, points: mesh.points.map((p, k) => k === i ? { ...p, ...next } : p) } }
  const dot = i => {
    const [x, y] = mesh.points[i].at
    const button = h('button', { type: 'button', 'aria-label': t('색상 지점 {0}', i + 1), 'aria-pressed': String(i === at), style: { left: x * 100 + '%', top: y * 100 + '%', background: mesh.points[i].color } })
    button.addEventListener('pointerdown', () => { if (at !== i) { at = i; for (const [k, other] of [...box.querySelectorAll('button')].entries()) other.setAttribute('aria-pressed', String(k === i)); arms(); api.picked?.() } })
    drag(button, box, place => { swap(i, { at: place.map(short) }); Object.assign(button.style, { left: place[0] * 100 + '%', top: place[1] * 100 + '%' }); arms(); send({ mesh }, false) }, () => store(true))
    button.addEventListener('keydown', event => {
      const by = { ArrowLeft: [-1, 0], ArrowRight: [1, 0], ArrowUp: [0, -1], ArrowDown: [0, 1] }[event.key]
      if (!by) return
      event.preventDefault()
      event.stopPropagation()
      at = i
      swap(i, { at: mesh.points[i].at.map((v, k) => short(v + by[k] * (event.shiftKey ? .1 : .01))) })
      store(true)
      box.querySelectorAll('button')[i].focus()
    })
    button.addEventListener('focus', () => { if (at !== i) { at = i; refresh(); api.picked?.(); box.querySelectorAll('button')[i].focus() } })
    return button
  }
  /** Handles of the point that is chosen, with a line to each. */
  const arms = () => {
    box.querySelectorAll('i').forEach(el => el.remove())
    const [x, y] = mesh.points[at].at
    for (const side of Object.keys(SIDES)) {
      const by = handleOf(mesh, at, side)
      if (!by) continue
      const knob = h('i.knob', { title: t('곡선 손잡이. Alt를 누르고 끌면 한쪽만 움직입니다.') }), line = h('i.arm')
      const put = ([dx, dy]) => {
        const b = [box.clientWidth, box.clientHeight], [w, d] = [dx * b[0], dy * b[1]]
        Object.assign(knob.style, { left: (x + dx) * 100 + '%', top: (y + dy) * 100 + '%' })
        Object.assign(line.style, { left: x * 100 + '%', top: y * 100 + '%', width: Math.hypot(w, d) + 'px', rotate: Math.atan2(d, w) + 'rad' })
      }
      put(by)
      drag(knob, box, (place, event) => {
        const next = [short(place[0] - x), short(place[1] - y)], other = SIDES[side][0]
        swap(at, { [side]: next, ...(event.altKey || !handleOf(mesh, at, other) ? {} : { [other]: next.map(v => -v) }) })
        put(next)
        send({ mesh }, false)
      }, () => store(true))
      box.append(line, knob)
    }
  }
  const refresh = () => {
    const [w, d] = state.outlines[0]?.size ?? [1, 1]
    box.style.aspectRatio = String(Math.min(2.5, Math.max(1, w / Math.max(d, 1))))
    box.replaceChildren(...mesh.points.map((_, i) => dot(i)))
    arms()
    const grid = (columns, rows) => { mesh = resample(mesh, columns, rows, mix); at = 0; store(true); api.picked?.() }
    size.replaceChildren(
      numberField({ label: t('가로 지점 수'), mark: 'columns-3', value: mesh.columns, min: 2, max: 16, set: v => grid(Math.round(v), mesh.rows) }),
      numberField({ label: t('세로 지점 수'), mark: 'rows-3', value: mesh.rows, min: 2, max: 16, set: v => grid(mesh.columns, Math.round(v)) }),
      h('button', { type: 'button', onclick: () => grid(mesh.columns, mesh.rows) }, t('펴기')))
  }
  el.append(box, size)
  const api = {
    el, kind: 'MESH',
    get color() { return mesh.points[at].color },
    setColor(color, finished) { swap(at, { color }); box.querySelectorAll('button')[at].style.background = color; send({ mesh }, finished) },
    shown(url) { box.style.backgroundImage = `url(${url})` },
    refresh, failed() {},
  }
  return api
}

const HEAD = 'uniform float2 size;\nuniform half4 colorA = half4(0.48, 0.38, 1, 1);\nuniform half4 colorB = half4(1, 0.86, 0.9, 1);\n'
const NOISE = `
float spot(float2 cell) {
  return fract(sin(cell.x * 91.7 + cell.y * 273.3) * 4371.5);
}

float noise(float2 p) {
  float2 cell = floor(p), f = smoothstep(0, 1, fract(p));
  float top = mix(spot(cell), spot(cell + float2(1, 0)), f.x);
  float bottom = mix(spot(cell + float2(0, 1)), spot(cell + 1.0), f.x);
  return mix(top, bottom, f.y);
}
`
export const EXAMPLES = [
  ['줄무늬', `${HEAD}uniform float width = 24;
uniform float angle = 45;

half4 main(float2 p) {
  float a = radians(angle);
  float across = dot(p - size / 2, float2(cos(a), sin(a)));
  float edge = abs(fract(across / (width * 2)) - 0.5) * width * 2;
  return mix(colorA, colorB, clamp(edge - width / 2 + 0.5, 0, 1));
}
`],
  ['점무늬', `${HEAD}uniform float gap = 24;
uniform float radius = 6;

half4 main(float2 p) {
  float2 cell = mod(p, gap) - gap / 2;
  return mix(colorA, colorB, clamp(length(cell) - radius + 0.5, 0, 1));
}
`],
  ['구름', `${HEAD}uniform float scale = 80;
${NOISE}
half4 main(float2 p) {
  float sum = 0, part = 0.5;
  float2 q = p / scale;
  for (int i = 0; i < 5; i++) {
    sum += noise(q) * part;
    q = q * 2 + 17.0;
    part *= 0.5;
  }
  return mix(colorA, colorB, smoothstep(0.25, 0.75, sum));
}
`],
  ['물결', `${HEAD}uniform float bend = 0.6;
uniform float count = 3;

half4 main(float2 p) {
  float2 q = p / size * count;
  for (int i = 1; i < 5; i++) {
    float n = float(i);
    q += bend / n * float2(sin(n * q.y * 2 + n), cos(n * q.x * 2 - n));
  }
  return mix(colorA, colorB, 0.5 + 0.5 * sin(q.x + q.y));
}
`],
]

function shaderEditor(recipe, send) {
  let { code, values } = recipe.shader, uniforms = recipe.uniforms ?? [], chosen = null, tries = 0
  const input = h('textarea.code', { value: code, rows: 11, spellcheck: false, wrap: 'off', 'aria-label': t('셰이더 코드') })
  const wrong = h('p.hint.warn', { role: 'status', hidden: true }), fields = h('div.uniforms'), example = h('div.row')
  const store = finished => send({ shader: { code, values } }, finished)
  const put = (name, value, finished) => { values = { ...values, [name]: value }; uniforms = uniforms.map(u => u.name === name ? { ...u, value } : u); store(finished) }
  const field = u => {
    const label = h('span', { title: u.name }, u.name), mark = '#'
    if (u.type === 'BOOLEAN') return check(u.name, u.value, value => put(u.name, value, true))
    if (u.type === 'COLOR') return h('label.uniform', label, h('button.chip', { type: 'button', 'aria-label': u.name, 'aria-pressed': String(chosen === u.name), onclick: () => { chosen = u.name; refresh(); api.picked?.() } }, h('i', { style: { background: u.value } })))
    const list = [u.value].flat(), one = (value, i) => numberField({ label: u.count > 1 ? u.name + ' ' + (i + 1) : u.name, mark, value, step: u.type === 'INTEGER' ? 1 : Math.abs(value) < 2 ? .01 : 1, set: v => next(i, v, true), live: () => ({ set: v => next(i, v, false), end: () => store(true) }) })
    const next = (i, v, finished) => { list[i] = v; put(u.name, u.count > 1 ? [...list] : v, finished) }
    return h('div.uniform', label, list.map(one))
  }
  const refresh = () => {
    if (!uniforms.some(u => u.name === chosen && u.type === 'COLOR')) chosen = uniforms.find(u => u.type === 'COLOR')?.name ?? null
    fields.replaceChildren(...uniforms.map(field))
    example.replaceChildren(selectField({ label: t('예제'), value: '', options: [['', t('예제 불러오기…')], ...EXAMPLES.map(([name], i) => [i, t(name)])], set: i => { if (i === '') return; input.value = EXAMPLES[i][1]; values = {}; apply() } }))
  }
  // The code is tried by itself first: what can be set depends on it.
  const apply = async () => {
    const mine = ++tries, next = input.value
    try {
      const { image } = await ask('make_picture', { shader: { code: next, values }, draft: true }), read = await ask('get_recipe', { image })
      if (mine !== tries) return
      code = next
      ;({ values } = read.shader)
      ;({ uniforms } = read)
      wrong.hidden = true
      store(true)
      refresh()
      api.picked?.()
    } catch (error) { if (mine === tries) api.failed(error) }
  }
  const later = debounce(apply, 500)
  input.addEventListener('input', () => { tries++; later() })
  input.addEventListener('keydown', event => {
    event.stopPropagation()
    if (event.key !== 'Tab' || event.shiftKey) return
    event.preventDefault()
    input.setRangeText('  ', input.selectionStart, input.selectionEnd, 'end')
    input.dispatchEvent(new Event('input'))
  })
  const api = {
    el: h('div.art', example, input, wrong, fields), kind: 'SHADER',
    get color() { return chosen && uniforms.find(u => u.name === chosen).value },
    setColor(color, finished) { put(chosen, color, finished); refresh() },
    shown() {}, refresh,
    failed(error) { wrong.textContent = english ? error.message : why(error); wrong.hidden = false },
  }
  return api
}

/**
 * An editor for a recipe. `changed(image, finished)` gets each new picture; while someone drags,
 * those that come too fast are left out.
 */
export function editRecipe(recipe, mix, changed) {
  let next = null, busy = false
  const send = async (made, finished) => {
    next = { made, finished: finished || !!next?.finished }
    if (busy) return
    busy = true
    while (next) {
      const now = next, [width, height] = state.outlines[0]?.size ?? []
      next = null
      try {
        const { image } = await ask('make_picture', { ...now.made, ...(width > 0 && height > 0 ? { width, height } : {}), draft: !now.finished })
        changed(image, now.finished)
      } catch (error) { editor.failed(error) }
    }
    busy = false
  }
  const editor = recipe.mesh ? meshEditor(recipe, send, mix) : shaderEditor(recipe, send)
  return editor
}
