// Ready-made forms, blocks, screens and templates in many looks. They are described as layers
// of the first Inkplane, which the engine turns into ordinary layers.
import { blocksPack, commercePack, formsPack, mobileScreens, presetTools, templates, uiPresets, workPack } from './stock.js'
import { ask } from './link.js'
import { english, t } from './dom.js'

const COLORS = ['bg', 'ink', 'muted', 'accent', 'soft', 'line', 'success', 'danger', 'onAccent']
const BASIC = [
  ['Indigo', '#ffffff', '#182039', '#53627a', '#4945cf', '#e9eaff', '#d5dbe8', '#098363', '#be3349', '#ffffff'],
  ['Forest', '#ffffff', '#12372d', '#47665d', '#087457', '#dcf6ed', '#c6ded6', '#087457', '#b92542', '#ffffff'],
  ['Night', '#171b28', '#f4f6ff', '#b5bdd5', '#a9baff', '#303955', '#464e65', '#52dab1', '#ff8792', '#11182d'],
]
/** Names of the looks. */
export const LOOKS = [...BASIC, ...uiPresets].map(([name]) => name)

const rect = (x, y, w, h, color, radius = 0, shadow = 0) => ({ kind: 'rect', x, y, w, h, color, style: { radius, shadow } })
const text = (x, y, w, size, color, value, bold = false) => ({ kind: 'text', x, y, w, h: Math.ceil(size * 1.3), color, text: value, bold, style: { font: 'system-ui', fontSize: size } })
const ellipse = (x, y, w, h, color) => ({ kind: 'ellipse', x, y, w, h, color })

function extent(layers) {
  const x = Math.min(...layers.map(l => l.x)), y = Math.min(...layers.map(l => l.y))
  return { x, y, w: Math.max(...layers.map(l => l.x + l.w)) - x, h: Math.max(...layers.map(l => l.y + l.h)) - y }
}
const moved = (layers, dx, dy) => layers.map(l => ({ ...l, x: l.x + dx, y: l.y + dy }))

/** A phone screen made of two parts and a button. */
function phone(c, title, first, second, action) {
  const section = (layers, y) => {
    const box = extent(layers)
    return [rect(12, y, 366, 276, c.bg, 18), ...moved(layers, Math.floor((390 - box.w) / 2) - box.x, y + Math.floor((276 - box.h) / 2) - box.y)]
  }
  return [rect(20, 32, 24, 5, c.accent, 2), text(20, 54, 350, 26, c.ink, title, true), ...section(first, 110), ...section(second, 402),
    rect(20, 734, 350, 58, c.accent, 16), { ...text(30, 752, 330, 16, c.onAccent, action, true), style: { fontSize: 16, alignText: 'center' } }, rect(137, 825, 116, 4, c.ink, 2)]
}

/** An entry of the shelf: `design()` is a document of the first Inkplane, `shot()` one for its picture. */
function entry(name, layers, soft) {
  const design = () => ({ layers: layers().map(l => ({ ...l, x: Math.round(l.x), y: Math.round(l.y) })) })
  const shot = () => {
    const list = layers(), box = extent(list)
    return { width: Math.ceil(box.w) + 24, height: Math.ceil(box.h) + 24, background: soft, layers: moved(list, 12 - box.x, 12 - box.y) }
  }
  return { name, design, shot }
}

function build(look) {
  const preset = look < BASIC.length ? null : presetTools(uiPresets[look - BASIC.length])
  const c = preset?.c ?? Object.fromEntries(COLORS.map((key, i) => [key, BASIC[look][i + 1]]))
  const made = new Map()
  const collect = pack => {
    const items = []
    pack({ r: rect, t: text, e: ellipse, c, g: 8, s: preset?.s ?? 4, add: (name, korean, make) => {
      const layers = preset ? () => make().map(preset.decorate) : make
      made.set(name, layers)
      items.push(entry(english ? name : korean, layers, c.soft))
    } })
    return items
  }
  const packs = [[t('폼과 입력'), formsPack], [t('화면 구성 요소'), blocksPack], [t('쇼핑과 여행'), commercePack], [t('업무와 협업'), workPack]].map(([title, pack]) => ({ title, items: collect(pack) }))
  const screens = mobileScreens.map(([name, korean, first, second, action]) => {
    const design = () => ({ width: 390, height: 844, background: c.soft, layers: phone(c, name, made.get(first)(), made.get(second)(), action) })
    return { name: english ? name : korean, design, shot: design }
  })
  return { colors: c, packs: [...packs, { title: t('휴대폰 화면'), items: screens }, { title: t('템플릿'), items: templates.map(([name, design]) => ({ name, design, shot: design })) }] }
}

let current = { look: -1 }
/** All groups in one look: { colors, packs: [{ title, items: [{ name, design, shot }] }] }. */
export function shelf(look) {
  if (current.look !== look) current = { look, ...build(look) }
  return current
}

/** Put an entry on the page or into a layer. */
export const place = item => async parent => (await ask('import_design', { document: item.design(), name: item.name, ...parent })).ids[0]

/** Keep the colors of a look as variables of the document. */
export async function keepColors(look) {
  const { colors } = shelf(look), title = LOOKS[look]
  const names = { bg: 'background', ink: 'text', muted: 'text/muted', accent: 'accent', soft: 'surface', line: 'line', success: 'success', danger: 'danger', onAccent: 'text/on accent' }
  await ask('apply_transaction', { commands: [
    { name: 'create_collection', args: { name: title, ref: 'look' } },
    ...COLORS.map(key => ({ name: 'create_variable', args: { collection: '$look', name: names[key], type: 'COLOR', value: colors[key] } })),
  ] })
}
