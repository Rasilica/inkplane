// Pictures for a layer that do not come from a file: photos of a service, and ones made from words.
import { ask, state } from './link.js'
import { dialog, h, t, why } from './dom.js'
import { MEDIA, MOST_WORDS, draw, drawsVectors, findPhotos, isSet, photoServices, sized, takePhoto, thumbnail } from './media.js'
import { openExtras } from './extras.js'
import { picture, svg, target } from './clipboard.js'
import { queue } from './pointer.js'
import { service } from './services.js'

/** Milliseconds without a key before a search is sent, as services count them. Pixels to the end before more is loaded. Least height of a line of photos. */
const PAUSE = 500, EARLY = 300, TALL = 132
const LAST = 'inkplane.photos'
/** The longest side of something drawn that has no layer to fill. */
const SIDE = 512

const notSet = (text, box) => h('div.welcome', h('p', text), h('button.primary', { type: 'button', onclick: () => { box().close(); openExtras() } }, t('서비스 설정…')))

/** Choose a photo. Gives it as a file, or null. */
export function choosePhoto() {
  const { promise, resolve } = Promise.withResolvers(), names = photoServices(), over = new AbortController()
  if (!names.length) {
    const box = dialog(t('사진 검색'), notSet(t('사진 서비스의 API 키를 넣으면 여기에서 사진을 찾아 쓸 수 있습니다.'), () => box))
    box.addEventListener('close', () => resolve(null))
    return promise
  }
  const kept = localStorage.getItem(LAST), from = h('select', { 'aria-label': t('사진 서비스') }, names.map(name => h('option', { value: name }, MEDIA[name].name)))
  from.value = names.includes(kept) ? kept : names[0]
  const words = h('input', { type: 'search', placeholder: t('찾을 사진을 설명하세요. 예: mountains'), 'aria-label': t('사진 검색'), maxLength: 200 })
  const grid = h('div.photos', { role: 'group', 'aria-label': t('찾은 사진') }), note = h('p.hint', { role: 'status' }), credit = h('p.hint.credit')
  const box = dialog(t('사진 검색'), h('div.row', from, words), grid, note, credit), urls = []
  box.classList.add('large')
  let turn = new AbortController(), page = 0, isMore = false, isBusy = false, timer

  const tell = (text, bad = false) => { note.textContent = text; note.classList.toggle('warn', bad) }
  const show = photo => credit.replaceChildren(t('사진:') + ' ', h('a', { href: /^https:/.test(photo.page) ? photo.page : null, target: '_blank', rel: 'noopener noreferrer' }, `${photo.by} / ${MEDIA[from.value].name}`))
  const take = async photo => {
    if (isBusy) return
    isBusy = true
    tell(t('사진을 가져오는 중입니다.'))
    try { const file = await takePhoto(photo, over.signal); resolve(file); box.close() } catch (error) { if (!over.signal.aborted) tell(why(error), true) } finally { isBusy = false }
  }
  const view = (photo, { signal }) => {
    const wide = photo.width / photo.height, img = h('img', { alt: '' }), name = [photo.about, photo.by].filter(Boolean).join(' · ')
    const el = h('button.photo', { type: 'button', title: name, 'aria-label': name, style: { aspectRatio: wide, flexGrow: wide, flexBasis: wide * TALL + 'px' }, onclick: () => take(photo), onfocus: () => show(photo), onpointerenter: () => show(photo) }, img)
    thumbnail(photo, signal).then(data => { const url = URL.createObjectURL(data); urls.push(url); img.src = url }, error => { if (!signal.aborted) console.warn(error) })
    return el
  }
  const more = async () => {
    if (isBusy) return
    const mine = turn
    isBusy = true
    tell(t('사진을 찾는 중입니다.'))
    try {
      const found = await findPhotos(from.value, { query: words.value, page: page + 1 }, mine.signal)
      if (mine.signal.aborted) return
      page++
      isMore = found.isMore
      grid.append(...found.photos.map(one => view(one, mine)))
      tell(grid.children.length ? '' : t('찾은 사진이 없습니다.'))
    } catch (error) { if (!mine.signal.aborted) { isMore = false; tell(why(error), true) } } finally { if (mine === turn) isBusy = false }
  }
  const begin = () => {
    clearTimeout(timer)
    turn.abort()
    turn = new AbortController()
    page = 0
    isBusy = false
    grid.replaceChildren()
    grid.scrollTop = 0
    credit.replaceChildren()
    return more()
  }
  words.addEventListener('input', () => { clearTimeout(timer); timer = setTimeout(begin, PAUSE) })
  from.onchange = () => { localStorage.setItem(LAST, from.value); begin() }
  grid.addEventListener('scroll', () => { if (isMore && grid.scrollTop + grid.clientHeight > grid.scrollHeight - EARLY) more() })
  box.addEventListener('keydown', event => {
    event.stopPropagation()
    if (event.target === words && event.key === 'Enter') { begin(); return }
    const step = { ArrowRight: 1, ArrowDown: 1, ArrowLeft: -1, ArrowUp: -1 }[event.key], all = [...grid.children], at = all.indexOf(event.target)
    if (!step || at < 0 && !(event.target === words && event.key === 'ArrowDown')) return
    event.preventDefault()
    all[Math.min(all.length - 1, Math.max(0, at + step))]?.focus()
  })
  box.addEventListener('close', () => { clearTimeout(timer); turn.abort(); over.abort(); for (const url of urls) URL.revokeObjectURL(url); resolve(null) })
  words.focus()
  more()
  return promise
}

