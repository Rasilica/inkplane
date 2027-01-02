// Put the window, the engine and the fonts into one file that works without a network.
// Usage: node web/bundle.mjs <engine.wasm> <out.html>
import { readFileSync, writeFileSync } from 'node:fs'
import { gzipSync } from 'node:zlib'
import { spawnSync } from 'node:child_process'
import { dirname, join } from 'node:path'
import { fileURLToPath } from 'node:url'
import { sandbox } from './sandbox.mjs'
import { stock } from './stock.mjs'

const web = dirname(fileURLToPath(import.meta.url)), app = join(web, 'app')
const [, , wasm, out] = process.argv
const read = (...path) => readFileSync(join(...path), 'utf8')
const problems = []

const words = JSON.parse(read(app, 'en.json')), icons = JSON.parse(read(web, 'lucide.json'))
// Follow the same local import syntax we rewrite below, never a directory of private drafts.
// Ignore examples and disabled imports in comments and string literals.
const localImport = /\/\/[^\r\n]*|\/\*[^]*?\*\/|"(?:\\.|[^"\\\r\n])*"|'(?:\\.|[^'\\\r\n])*'|`(?:\\.|[^`\\])*`|(from |import\(|import )'\.\/([\w-]+)\.js'/g
const needed = new Set(['main']), sources = new Map()
for (const name of needed) {
  if (name === 'stock') continue
  const source = read(app, name + '.js')
  sources.set(name, source)
  for (const [, , dependency] of source.matchAll(localImport)) if (dependency) needed.add(dependency)
}
const modules = new Map([...sources].sort(([a], [b]) => a < b ? -1 : 1))
if (needed.has('stock')) modules.set('stock', stock())

/** What a module offers to the others. */
const exported = source => new Set([
  ...[...source.matchAll(/^export (?:async )?(?:function\*?|const|let|class) ([\w$]+)/gm)].map(m => m[1]),
  ...[...source.matchAll(/^export (?:let|const) (\w+) = [^\n]*?, (\w+) = \(\) => \{\}/gm)].map(m => m[2]),
  ...[...source.matchAll(/^export const (\w+) = [^\n]*/gm)].flatMap(m => [...m[0].matchAll(/, ([A-Z]+) = /g)].map(x => x[1])),
  ...[...source.matchAll(/^export \{([^}]*)\}/gm)].flatMap(m => m[1].split(',').map(n => n.trim().split(' as ').at(-1))),
])
const offers = new Map([...modules].map(([name, source]) => [name, exported(source)]))
for (const [name, source] of modules) {
  const checked = spawnSync(process.execPath, ['--input-type=module', '--check'], { input: source, encoding: 'utf8' })
  if (checked.status) problems.push(`${name}.js: ${checked.stderr}`)
  for (const [, names, from] of source.matchAll(/^import \{([^}]*)\} from '\.\/([\w-]+)\.js'/gm))
    for (const wanted of names.split(',').map(n => n.trim().split(' as ')[0]).filter(Boolean))
      if (!offers.get(from)?.has(wanted)) problems.push(`${name}.js: ${from}.js does not export ${wanted}`)
  // Hangul in a literal is a text of the window, so it needs an English one.
  for (const [, text] of source.matchAll(/'((?:[^'\\\n]|\\.)*[가-힣](?:[^'\\\n]|\\.)*)'/g))
    if (!(text in words)) problems.push(`${name}.js: no English for ${text}`)
  for (const [, icon] of source.matchAll(/(?:\bicon(?:Button)?\(|\bicon: |\bmark: |\bmark: \w+ \? )'([a-z][\w-]{2,})'/g)) if (!icons[icon]) problems.push(`${name}.js: no icon ${icon}`)
}
const { runtime, frame } = sandbox(), isScript = spawnSync(process.execPath, ['--check', '-'], { input: runtime, encoding: 'utf8' })
if (isScript.status) problems.push(`sandbox: ${isScript.stderr}`)
for (const { module, name } of WebAssembly.Module.imports(new WebAssembly.Module(readFileSync(wasm)))) if (module !== 'host') problems.push(`the engine needs ${module} ${name}`)
if (problems.length) { console.error([...new Set(problems)].join('\n')); process.exit(1) }

const packed = data => gzipSync(data, { level: 9 }).toString('base64')
const plain = value => JSON.stringify(value).replace(/</g, '\\u003c')
const imports = Object.fromEntries([...modules].map(([name, source]) => {
  const code = source.replace(localImport, (text, prefix, dep) => dep ? prefix + "'" + dep + "'" : text) + `\n//# sourceURL=inkplane/${name}.js`
  return [name, 'data:text/javascript;base64,' + Buffer.from(code).toString('base64')]
}))
const fonts = join(web, '../engine/assets/fonts')
// Keep large base64 runs out of the script parser and decode each 64 KiB independently.
function resource(attrs, data) {
  const bytes = gzipSync(data, { level: 9 })
  const chunks = bytes.toString('base64').match(/.{1,65536}/g)
  return `<div hidden ${attrs} data-size="${bytes.length}">${chunks.join('<!---->')}</div>`
}
const data = [
  `<script>globalThis.WORDS=${plain(words)};globalThis.ICONS=${plain(icons)}</script>`,
  `<script type="importmap">${JSON.stringify({ imports })}</script>`,
  `<script type="text/plain" id="worker">${packed(read(app, 'worker.js'))}</script>`,
  `<script type="text/plain" id="sandbox">${packed(JSON.stringify({ runtime, frame }))}</script>`,
  resource('id="engine"', readFileSync(wasm)),
  `<script type="text/plain" id="notices">${packed(read(web, '../engine/THIRD-PARTY.txt'))}</script>`,
  ...['Inter', 'NotoSansKR', 'PretendardVariable', 'JetBrainsMono'].map(name => resource('class="font"', readFileSync(join(fonts, name + '.ttf')))),
  ...['NotoSansSC-spare', 'NotoColorEmoji'].map(name => resource('class="spare"', readFileSync(join(fonts, name + '.ttf')))),
].join('\n')
writeFileSync(out, read(app, 'index.html')
  .replace('/*STYLE*/', () => read(app, 'style.css'))
  .replace('<!--DATA-->', () => data))
