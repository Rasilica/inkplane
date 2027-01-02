// Pages and the tree of layers. Only the rows in sight exist.
import { ask, onState, state } from './link.js'
import { $, attempt, debounce, h, icon, iconButton, menu, t } from './dom.js'
import { change, run } from './edits.js'
import { queue } from './pointer.js'
import { marks, redraw } from './overlay.js'
import { fit } from './view.js'

const ROW = 28
const ICONS = { FRAME: 'frame', GROUP: 'group', SECTION: 'layout-panel-left', COMPONENT: 'component', COMPONENT_SET: 'shapes', INSTANCE: 'diamond', RECTANGLE: 'square', ELLIPSE: 'circle', POLYGON: 'triangle', STAR: 'star', LINE: 'minus', VECTOR: 'spline', BOOLEAN_OPERATION: 'combine', TEXT: 'type', SLICE: 'slice' }
const BOARD = { STICKY: 'sticky-note', SHAPE: 'shapes', TOPIC: 'network', CONNECTOR: 'workflow' }
const FLOWS = { HORIZONTAL: 'columns-3', VERTICAL: 'rows-3', GRID: 'grid-2x2' }

let list, total = 0, anchor = null, turn = 0, drop = null

export function startLayers(contextItems) {
  list = $('layers')
  const spacer = h('div.spacer'), rows = h('div.rows', { role: 'tree', 'aria-label': t('레이어'), 'aria-multiselectable': 'true' })
  list.append(spacer, rows)
  list.addEventListener('scroll', () => attempt(draw))
  new ResizeObserver(() => attempt(draw)).observe(list)
  const later = debounce(() => attempt(draw), 40)
  onState(async (now, before) => {
    const picked = now.selection.join() !== before.selection.join()
    if (now.page !== before.page || now.version !== before.version) pagesLater()
    if (picked && now.selection.length === 1 && !list.contains(document.activeElement)) { const { row } = await ask('reveal', { id: now.selection[0] }).catch(() => ({})); if (row !== undefined && row !== null) reveal(row) }
    later()
  })

  async function draw() {
    const mine = ++turn, start = Math.max(0, Math.floor(list.scrollTop / ROW) - 4), count = Math.ceil(list.clientHeight / ROW) + 8
    const found = await ask('rows', { start, count })
    if (mine !== turn) return
    total = found.total
    spacer.style.height = total * ROW + 'px'
    rows.style.transform = `translateY(${start * ROW}px)`
    const focus = rows.contains(document.activeElement) ? document.activeElement.dataset.id : null
    if (rows.querySelector('input')) return
    rows.replaceChildren(...found.rows.map((row, i) => item(row, start + i)))
    if (focus) rows.querySelector(`[data-id="${CSS.escape(focus)}"]`)?.focus({ preventScroll: true })
    $('noLayers').hidden = total > 0
  }

  function item(row, index) {
    const el = h('div.layer', { role: 'treeitem', tabIndex: row.selected ? 0 : -1, 'aria-selected': String(!!row.selected), 'aria-level': row.depth + 1, 'data-id': row.id, draggable: !row.inside, style: { paddingLeft: 6 + row.depth * 14 + 'px' } },
      row.parent ? h('button.fold', { type: 'button', tabIndex: -1, 'aria-label': row.open ? t('접기') : t('펼치기'), onclick: event => { event.stopPropagation(); fold(row, !row.open, event.altKey) } }, icon(row.open ? 'chevron-down' : 'chevron-right', 12)) : h('i'),
      icon(row.mask ? 'scan' : row.webPage ? 'globe' : BOARD[row.board] ?? (/COMPONENT|INSTANCE/.test(row.type) ? null : FLOWS[row.flow]) ?? ICONS[row.type] ?? 'square', 13), h('span', row.name),
      h('b', iconButton(row.locked ? 'lock' : 'lock-open', row.locked ? t('잠금 해제') : t('잠그기'), event => { event.stopPropagation(); change({ locked: !row.locked }, [row.id]) }, { tabIndex: -1, 'aria-pressed': String(!!row.locked) }), iconButton(row.hidden ? 'eye-off' : 'eye', row.hidden ? t('표시') : t('숨기기'), event => { event.stopPropagation(); change({ visible: !!row.hidden }, [row.id]) }, { tabIndex: -1, 'aria-pressed': String(!!row.hidden) })))
    if (row.webPage) el.setAttribute('aria-description', t('웹 페이지'))
    if (row.parent) el.setAttribute('aria-expanded', String(!!row.open))
    el.classList.toggle('muted', !!row.hidden)
    el.classList.toggle('part', /COMPONENT|INSTANCE/.test(row.type) || !!row.inside)
    el.onclick = event => select(row, index, event)
    el.ondblclick = event => { if (event.target.closest('button')) return; if (event.target.closest('span')) rename(el, row); else goto(row.id) }
    el.oncontextmenu = event => { event.preventDefault(); queue(async () => { if (!state.selection.includes(row.id)) await ask('set_selection', { ids: [row.id] }); menu([event.clientX, event.clientY], contextItems()) }) }
    el.onmouseenter = async () => { marks.hover = (await ask('boxes', { ids: [row.id] }).catch(() => []))[0] ?? null; redraw() }
    el.onmouseleave = () => { marks.hover = null; redraw() }
    el.ondragstart = event => { if (!state.selection.includes(row.id)) ask('set_selection', { ids: [row.id] }); event.dataTransfer.setData('text/x-layer', row.id); event.dataTransfer.effectAllowed = 'move' }
    el.ondragover = event => over(event, el, row)
    el.ondragleave = () => el.removeAttribute('data-drop')
    el.ondrop = event => dropped(event, el, row)
    return el
  }

  async function select(row, index, event) {
    if (event.shiftKey && anchor !== null) {
      const from = Math.min(anchor, index), { rows: between } = await ask('rows', { start: from, count: Math.abs(anchor - index) + 1 })
      queue(() => ask('set_selection', { ids: between.map(r => r.id) }))
      return
    }
    anchor = index
    const more = event.metaKey || event.ctrlKey
    queue(() => ask('set_selection', { ids: more ? state.selection.includes(row.id) ? state.selection.filter(id => id !== row.id) : [...state.selection, row.id] : [row.id] }))
  }

  const fold = (row, open, all) => attempt(async () => { await ask('fold', { id: row.id, open, all }); await draw() })

  function rename(el, row) {
    const span = el.querySelector('span'), input = h('input', { value: row.name, 'aria-label': t('레이어 이름') })
    span.replaceWith(input)
    el.draggable = false
    input.select()
    let done = false
    const finish = keep => { if (done) return; done = true; const name = input.value.trim(); input.remove(); if (keep && name && name !== row.name) change({ name }, [row.id]); attempt(draw) }
    input.onkeydown = event => { event.stopPropagation(); if (event.key === 'Enter' && !event.isComposing) finish(true); if (event.key === 'Escape') finish(false) }
    input.onblur = () => finish(true)
  }

  // ── Dragging rows ──────────────────────────────────────────────────────

  function over(event, el, row) {
    if (!event.dataTransfer.types.includes('text/x-layer') || row.inside) return
    event.preventDefault()
    const at = (event.offsetY + (event.target === el ? 0 : event.target.offsetTop)) / ROW, box = el.getBoundingClientRect(), y = (event.clientY - box.top) / box.height
    const holds = /^(FRAME|GROUP|SECTION|COMPONENT)$/.test(row.type)
    drop = holds && y > .25 && y < .75 ? 'in' : y < .5 ? 'above' : 'below'
    el.dataset.drop = drop
    return at
  }

  function dropped(event, el, row) {
    el.removeAttribute('data-drop')
    if (!event.dataTransfer.types.includes('text/x-layer') || !drop) return
    event.preventDefault()
    const where = drop
    queue(async () => {
      const ids = [...state.selection]
      if (ids.includes(row.id)) return
      if (where === 'in' || (where === 'below' && row.open)) { await ask('place_nodes', { ids, parent: row.id }); await ask('fold', { id: row.id, open: true }); await draw(); return }
      // The list shows the front first, so above a row means in front of it.
      const { parent } = await ask('get_node', { id: row.id }), above = await ask('siblings', { id: row.id })
      await ask('place_nodes', { ids, parent, ...(where === 'below' ? { under: row.id } : above.front ? { under: above.front } : {}) })
    })
  }

  rows.addEventListener('keydown', event => {
    const el = event.target.closest('.layer')
    if (!el || event.target.tagName === 'INPUT') return
    const all = [...rows.children], at = all.indexOf(el), step = { ArrowDown: 1, ArrowUp: -1 }[event.key]
    if (step) {
      event.preventDefault(); event.stopPropagation()
      const next = all[at + step]
      if (next) { queue(() => ask('set_selection', { ids: event.shiftKey ? [...new Set([...state.selection, next.dataset.id])] : [next.dataset.id] })); next.focus({ preventScroll: true }); const y = list.scrollTop, top = Math.round(next.getBoundingClientRect().top - list.getBoundingClientRect().top) + y; if (top < y) list.scrollTop = top; else if (top + ROW > y + list.clientHeight) list.scrollTop = top + ROW - list.clientHeight }
    } else if (event.key === 'ArrowRight' || event.key === 'ArrowLeft') { event.preventDefault(); event.stopPropagation(); fold({ id: el.dataset.id }, event.key === 'ArrowRight', event.altKey) }
    else if (event.key === 'F2') { event.preventDefault(); event.stopPropagation(); rename(el, { id: el.dataset.id, name: el.querySelector('span').textContent }) }
  })

  renameSelected = async () => {
    const id = state.selection[0]
    if (!id) return
    const { row } = await ask('reveal', { id })
    reveal(row)
    await draw()
    const el = rows.querySelector(`[data-id="${CSS.escape(id)}"]`)
    if (el) rename(el, { id, name: el.querySelector('span').textContent })
  }
  collapseAll = async () => { await ask('fold', { open: false }); await draw() }
  attempt(draw)
  pagesLater()
}

