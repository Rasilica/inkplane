// Libraries: other documents this window can take components, styles and variables from. Their
// files are kept in the browser, so they are here again next time.
import { ask, onDeath } from './link.js'
import { h, icon, iconButton, menu, say, t } from './dom.js'
import { chooseFile } from './color.js'
import { bare, busy } from './files.js'
import { forgetLibrary, keepLibrary, keptLibraries, keptLibrary } from './copies.js'

const files = new Map()
let ready = null

/** A library file of the first Inkplane, as a document of it that uses every entry once. */
export function fromEntries(entries) {
  const colors = new Map(entries.filter(e => e.mode === 'color').map(e => [e.name, e.value]))
  const color = (name, depth = 0) => {
    const value = colors.get(name)
    return value?.ref && depth < colors.size ? color(value.ref, depth + 1) : typeof value === 'string' ? value : '#808080'
  }
  return { layers: entries.map(({ mode, name, value }) => mode === 'color' ? { kind: 'rect', x: 0, y: 0, w: 40, h: 40, color: color(name), link: [mode, name] } : { ...value, link: [mode, name] }) }
}

async function open(name, file) {
  const first = new Uint8Array(await file.slice(0, 64).arrayBuffer()).find(b => b > 32)
  if (first === 0x5b) await ask('open_library', { name, document: JSON.stringify(fromEntries(JSON.parse(await file.text()))) })
  else await ask('open_library', first === 0x7b ? { name, document: await file.text() } : { name, from: file })
  files.set(name, file)
}

/** Open the libraries of the last time. */
export function libraries() {
  return ready ??= (async () => {
    const kept = files.size ? [...files] : await keptLibraries().catch(error => { console.error(error); return [] })
    for (const [name, file] of kept) await open(name, file).catch(error => console.error(name, error))
  })()
}

/** Let someone pick a library. With `from`, it takes the place of the one with that name. */
export async function addLibrary(from) {
  const file = await chooseFile('.inkplane,.fig,.json')
  if (!file) return
  await libraries()
  const name = bare(file.name)
  busy(t('{0} 여는 중…', file.name))
  try {
    await open(name, file)
    if (from && from !== name) await update(name, from)
    // The copy in the browser stays as it is when the file on disk changes.
    await keepLibrary(name, file).then(async () => open(name, await keptLibrary(name))).catch(error => { console.error(error); say(t('라이브러리를 열었지만 이 브라우저에 보관하지 못했습니다. 다음에 다시 열어 주세요.'), true) })
  } finally { busy() }
}

async function close(name) {
  await ask('close_library', { name })
  files.delete(name)
  await forgetLibrary(name)
}

async function update(name, from) {
  const { updated, missing } = await ask('update_library', { library: name, from })
  say(missing.length ? t('{0}개를 업데이트했습니다. 라이브러리에서 지워진 {1}개는 그대로 두었습니다.', updated.length, missing.length) : t('{0}개를 업데이트했습니다.', updated.length))
}

/** Copy the colors, text styles and variables of a library into the document. */
async function takeStyles(name) {
  const [{ styles }, { collections }] = [await ask('get_styles', { library: name }), await ask('get_variables', { library: name })]
  const ids = [...styles, ...collections.flatMap(c => c.variables)].filter(one => !one.library).map(one => one.id)
  if (!ids.length) { say(t('이 라이브러리에는 스타일이나 변수가 없습니다.')); return }
  await ask('import_from_library', { library: name, ids })
  say(t('스타일과 변수 {0}개를 가져왔습니다.', ids.length))
}

// Figma names libraries by a long key.
const titled = name => /^lk-/.test(name) ? t('Figma 라이브러리') : name

/** Sections for the assets tab. `card` makes the card of a component, `run` does a step and draws again. */
export async function librarySections({ fits, isOpen, card, run, watch }) {
  await libraries()
  const { libraries: all } = await ask('get_libraries')
  const out = [h('div.row.spread', h('h4', t('라이브러리')), iconButton('folder-plus', t('라이브러리 열기…'), () => run(() => addLibrary())))]
  if (!all.length) out.push(h('p.hint', t('다른 문서를 라이브러리로 열면 그 문서의 컴포넌트와 스타일을 가져다 쓸 수 있습니다.')))
  for (const one of all) {
    const more = iconButton('ellipsis', t('{0} 메뉴', titled(one.name)), () => menu(more, one.open ? [
      [t('스타일과 변수 모두 가져오기'), () => run(() => takeStyles(one.name))],
      [t('다른 파일로 교체…'), () => run(() => addLibrary(one.name))],
      null,
      [t('라이브러리 닫기'), () => run(() => close(one.name))],
    ] : [[t('파일 연결…'), () => run(() => addLibrary(one.name))]]))
    const box = h('details', { open: isOpen(one.name) }, h('summary', h('span.name', { title: one.name }, titled(one.name)), one.outdated?.length ? h('small.mark', t('업데이트 {0}개', one.outdated.length)) : null, more))
    more.addEventListener('click', event => event.preventDefault())
    watch(box, one.name, async () => {
      if (!one.open) return [h('p.hint', t('이 문서는 이 라이브러리에서 {0}개를 가져왔습니다. 파일을 연결하면 바뀐 내용을 확인할 수 있습니다.', one.components + one.styles + one.variables)), h('button.wide', { type: 'button', onclick: () => run(() => addLibrary(one.name)) }, icon('link', 14), t('파일 연결…'))]
      const { components } = await ask('get_components', { library: one.name }), found = components.filter(c => !c.library && fits(c.name))
      return [
        one.outdated.length && h('button.wide.primary', { type: 'button', title: one.outdated.map(o => o.name).join(', '), onclick: () => run(() => update(one.name)) }, t('{0}개 업데이트', one.outdated.length)),
        one.missing.length && h('p.hint.warn', t('라이브러리에서 지워졌습니다: {0}', one.missing.map(m => m.name).slice(0, 5).join(', '))),
        found.length ? h('div.cards', found.slice(0, 300).map(c => card(c, one.name))) : h('p.hint', components.length ? t('찾은 결과가 없습니다.') : t('이 라이브러리에는 컴포넌트가 없습니다.')),
      ].filter(Boolean)
    })
    out.push(box)
  }
  return out
}

/** A new engine knows no libraries. */
export function startLibraries() { onDeath(() => { ready = null }) }
