// The window that plays a prototype. The engine decides what happens and draws every screen;
// here the pictures are stacked and moved.
import { ask, state } from './link.js'
import { seen } from './color.js'
import { attempt, h, icon, iconButton, say, t } from './dom.js'
import { playControls } from './playing.js'

// Control points of the curves behind the names.
const CURVES = { OUT_CUBIC: [0, 0, .58, 1], IN_CUBIC: [.42, 0, 1, 1], INOUT_CUBIC: [.42, 0, .58, 1], LINEAR: [0, 0, 1, 1], IN_BACK_CUBIC: [.3, -.05, .7, -.5], OUT_BACK_CUBIC: [.45, 1.45, .8, 1], INOUT_BACK_CUBIC: [.7, -.4, .4, 1.4], GENTLE_SPRING: [.34, 1.3, .64, 1] }

/** Where a curve through (0,0) and (1,1) is at `t`. */
export function ease(name, t) {
  const [a, b, c, d] = CURVES[name] ?? CURVES.OUT_CUBIC, at = (p, q, s) => 3 * (1 - s) ** 2 * s * p + 3 * (1 - s) * s * s * q + s ** 3
  let low = 0, high = 1
  for (let i = 0; i < 24; i++) { const middle = (low + high) / 2; if (at(a, c, middle) < t) low = middle; else high = middle }
  return at(b, d, low)
}

let open = null

export const togglePlayer = () => open ? open.close() : openPlayer()

