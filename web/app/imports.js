// Files and code of other programs: Sketch, Pencil, Pixso, Lottie, draw.io, Mermaid, Markdown, JSX and web pages.
import { ask, state } from './link.js'
import { explain } from './explain.js'
import { base64, english, say, t } from './dom.js'

/** Files that hold a whole document of their own. */
export const isWhole = name => /\.(sketch|pen|pix)$/i.test(name)
/** Files with something to put into a document. */
export const isPart = name => /\.(lottie|drawio|dio|drawio\.(svg|png)|mmd|mermaid|html?|mht(ml)?|jsx|md|markdown)$/i.test(name)
/** A page that a browser saved in one file. */
export const isArchive = name => /\.mht(ml)?$/i.test(name ?? '')
export const PART_TYPES = '.lottie,.json,.drawio,.dio,.mmd,.mermaid,.html,.htm,.mhtml,.mht,.jsx,.md,.markdown'

/** Whether a file is a Lottie animation, which shares its ending with documents of this program. */
export async function isAnimation(file) {
  if (!/\.json$/i.test(file.name)) return false
  try {
    const { layers, fr, op } = JSON.parse(await file.text())
    return Array.isArray(layers) && Number.isFinite(fr) && Number.isFinite(op)
  } catch { return false }
}

const MERMAID = /^\s*(---\n[\s\S]*?\n---\s*)?(%%[^\n]*\n\s*)*((flowchart|graph)\s+(TB|TD|BT|RL|LR)\b|(flowchart|graph|sequenceDiagram|classDiagram|erDiagram|stateDiagram(-v2)?|mindmap|pie)\b[^\n]*\n)/
const PAGE = /^\s*(<!--[\s\S]*?-->\s*)*(<!doctype html|<html[\s>]|<mxfile[\s>]|<mxGraphModel[\s>])/i
/** Elements that make layers. Those of other code are left alone. */
const LAYERS = /^\s*(<>\s*)*<(Frame|View|Section|Group|Component(Set)?|Instance|Rect(angle)?|Ellipse|Polygon|Star|Line|Arrow|Vector|Boolean|Text|Svg|Icon|Slice|Sticky|Shape|Connector)[\s/>]/
export const isCode = text => MERMAID.test(text) || PAGE.test(text) || LAYERS.test(text)

/** Say what of a file is missing or looks different. */
export function sayLost(skipped) {
  const text = lostText(skipped)
  if (text) say(text, true)
}

export function lostText(skipped) {
  const lost = Object.entries(skipped ?? {}).sort((a, b) => b[1] - a[1])
  if (!lost.length) return ''
  const names = lost.slice(0, 3).map(([what, count]) => `${english ? what : explain(what)} (${count})`).join(', ')
  return lost.length > 3 ? t('원본과 다르게 옮긴 항목이 있습니다: {0} 외 {1}가지', names, lost.length - 3) : t('원본과 다르게 옮긴 항목이 있습니다: {0}', names)
}

/** Say which parts a text names are not in the document. */
export function sayMissing(missing) {
  if (missing?.length) say(t('문서에서 찾지 못한 컴포넌트나 컬렉션이 있습니다: {0}', missing.slice(0, 4).join(', ')), true)
}

/** Add a file or code to the page. Gives the ids of the layers. */
export async function importInto(source, name, parent = state.page) {
  const data = typeof source === 'string' ? { text: source }
    // A picture that holds its diagram, and an archive.
    : /\.(png|lottie)$/i.test(source.name) ? { data: base64(new Uint8Array(await source.arrayBuffer())) } : { text: await source.text() }
  const { ids, skipped } = await ask('import_file', { ...data, name, parent, pages: false })
  sayLost(skipped)
  return ids
}
