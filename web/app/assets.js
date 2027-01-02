// The assets tab on the left: components of the document, icons, and ready-made parts.
import { ask, onState, state } from './link.js'
import { $, attempt, debounce, h, iconButton, say, t } from './dom.js'
import { queue } from './pointer.js'
import { toPage, view } from './view.js'
import { goTo } from './parts.js'
import { drop } from './clipboard.js'
import { keepColors, LOOKS, place, shelf } from './shelf.js'
import { librarySections, startLibraries } from './libraries.js'

let shown = false, dragged = null, look = 0
// Groups the user opened, by title.
const opened = new Set()

/** Put something new at a point, or else into the selected frame or where the view is. */
export async function add(make, at) {
  let parent, spot = at ?? toPage(view.width / 2, view.height / 2)
  if (!at && state.selection.length === 1) {
    const node = await ask('get_node', { id: state.selection[0] })
    if (/^(FRAME|SECTION)$/.test(node.type)) { const [x, y, w, k] = state.box; parent = node.id; spot = [x + w / 2, y + k / 2] }
  }
  const id = await make(parent)
  // A component cannot go into itself; it stays on the page then.
  await drop(id, { at: spot, into: !!at }).catch(() => drop(id, { at: spot }))
  await ask('set_selection', { ids: [id] })
}

const drawn = svg => { const el = new DOMParser().parseFromString(svg, 'image/svg+xml').documentElement; el.setAttribute('width', 18); el.setAttribute('height', 18); return document.importNode(el, true) }
const within = parent => parent ? { parent } : {}
const makers = {
  component: (id, library) => async parent => (await ask('create_instance', { component: id, ...(library && { library }), ...within(parent) })).id,
  icon: name => async parent => (await ask('create_node', { type: 'ICON', icon: name, color: '#1A1A1A', ...within(parent) })).id,
  pack: item => parent => place(item)(within(parent)),
}

const draggable = (el, maker) => {
  el.draggable = true
  el.ondragstart = event => { dragged = maker; event.dataTransfer.setData('text/x-asset', '1'); event.dataTransfer.effectAllowed = 'copy' }
  // Dropped elsewhere, so that a file dropped next is not taken for it.
  el.ondragend = () => { dragged = null }
  el.onclick = () => queue(() => add(maker))
  return el
}

const pictures = new Map()
// Counts the libraries opened, whose pictures only change with their file.
let round = 0
async function thumbnail(id, library) {
  const name = (library ?? '') + '\n' + id, key = library ? round : state.version, old = pictures.get(name)
  if (old?.key !== key) {
    pictures.set(name, { key, url: URL.createObjectURL(await ask('thumbnail', { id, side: 160, library })) })
    if (old) URL.revokeObjectURL(old.url)
  }
  return pictures.get(name).url
}

// Pictures of ready-made parts, by look and name.
const shots = new Map()
async function shotOf(item) {
  const key = look + ':' + item.name
  if (!shots.has(key)) {
    if (shots.size > 400) { for (const url of shots.values()) URL.revokeObjectURL(url); shots.clear() }
    shots.set(key, URL.createObjectURL(await ask('preview', { document: JSON.stringify(item.shot()), side: 260 })))
  }
  return shots.get(key)
}

/** Fill a group when it is opened, and remember which ones are. */
function watch(box, title, make) {
  const fill = async () => { if (box.open && !box.filled) { box.filled = true; box.append(...await make()) } }
  box.addEventListener('toggle', () => { if (box.open) opened.add(title); else opened.delete(title); attempt(fill) })
  attempt(fill)
}

function group(title, items, open, card) {
  const box = h('details', { open: open || opened.has(title) }, h('summary', title, h('small', items.length.toLocaleString())))
  watch(box, title, () => [h('div.cards', items.slice(0, 120).map(card))])
  return box
}

