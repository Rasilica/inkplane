import assert from 'node:assert/strict'
import { spawnSync } from 'node:child_process'
import { copyFileSync, cpSync, linkSync, mkdirSync, mkdtempSync, readFileSync, rmSync, symlinkSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import test from 'node:test'

const root = new URL('../../', import.meta.url)
const mac = { skip: process.platform !== 'darwin' }

function project(t) {
  const dir = mkdtempSync(join(tmpdir(), 'inkplane-build-'))
  t.after(() => rmSync(dir, { recursive: true, force: true }))
  cpSync(new URL('desktop/', root), join(dir, 'desktop'), { recursive: true })
  for (const path of ['engine/target', 'engine/tests', 'target/desktop/Inkplane.app/Contents/Resources']) {
    mkdirSync(join(dir, path), { recursive: true })
  }
  copyFileSync(new URL('engine/tests/no-paths.sh', root), join(dir, 'engine/tests/no-paths.sh'))
  writeFileSync(join(dir, 'engine/target/Inkplane.html'), '<script type="module">import \'main\'</script>')
  const contents = join(dir, 'target/desktop/Inkplane.app/Contents')
  const refuse = () => {
    const built = spawnSync('sh', ['desktop/build.sh', '--built'], { cwd: dir, encoding: 'utf8' })
    assert.equal(built.status, 1, built.stdout + built.stderr)
    assert.match(built.stderr, /unexpected contents/i)
  }
  return { contents, refuse }
}

test('a file left behind in the app is neither distributed nor removed', mac, t => {
  const { contents, refuse } = project(t)
  const old = join(contents, 'Resources', 'local notes.txt')
  writeFileSync(old, 'private fixture')
  refuse()
  assert.equal(readFileSync(old, 'utf8'), 'private fixture')
})

test('unlisted folders and a linked app root stop the build', mac, t => {
  const { contents, refuse } = project(t)
  mkdirSync(join(contents, 'Resources', 'notes'))
  refuse()
  const app = join(contents, '..'), other = join(contents, '../../other')
  rmSync(app, { recursive: true })
  mkdirSync(other)
  symlinkSync(other, app)
  refuse()
})

test('a link at an expected path cannot redirect a package write', mac, t => {
  const { contents, refuse } = project(t)
  const original = join(contents, '../../original'), path = join(contents, 'Info.plist')
  writeFileSync(original, 'keep this')
  for (const link of [symlinkSync, linkSync]) {
    link(original, path)
    refuse()
    assert.equal(readFileSync(original, 'utf8'), 'keep this')
    rmSync(path)
  }
})

test('files beside Sparkle are never bundled by a prefix match', mac, t => {
  const { contents, refuse } = project(t)
  const folder = join(contents, 'Frameworks')
  mkdirSync(folder)
  const old = join(folder, 'Sparkle.framework.notes')
  writeFileSync(old, 'private fixture')
  writeFileSync(join(contents, '../../../../desktop/sparkle.sh'), 'exit 42\n')
  refuse()
  assert.equal(readFileSync(old, 'utf8'), 'private fixture')
})

test('a failed appcast keeps the last working release', mac, t => {
  const { contents } = project(t)
  const dir = join(contents, '../../../..')
  const write = (path, body) => writeFileSync(join(dir, path), body, { mode: 0o755 })
  const release = 'target/desktop/release-1'
  mkdirSync(join(dir, release))
  write(release + '/appcast.xml', 'old feed')
  write(release + '/Inkplane-1.dmg', 'old image')
  write('plutil', '#!/bin/sh\necho 1')
  write('desktop/sparkle.sh', 'echo "$PWD"')
  write('desktop/dmg.sh', 'echo new >target/desktop/Inkplane-1.dmg')
  mkdirSync(join(dir, 'bin'))
  write('bin/generate_keys', '#!/bin/sh\necho 1')
  write('bin/generate_appcast', '#!/bin/sh\nexit 42')
  const run = () => spawnSync('sh', ['desktop/release.sh'], { cwd: dir, env: { PATH: dir + ':/usr/bin:/bin' } }).status
  assert.equal(run(), 42)
  const read = name => readFileSync(join(dir, release, name), 'utf8').trim()
  assert.equal(read('appcast.xml'), 'old feed')
  assert.equal(read('Inkplane-1.dmg'), 'old image')
  write('bin/generate_appcast', '#!/bin/sh\nfor dest do :; done\necho feed >"$dest/appcast.xml"')
  assert.equal(run(), 0)
  assert.deepEqual([read('appcast.xml'), read('Inkplane-1.dmg')], ['feed', 'new'])
})
