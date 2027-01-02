// Collect the licences of everything that ships into engine/THIRD-PARTY.txt.
// Usage: node engine/notices.mjs [--check]. Needs cargo and the fetched packages.
import { execFileSync } from 'node:child_process'
import { existsSync, readFileSync, readdirSync, writeFileSync } from 'node:fs'
import { dirname, join } from 'node:path'
import { fileURLToPath } from 'node:url'

const here = dirname(fileURLToPath(import.meta.url)), out = join(here, 'THIRD-PARTY.txt')
// The licence used of those a package offers, the first that is named.
const CHOICES = ['MIT', 'Apache-2.0', 'BSD-3-Clause', 'BSD-2-Clause', 'Zlib', 'ISC', 'Unicode-3.0']
const text = path => readFileSync(path, 'utf8').replace(/\r\n/g, '\n').trim()

function chosen(name, licence) {
  // Every part joined with AND is needed.
  return licence.split(/\s+AND\s+/).map(part => {
    const offered = part.replace(/[()]/g, '').split(/\s+OR\s+|\//)
    const pick = CHOICES.find(choice => offered.includes(choice))
    if (!pick) throw Error(`Review the licence of ${name}: ${licence}`)
    return pick
  })
}

function licenceFiles(folder, picks) {
  const files = readdirSync(folder).filter(f => /^(licen[cs]e|copying|notice)/i.test(f) && !/\.(html|toml)$/i.test(f))
  const marks = { MIT: /mit/i, 'Apache-2.0': /apache/i, 'BSD-3-Clause': /bsd/i, 'BSD-2-Clause': /bsd/i, Zlib: /zlib/i, ISC: /isc/i, 'Unicode-3.0': /unicode/i }
  const named = files.filter(f => picks.some(pick => marks[pick].test(f)) || /^notice/i.test(f))
  return named.length ? named : files
}

function packages() {
  const { packages, resolve } = JSON.parse(execFileSync('cargo', ['metadata', '--locked', '--offline', '--format-version', '1'], { cwd: here, maxBuffer: 1 << 28 }))
  const nodes = new Map(resolve.nodes.map(n => [n.id, n])), all = new Map(packages.map(p => [p.id, p])), seen = new Set()
  const visit = id => {
    if (seen.has(id)) return
    seen.add(id)
    for (const { pkg, dep_kinds } of nodes.get(id).deps) if (dep_kinds.some(k => k.kind === null)) visit(pkg)
  }
  packages.filter(p => p.name.startsWith('inkplane')).forEach(p => visit(p.id))
  return [...seen].map(id => all.get(id)).filter(p => !p.name.startsWith('inkplane')).sort((a, b) => a.name.localeCompare(b.name) || a.version.localeCompare(b.version))
}

const mit = holder => text(join(here, '../LICENSE')).replace(/^Copyright.*$/m, holder)
const byText = new Map()
const add = (what, body) => byText.set(body, [...(byText.get(body) ?? []), what])

add('Figma schema and header in engine/assets/template.fig-kiwi, and the proportions of arrow heads (engine/src/geometry), from OpenPencil 0.19.0, https://github.com/open-pencil/open-pencil', mit('Copyright (c) 2026 Danila Poyarkov and OpenPencil contributors'))
add('Interface of the Kiwi reader (engine/src/kiwi), after grafta-kiwi 0.7.1, https://github.com/grafta-design/grafta', mit('Copyright (c) the grafta contributors'))
add('Rust standard library, https://github.com/rust-lang/rust', mit('Copyright (c) The Rust Project Contributors'))
add('Lucide icons in the window', text(join(here, '../web/LUCIDE-LICENSE.txt')))
add('Lucide icons in the engine', text(join(here, 'assets/icons/Lucide-LICENSE.txt')))
for (const [font, file] of [['Inter 3.19', 'Inter'], ['Noto Sans KR', 'NotoSansKR'], ['Pretendard', 'Pretendard'], ['JetBrains Mono', 'JetBrainsMono'], ['Noto Sans SC, in part', 'NotoSansSC'], ['Noto Color Emoji', 'NotoColorEmoji']]) add(`${font} (font)`, text(join(here, `assets/fonts/${file}-OFL.txt`)))

for (const p of packages()) {
  const picks = chosen(p.name, p.license ?? ''), folder = dirname(p.manifest_path), files = licenceFiles(folder, picks)
  const what = `${p.name} ${p.version} (${picks.join(' and ')}), ${p.repository ?? 'crates.io'}`
  if (files.length) files.forEach(file => add(what, text(join(folder, file))))
  else add(what, picks.includes('MIT') ? mit(`Copyright (c) ${p.authors.join(', ') || `the ${p.name} contributors`}`) : (() => { throw Error(`${p.name} has no licence file`) })())
}

const rule = '─'.repeat(78)
const made = ['Inkplane is under the MIT licence. It contains the following works of others.\nEach licence applies to the works named above it.',
  ...[...byText].map(([body, works]) => `${rule}\n${works.join('\n')}\n\n${body}`)].join('\n\n') + '\n'
if (!process.argv.includes('--check')) writeFileSync(out, made)
else if (!existsSync(out) || readFileSync(out, 'utf8') !== made) { console.error('engine/THIRD-PARTY.txt is out of date: run node engine/notices.mjs'); process.exit(1) }
console.log(`${byText.size} licence texts, ${Math.round(made.length / 1024)} KB`)