const SHAPES = [['1 1', '정사각형'], ['3 2', '가로로 긴 모양'], ['2 3', '세로로 긴 모양']]

/** Have a picture made from words: a file with pixels, the text of an SVG when `canBeShapes`, or null. */
export function makePicture(size, canBeShapes = false) {
  const { promise, resolve } = Promise.withResolvers(), over = new AbortController()
  if (!isSet('pictures')) {
    const box = dialog(t('AI로 그리기'), notSet(t('이미지 생성 서비스를 설정하면 글로 설명한 그림을 만들 수 있습니다.'), () => box))
    box.addEventListener('close', () => resolve(null))
    return promise
  }
  const words = h('textarea', { rows: 5, maxLength: MOST_WORDS, 'aria-label': t('프롬프트'), placeholder: t('무엇을 어떤 느낌으로 그릴지 적으세요.') }), note = h('p.hint', { role: 'status' }, t('프롬프트가 {0}에 전송되며 요금이 청구될 수 있습니다.', new URL(service('pictures').url).origin))
  const shape = h('select', { 'aria-label': t('모양') }, SHAPES.map(([value, name]) => h('option', { value }, t(name)))), kind = h('select', { 'aria-label': t('종류') }, h('option', { value: '' }, t('이미지')), h('option', { value: 'shapes' }, t('벡터')))
  const go = h('button.primary', { type: 'button', onclick: make }, t('만들기'))
  const box = dialog(t('AI로 그리기'), words, h('div.row', canBeShapes && drawsVectors() && kind, !size && shape), note, h('div.row.end', go))
  box.addEventListener('keydown', event => { event.stopPropagation(); if (event.key === 'Enter' && (event.metaKey || event.ctrlKey)) make() })
  // A picture that is being made is paid for.
  box.addEventListener('cancel', event => { if (go.disabled && !confirm(t('만들고 있는 그림을 취소할까요? 요금은 청구될 수 있습니다.'))) event.preventDefault() })
  box.addEventListener('close', () => { over.abort(); resolve(null) })
  words.focus()

  async function make() {
    const prompt = words.value.trim()
    if (go.disabled || !prompt) { words.focus(); return }
    go.disabled = true
    note.classList.remove('warn')
    note.textContent = t('그리는 중입니다. 1분 넘게 걸릴 수 있습니다.')
    const [width, height] = size ?? shape.value.split(' ').map(Number)
    try { resolve(await draw({ prompt, width, height, isVector: !!kind.value }, over.signal)); box.close() }
    catch (error) { if (!over.signal.aborted) { note.textContent = why(error); note.classList.add('warn') } } finally { go.disabled = false }
  }
  return promise
}

const FILLED = /^(RECTANGLE|ELLIPSE|POLYGON|STAR|VECTOR|BOOLEAN_OPERATION|FRAME|COMPONENT|INSTANCE)$/
/** The selected layer, when a picture can fill it without hiding behind what is in it. */
async function empty() {
  if (state.selection.length !== 1) return null
  const node = await ask('get_node', { id: state.selection[0], depth: 1 })
  return FILLED.test(node.type) && !node.children?.length ? node : null
}

async function put(choose) {
  const into = await queue(empty), made = await choose(into)
  if (!made) return
  await queue(async () => {
    if (into && typeof made !== 'string') {
      const { image } = await ask('take_image', { data: await made.arrayBuffer() })
      await ask('update_node', { id: into.id, set: { fills: [{ type: 'IMAGE', image, scaleMode: into.fills?.find(one => one.type === 'IMAGE')?.scaleMode ?? 'FILL' }] } })
      return
    }
    const place = await target()
    await ask('set_selection', { ids: [await (typeof made === 'string' ? svg(sized(made, SIDE, SIDE), place, t('그림')) : picture(made, place))] })
  })
}
// A command is done when its window is open.
export const openPhotos = () => { put(choosePhoto) }
export const openDrawing = () => { put(into => makePicture(into && [into.width, into.height], true)) }