/** Play the prototype from a frame, or with `slides` the frames of the page one after the other. */
export async function openPlayer(id, { slides = false } = {}) {
  const first = await attempt(() => ask('play', { ...(id ? { id } : {}), ...(slides ? { slides } : {}) }))
  if (!first) return
  const stage = h('div.stage'), name = h('span'), back = iconButton('arrow-left', t('이전 화면'), () => goBack())
  const sizes = h('select', { 'aria-label': t('크기') }, h('option', { value: 'fit' }, t('화면에 맞춤')), h('option', { value: '1' }, '100%'))
  const forward = iconButton('arrow-right', t('다음 슬라이드'), () => step('play_next'), { hidden: !slides }), notes = slides ? speaker() : null
  const moves = iconButton('pause', t('애니메이션 멈추기'), () => hold(heldAt === null), { hidden: true })
  const box = h('dialog.player', { tabIndex: -1, 'aria-label': slides ? t('슬라이드쇼') : t('프로토타입 재생') }, h('header', back, forward, iconButton('rotate-ccw', t('처음부터'), () => restart()), name,
    slides && iconButton('notebook-pen', t('발표자 노트'), () => toggleNotes()), moves, slides && iconButton('maximize', t('전체 화면'), () => full()), !slides && sizes, iconButton('x', t('닫기'), () => box.close())), h('div.show', stage, notes?.el))
  const controls = playControls({ box, stage, send: (...args) => step(...args), leave: back => [...box.querySelectorAll('header :is(button,select):not([disabled],[hidden])')].at(back ? -1 : 0).focus() })
  const quiet = matchMedia('(prefers-reduced-motion: reduce)').matches
  let now = first, scale = 1, timer, busy = Promise.resolve(), screen = null
  // When each shown frame that moves began to, by its place among the layers.
  let began = new Map(), fresh = new Set(), heldAt = null, turn = 0
  open = box

  /** One thing after the other: two screens drawn at once would both stay. */
  const queue = work => busy = busy.then(() => box.open ? work() : null).catch(error => { console.warn(error); say(t(error.message), true) })
  const restart = () => queue(async () => { now = await ask('play', { id: first.screen.id, slides }); began = new Map(); await show(null) })
  const goBack = () => step(slides ? 'play_previous' : 'play_back')
  const toggleNotes = () => { notes.el.hidden ^= 1; resized() }
  const full = () => attempt(() => document.fullscreenElement ? document.exitFullscreen() : box.requestFullscreen())

  const fitScale = () => {
    const { width, height } = now.screen, room = [stage.clientWidth - 32, stage.clientHeight - 32]
    if (slides) return Math.min(room[0] / width, room[1] / height)
    // A tall screen fills the width and scrolls, as it would on a phone.
    return sizes.value === '1' ? 1 : Math.min(1, room[0] / width, height / width > 2.6 ? 1 : room[1] / height)
  }

  async function picture(layer, t = 1, canvas = h('canvas.layer')) {
    const zoom = scale * devicePixelRatio, { width, height, pixels } = await ask('play_picture', { layer, zoom, t, seconds: since(layer) })
    if (canvas.width !== width || canvas.height !== height) Object.assign(canvas, { width, height })
    return put(canvas, pixels)
  }
  function put(canvas, pixels) {
    // The pixels are premultiplied; a screen is nearly always opaque, so undo it only where needed.
    const data = new Uint8ClampedArray(pixels)
    for (let i = 3; i < data.length; i += 4) if (data[i] && data[i] < 255) { const by = 255 / data[i]; data[i - 3] *= by; data[i - 2] *= by; data[i - 1] *= by }
    const colorSpace = state.wide ? 'display-p3' : 'srgb'
    canvas.getContext('2d', { colorSpace }).putImageData(new ImageData(data, canvas.width, canvas.height, { colorSpace }), 0, 0)
    return canvas
  }

  // ── Frames that move ───────────────────────────────────────────────────

  const frameAt = layer => layer ? now.overlays[layer - 1].id : now.screen.id
  /** Seconds since a frame began to move, or -1 while it is shown as it was drawn. */
  const since = layer => { const id = frameAt(layer), at = began.get(id) ?? null; return at === null ? -1 : fresh.has(id) ? 0 : ((heldAt ?? performance.now()) - at) / 1000 }
  /** Follow the frames that are shown now. One that was shown already goes on. */
  function follow(change) {
    const at = heldAt ?? performance.now(), old = change?.what === 'SCREEN' ? new Map() : began
    fresh = new Set(now.motions.map(m => frameAt(m.layer)).filter(id => !old.has(id)))
    // With less motion asked for, everything stands as drawn until it is started.
    began = new Map(now.motions.map(m => { const id = frameAt(m.layer); return [id, old.has(id) ? old.get(id) : quiet ? null : at] }))
    if (now.motions.length && !old.size) heldAt = quiet || !now.motions.some(m => m.autoplay) ? at : null
    showHeld()
  }
  /** What came in begins to move when it has arrived. */
  function arrived() {
    if (heldAt === null) for (const id of fresh) began.set(id, performance.now())
    fresh = new Set()
    run()
  }
  function showHeld() {
    moves.hidden = !now.motions.length
    const name = heldAt === null ? t('애니메이션 멈추기') : t('애니메이션 재생')
    moves.replaceChildren(icon(heldAt === null ? 'pause' : 'play'))
    moves.title = name
    moves.setAttribute('aria-label', name)
  }
  function hold(isHeld) {
    const at = performance.now(), away = at - (heldAt ?? at)
    began = new Map([...began].map(([id, from]) => [id, (from ?? heldAt ?? at) + away]))
    heldAt = isHeld ? at : null
    showHeld()
    run()
  }
  /** Keep drawing what moves, one picture after the other, until it ends. */
  function run() {
    const mine = ++turn, next = () => requestAnimationFrame(() => queue(async () => {
      if (mine !== turn || heldAt !== null) return
      const moving = now.motions.filter(m => m.loop || !done.has(m.layer))
      for (const { layer, duration } of moving) {
        if (since(layer) >= duration) done.add(layer)
        await picture(layer, 1, screen.querySelectorAll('canvas.layer')[layer])
      }
      if (moving.length) next()
    })), done = new Set()
    if (now.motions.length && heldAt === null) next()
  }

  const styled = (el, { x = 0, y = 0, width, height }) => Object.assign(el.style, { left: x * scale + 'px', top: y * scale + 'px', width: width * scale + 'px', height: height * scale + 'px' })

  async function show(change) {
    clearTimeout(timer)
    turn++
    follow(change)
    const { deck } = now
    name.textContent = deck ? `${deck.index + 1} / ${deck.count}` : now.screen.name
    back.disabled = deck ? !deck.index && !deck.step : !now.canBack
    // A button that was just turned off would take the keys with it.
    if (!box.contains(document.activeElement) || document.activeElement.disabled) box.focus()
    notes?.show(deck)
    scale = fitScale()
    screen?.querySelector('.marks')?.remove()
    const old = screen, next = h('div.screen', { style: { width: now.screen.width * scale + 'px', height: now.screen.height * scale + 'px' } })
    const time = quiet || !change || change.transition === 'INSTANT_TRANSITION' ? 0 : change.duration * 1000
    const smart = change?.smart && time > 0
    const at = change?.what === 'STATE' ? change.layer : 0
    next.append(styledCanvas(await picture(0, smart && at === 0 ? 0 : 1), now.screen))
    for (const [i, overlay] of now.overlays.entries()) {
      if (overlay.dim) next.append(h('div.dim', { style: { background: seen(overlay.dim) } }))
      next.append(styledCanvas(await picture(i + 1, smart && at === i + 1 ? 0 : 1), overlay))
    }
    const kept = old?.scrollTop ?? 0
    screen = next
    if (time && !smart && old) await move(old, next, change, time)
    else { old?.remove(); stage.append(next) }
    if (change && change.what !== 'SCREEN') stage.scrollTop = kept
    controls.draw(now.controls, screen, scale)
    if (smart) await animate(next.querySelectorAll('canvas.layer')[at], at, change, time)
    if (change?.to) stage.scrollTo({ top: change.to[1] * scale, left: change.to[0] * scale, behavior: quiet ? 'auto' : 'smooth' })
    if (now.delay !== null && now.delay !== undefined) timer = setTimeout(() => step('play_delay'), now.delay * 1000)
    arrived()
  }
  const styledCanvas = (canvas, place) => { styled(canvas, place); return canvas }

  async function animate(canvas, layer, change, time) {
    const start = performance.now()
    for (;;) {
      const passed = Math.min(1, (performance.now() - start) / time), drawn = await picture(layer, passed === 1 ? 1 : ease(change.easing, passed))
      if (!canvas.isConnected) return
      drawn.style.cssText = canvas.style.cssText
      canvas.replaceWith(drawn)
      canvas = drawn
      if (passed === 1) return
      await new Promise(requestAnimationFrame)
    }
  }

  /** Move the old and new pictures as the transition says. */
  async function move(old, next, { what, transition, easing, back: isBack }, time) {
    const side = transition.match(/LEFT|RIGHT|TOP|BOTTOM/)?.[0], options = { duration: time, easing: `cubic-bezier(${(CURVES[easing] ?? CURVES.OUT_CUBIC).join()})`, fill: 'both' }
    const far = { LEFT: 'translateX(-100%)', RIGHT: 'translateX(100%)', TOP: 'translateY(-100%)', BOTTOM: 'translateY(100%)' }, away = { LEFT: 'RIGHT', RIGHT: 'LEFT', TOP: 'BOTTOM', BOTTOM: 'TOP' }
    const isOverlay = what === 'OVERLAY' || what === 'CLOSE'
    const holder = h('div.screen', { style: { width: next.style.width, height: next.style.height, overflow: 'hidden' } })
    old.replaceWith(holder)
    const first = isBack || what === 'CLOSE' ? next : old, second = first === old ? next : old
    holder.append(first, second)
    const run = []
    // An overlay moves by itself; what is behind it stays.
    const target = isOverlay ? second.lastElementChild : second
    const others = isOverlay ? [...second.children].slice(0, -1) : []
    if (isOverlay) { others[0].style.visibility = 'hidden'; if (others.at(-1)?.className === 'dim') run.push(others.at(-1).animate([{ opacity: 0 }, { opacity: 1 }], { ...options, direction: what === 'CLOSE' ? 'reverse' : 'normal' })) }
    const leaving = second === old, direction = leaving ? 'reverse' : 'normal'
    if (!side) run.push(target.animate([{ opacity: 0 }, { opacity: 1 }], { ...options, direction }))
    else if (/OUT/.test(transition) && !isOverlay && !isBack) { holder.append(old); run.push(old.animate([{ transform: 'none' }, { transform: far[side] }], options)) }
    else {
      run.push(target.animate([{ transform: far[side] }, { transform: 'none' }], { ...options, direction }))
      if (/PUSH/.test(transition) && !isOverlay) run.push(first.animate([{ transform: 'none' }, { transform: far[away[side]] }], { ...options, direction }))
      if (/SLIDE/.test(transition) && !isOverlay) run.push(first.animate([{ transform: 'none', opacity: 1 }, { transform: far[away[side]].replace('100', '25'), opacity: .6 }], { ...options, direction }))
    }
    await Promise.allSettled(run.map(a => a.finished))
    run.forEach(a => a.cancel())
    for (const el of others) el.style.visibility = ''
    if (holder.isConnected) holder.replaceWith(next)
  }

  /** Ask the engine and show what came of it. The question may be a function that gives it, or nothing, in its turn. */
  const step = (command, args, after) => queue(async () => {
    if (typeof command === 'function') [command, args] = command() ?? []
    if (!command) return
    now = await ask(command, args)
    await shown(now.change)
    after?.(now)
  })
  async function shown(change) {
    if (change?.what === 'URL') { if (/^(https?:|mailto:|tel:)/i.test(change.url)) window.open(change.url, '_blank', 'noopener'); else say(t('열 수 없는 주소입니다.'), true); return }
    if (change?.what === 'END') { say(t('마지막 슬라이드입니다.')); return }
    if (change || now.scrolled) await show(change); else controls.draw(now.controls, screen, scale)
  }

  const place = event => { const r = (screen ?? stage).getBoundingClientRect(); return [(event.clientX - r.left) / scale, (event.clientY - r.top) / scale] }
  let last = null
  stage.addEventListener('pointermove', event => { const at = place(event), waits = last; last = at; if (!waits) requestAnimationFrame(() => { const at = last; last = null; step('play_pointer', { kind: 'MOVE', at }) }) })
  stage.addEventListener('pointerleave', () => step('play_pointer', { kind: 'LEAVE', at: [-1, -1] }))
  stage.addEventListener('pointerdown', event => { if (event.button) return; stage.setPointerCapture(event.pointerId); step('play_pointer', { kind: 'DOWN', at: place(event) }) })
  stage.addEventListener('pointerup', event => { if (!event.button) step('play_pointer', { kind: 'UP', at: place(event) }) })
  let turned = null
  stage.addEventListener('wheel', event => {
    if (event.ctrlKey) return
    const waits = turned, { deltaX, deltaY } = event
    turned = { at: place(event), by: [(waits?.by[0] ?? 0) + deltaX / scale, (waits?.by[1] ?? 0) + deltaY / scale] }
    if (!waits) requestAnimationFrame(() => { const by = turned; turned = null; step('play_scroll', by) })
  }, { passive: true })
  box.addEventListener('keydown', event => {
    event.stopPropagation()
    if (event.metaKey || event.ctrlKey || event.altKey) return
    const { key } = event
    if (!controls.key(event, () => plain(key)) && plain(key, event.target.closest('button'))) event.preventDefault()
  })
  box.addEventListener('cancel', event => { if (controls.isBusy()) event.preventDefault() })
  /** What a key does that no control took. Returns whether the browser has to leave it alone. */
  function plain(key, button) {
    const letter = key.toLowerCase(), isNext = slides && (['ArrowRight', 'ArrowDown', 'PageDown'].includes(key) || !button && [' ', 'Enter'].includes(key))
    const isBack = slides && ['ArrowUp', 'PageUp'].includes(key)
    if (isNext) step('play_next')
    if (isBack || key === 'ArrowLeft' || key === 'Backspace') goBack()
    if (slides && letter === 'n') toggleNotes()
    if (slides && letter === 'f') full()
    if (letter === 'r') restart()
    const isHeld = !slides && key === ' ' && !button && now.motions.length > 0
    if (isHeld) hold(heldAt === null)
    return isNext || isBack || isHeld
  }
  const resized = () => queue(() => show(null))
  sizes.onchange = resized
  addEventListener('resize', resized)
  box.addEventListener('close', () => { removeEventListener('resize', resized); clearTimeout(timer); turn++; notes?.stop(); controls.stop(); box.remove(); open = null; ask('play_stop').catch(() => {}) })
  document.body.append(box)
  box.showModal()
  box.focus()
  await resized()
}