export let renameSelected = () => {}, collapseAll = () => {}

function reveal(row) {
  const top = row * ROW, y = list.scrollTop
  if (top < y || top + ROW > y + list.clientHeight) list.scrollTop = Math.max(0, top - list.clientHeight / 2)
}

export async function goto(id) {
  await ask('set_selection', { ids: [id] })
  if (state.box) fit(state.box, 100)
}

// ── Pages ────────────────────────────────────────────────────────────────

const pagesLater = debounce(() => attempt(drawPages), 60)

async function drawPages() {
  const { pages } = await ask('get_document'), box = $('pages')
  if (box.querySelector('input')) return
  box.replaceChildren(...pages.map((page, index) => {
    const el = h('button', { type: 'button', 'aria-current': page.id === state.page ? 'page' : undefined, draggable: true, onclick: () => showPage(page.id) }, h('span', page.name), h('small', page.layerCount ? page.layerCount.toLocaleString() : ''))
    el.ondblclick = () => { const input = h('input', { value: page.name, 'aria-label': t('페이지 이름') }); el.replaceWith(input); input.select(); input.onkeydown = event => { event.stopPropagation(); if (event.key === 'Escape') input.value = page.name; if ((event.key === 'Enter' || event.key === 'Escape') && !event.isComposing) input.blur() }; input.onblur = () => { const name = input.value.trim(); input.remove(); if (name && name !== page.name) change({ name }, [page.id]); pagesLater() } }
    el.oncontextmenu = event => { event.preventDefault(); menu([event.clientX, event.clientY], [[t('페이지 복제'), () => queue(async () => { const { ids } = await ask('duplicate_node', { id: page.id }); await ask('set_page', { id: ids[0] }) })], [t('지우기'), () => run('delete_node', { id: page.id }), '', pages.length < 2]]) }
    el.ondragstart = event => event.dataTransfer.setData('text/x-page', page.id)
    el.ondragover = event => { if (event.dataTransfer.types.includes('text/x-page')) event.preventDefault() }
    el.ondrop = event => { const id = event.dataTransfer.getData('text/x-page'); if (id && id !== page.id) run('move_node', { id, index }) }
    return el
  }))
}

const seen = new Map()
/** Show a page where it was last looked at. */
export function showPage(id) {
  return queue(async () => {
    const { view, setView } = await import('./view.js')
    seen.set(state.page, [view.x, view.y, view.zoom])
    await ask('set_page', { id })
    const was = seen.get(id)
    if (was) setView({ x: was[0], y: was[1], zoom: was[2] }); else await fitPage()
  })
}

export async function fitPage() {
  const boxes = (await ask('page_box'))?.box
  if (boxes) fit(boxes, 72) // clear of the tools at the bottom
}

export async function nextPage(step) {
  const { pages } = await ask('get_document'), at = pages.findIndex(p => p.id === state.page)
  const next = pages[at + step]
  if (next) showPage(next.id)
}

export const addPage = async () => {
  const { pages } = await ask('get_document')
  queue(async () => { const { id } = await ask('create_page', { name: t('페이지 {0}', pages.length + 1) }); await ask('set_page', { id }) })
}
