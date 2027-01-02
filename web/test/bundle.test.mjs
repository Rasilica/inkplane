import assert from 'node:assert/strict'
import { spawnSync } from 'node:child_process'
import { copyFileSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import test from 'node:test'
import { gunzipSync } from 'node:zlib'

test('the offline editor only embeds modules reached from main', t => {
  const dir = mkdtempSync(join(tmpdir(), 'inkplane-bundle-'))
  t.after(() => rmSync(dir, { recursive: true, force: true }))
  const put = (path, data) => writeFileSync(join(dir, path), data)
  mkdirSync(join(dir, 'web/app'), { recursive: true })
  mkdirSync(join(dir, 'engine/assets/fonts'), { recursive: true })
  copyFileSync(new URL('../bundle.mjs', import.meta.url), join(dir, 'web/bundle.mjs'))
  put('web/stock.mjs', 'export const stock = () => "export const sample = 1"')
  put('web/sandbox.mjs', 'export const sandbox = () => ({ runtime: "self.ready = 1", frame: "<p>" })')
  put('web/lucide.json', '{}')
  put('web/app/en.json', '{}')
  put('web/app/style.css', '')
  put('web/app/index.html', '<!--DATA-->')
  put('web/app/main.js', "import { start } from './entry.js'\nimport './stock.js'\nstart()")
  put('web/app/entry.js', "export function start() { return import('./lazy.js') }")
  put('web/app/lazy.js', "import './entry.js'\n// import './notes.js'\n/* import('./notes.js') */\nconst hint = \"import './notes.js'\"")
  put('web/app/notes.js', "const personal = 'unrelated draft'")
  put('web/app/worker.js', 'self.ready = true')
  put('engine/THIRD-PARTY.txt', 'required notices')
  for (const name of ['Inter', 'NotoSansKR', 'PretendardVariable', 'JetBrainsMono', 'NotoSansSC-spare', 'NotoColorEmoji']) put('engine/assets/fonts/' + name + '.ttf', '')
  put('test.wasm', Buffer.from('0061736d01000000', 'hex'))
  const font = Buffer.alloc(100000)
  for (let i = 0; i < font.length; i += 2) font.writeUInt16LE(i / 2, i)
  put('engine/assets/fonts/Inter.ttf', font)
  const bundle = () => spawnSync(process.execPath, ['web/bundle.mjs', 'test.wasm', 'out.html'], { cwd: dir, encoding: 'utf8' })
  const built = bundle()
  assert.equal(built.status, 0, built.stderr)
  const html = readFileSync(join(dir, 'out.html'), 'utf8')
  const encoded = html.match(/class="font" data-size="\d+">([A-Za-z0-9+/=<!>-]+?)<\/div>/)[1]
  assert.equal(encoded.split('<!---->')[0].length, 65536)
  assert.deepEqual(gunzipSync(Buffer.from(encoded.replaceAll('<!---->', ''), 'base64')), font)
  const { imports } = JSON.parse(html.match(/<script type="importmap">(.*?)<\/script>/)[1])
  assert.deepEqual(Object.keys(imports).sort(), ['entry', 'lazy', 'main', 'stock'])
  const unpack = id => gunzipSync(Buffer.from(html.match(new RegExp('id="' + id + '">([^<]*)'))[1], 'base64')).toString()
  assert.equal(unpack('worker'), 'self.ready = true')
  assert.equal(unpack('notices'), 'required notices')
  assert.deepEqual(JSON.parse(unpack('sandbox')), { runtime: 'self.ready = 1', frame: '<p>' })
  put('web/sandbox.mjs', 'export const sandbox = () => ({ runtime: "const = 1", frame: "" })')
  assert.match(bundle().stderr, /sandbox: .*SyntaxError/s)
  put('web/sandbox.mjs', 'export const sandbox = () => ({ runtime: "", frame: "" })')
  rmSync(join(dir, 'web/app/lazy.js'))
  assert.notEqual(bundle().status, 0, 'a missing lazy import must stop packaging')
})