/** What only the speaker needs: the notes, the slide that comes next and the time since the start. */
function speaker() {
  const text = h('p.notes'), next = h('div.next'), clock = h('time'), start = Date.now()
  const tick = () => { const s = Math.floor((Date.now() - start) / 1000); clock.textContent = `${Math.floor(s / 60)}:${String(s % 60).padStart(2, '0')}` }
  const el = h('aside', { hidden: true, 'aria-label': t('발표자 노트') }, h('header', h('b', t('지난 시간')), clock), text, h('b', t('다음 슬라이드')), next), timer = setInterval(tick, 1000)
  let shown = null
  tick()
  return {
    el,
    stop: () => clearInterval(timer),
    show(deck) {
      text.textContent = deck.notes || t('이 슬라이드에는 노트가 없습니다.')
      if (el.hidden || shown === deck.index) return
      shown = deck.index
      if (!deck.next) { next.replaceChildren(t('마지막 슬라이드입니다.')); return }
      ask('export', { args: { id: deck.next, format: 'PNG', maxSize: 560, cropped: true } }).then(data => {
        const src = URL.createObjectURL(new Blob([data], { type: 'image/png' }))
        if (shown === deck.index) next.replaceChildren(h('img', { src, alt: '', onload: () => URL.revokeObjectURL(src) }))
      }).catch(() => next.replaceChildren())
    },
  }
}