async function draw() {
  if (!shown) return
  const words = $('assetSearch').value.trim().toLowerCase(), fits = name => !words || name.toLowerCase().includes(words)
  const { components } = await ask('get_components'), box = $('assetList')
  const own = components.filter(c => !c.library), mine = own.filter(c => fits(c.name)).slice(0, 200), seen = new IntersectionObserver(entries => { for (const e of entries) if (e.isIntersecting) { seen.unobserve(e.target); (e.target.item ? shotOf(e.target.item) : thumbnail(e.target.dataset.id, e.target.library)).then(url => { e.target.querySelector('img').src = url }, () => {}) } }, { root: box })
  const cardOf = (c, library) => {
    const id = c.variants?.[0]?.id ?? c.id, count = c.variants ? t('변형 {0}개', c.variants.length) : library ? null : t('사용 {0}곳', c.instances ?? 0)
    const card = draggable(h('button.card', { type: 'button', title: c.description || c.name, 'data-id': id }, h('img', { alt: '' }), h('span', c.name), count && h('small', count)), makers.component(id, library))
    card.library = library
    if (!library) card.oncontextmenu = event => { event.preventDefault(); queue(() => goTo(c.id)) }
    seen.observe(card)
    return card
  }
  const parts = [h('h4', t('이 문서의 컴포넌트')), mine.length ? h('div.cards', mine.map(c => cardOf(c))) : h('p.hint', own.length ? t('찾은 결과가 없습니다.') : t('레이어를 컴포넌트로 만들면 여기에서 다시 쓸 수 있습니다.')) ]
  const run = work => queue(async () => { await work(); round++; await draw() })
  parts.push(...await librarySections({ fits, isOpen: name => !!words || opened.has(name), card: cardOf, run, watch }))
  const choose = h('select', { 'aria-label': t('디자인 테마'), title: t('디자인 테마'), onchange: () => { look = choose.selectedIndex; attempt(draw) } }, LOOKS.map((name, i) => h('option', { selected: i === look }, name)))
  parts.push(h('h4', t('디자인 부품')), h('div.row', h('label.field.choice', choose), iconButton('swatch-book', t('테마 색상을 변수로 추가'), () => queue(async () => { await keepColors(look); say(t('{0} 테마의 색상을 변수에 추가했습니다.', LOOKS[look])) }))))
  for (const pack of shelf(look).packs) {
    const items = pack.items.filter(i => fits(i.name))
    if (items.length) parts.push(group(pack.title, items, !!words, item => {
      const card = draggable(h('button.card', { type: 'button', title: item.name }, h('img', { alt: '' }), h('span', item.name)), makers.pack(item))
      card.item = item
      seen.observe(card)
      return card
    }))
  }
  const { icons, count } = await ask('find_icons', { query: words, limit: words ? 300 : 160, svg: true })
  if (count) parts.push(h('details', { open: !!words }, h('summary', t('아이콘'), h('small', count.toLocaleString())), h('div.icons', icons.map(({ name, svg }) => draggable(h('button', { type: 'button', title: name, 'aria-label': name }, drawn(svg)), makers.icon(name)))), !words && h('p.hint', t('영어 단어로 검색하면 나머지 아이콘을 볼 수 있습니다.'))))
  box.replaceChildren(...parts)
}

export function showAssets(on) { shown = on; attempt(draw) }

export function startAssets(canvas) {
  startLibraries()
  $('assetSearch').oninput = debounce(() => attempt(draw), 120)
  $('assetSearch').onkeydown = event => event.stopPropagation()
  const later = debounce(() => attempt(draw), 300)
  onState((now, before) => { if (shown && now.version !== before.version) later() })
  canvas.addEventListener('dragover', event => { if (dragged) event.preventDefault() })
  canvas.addEventListener('drop', event => {
    if (!dragged) return
    event.preventDefault()
    const maker = dragged, box = canvas.getBoundingClientRect(), at = toPage(event.clientX - box.left, event.clientY - box.top)
    dragged = null
    queue(() => add(maker, at))
  })
}
