// An installed app gets a newer one from a server on this computer and is replaced when it is quit.
// node desktop/test/update.mjs [folder to install in]: needs target/desktop/Inkplane.app, and opens its window a few times.
import assert from 'node:assert/strict'
import { execFileSync as run } from 'node:child_process'
import { generateKeyPairSync } from 'node:crypto'
import { copyFileSync, createReadStream, existsSync, mkdirSync, mkdtempSync, rmSync, symlinkSync, writeFileSync } from 'node:fs'
import { createServer } from 'node:http'
import { homedir, tmpdir } from 'node:os'
import { basename, join } from 'node:path'

const ID = 'dev.inkplane.update-test', IMAGE = 'Inkplane-0.4.2.dmg', built = 'target/desktop/Inkplane.app'
const text = (...command) => run(command[0], command.slice(1), { encoding: 'utf8', stdio: ['ignore', 'pipe', 'pipe'] }).trim()
const pause = seconds => new Promise(done => setTimeout(done, seconds * 1000))
const until = async (what, holds, seconds = 60) => { for (let i = 0; i < seconds * 4; i++) { if (holds()) return; await pause(.25) } throw Error(`waited in vain: ${what}`) }

const sparkle = text('sh', 'desktop/sparkle.sh'), root = mkdtempSync(join(tmpdir(), 'inkplane-update-'))
const installs = process.argv[2] ?? join(root, 'installed'), app = join(installs, 'Inkplane Update Test.app')
// What is there already is not ours to remove at the end.
assert.ok(!existsSync(app), 'the place of the test app is free')
const keyPair = name => {
  const { publicKey, privateKey } = generateKeyPairSync('ed25519'), secret = join(root, name)
  writeFileSync(secret, Buffer.from(privateKey.export({ format: 'jwk' }).d, 'base64url').toString('base64'), { mode: 0o600 })
  return { secret, open: Buffer.from(publicKey.export({ format: 'jwk' }).x, 'base64url').toString('base64') }
}
const ours = keyPair('ours'), theirs = keyPair('theirs')
const version = () => text('plutil', '-extract', 'CFBundleVersion', 'raw', join(app, 'Contents/Info.plist'))

/** The built app as another version, with an address and a key of this test. */
function make(at, number, feed, key) {
  rmSync(at, { recursive: true, force: true })
  run('ditto', [number === '0.4.1' ? process.env.INKPLANE_PREVIOUS_APP ?? built : built, at])
  const plist = join(at, 'Contents/Info.plist')
  for (const [name, value] of Object.entries({ CFBundleIdentifier: ID, CFBundleName: 'Inkplane Update Test', CFBundleDisplayName: 'Inkplane Update Test', CFBundleVersion: number, CFBundleShortVersionString: number, SUPublicEDKey: key })) run('plutil', ['-replace', name, '-string', value, plist])
  try { run('plutil', ['-remove', 'SUFeedURL', plist], { stdio: 'ignore' }) } catch { /* a local build has none */ }
  run('plutil', ['-insert', 'SUFeedURL', '-string', feed, plist])
  run('codesign', ['--force', '--options', 'runtime', '--entitlements', 'desktop/Inkplane.entitlements', '--sign', '-', at], { stdio: 'ignore' })
}

/** The processes of the test app: how many run, or ask them to quit as a person does. */
const apps = (act = '') => Number(text('osascript', '-l', 'JavaScript', '-e', `ObjC.import('AppKit'); const all = $.NSRunningApplication.runningApplicationsWithBundleIdentifier('${ID}').js; all.forEach(one => { ${act} }); all.length`))
const quit = async () => { apps('one.terminate'); await until('the app quits', () => apps() === 0) }
const forget = () => {
  try { run('defaults', ['delete', ID], { stdio: 'ignore' }) } catch { /* nothing was kept */ }
  for (const part of ['Caches', 'WebKit', 'HTTPStorages']) rmSync(join(homedir(), 'Library', part, ID), { recursive: true, force: true })
  rmSync(join(homedir(), 'Library/Preferences', ID + '.plist'), { force: true })
  rmSync(join(homedir(), 'Library/Saved Application State', ID + '.savedState'), { recursive: true, force: true })
}

const asked = [], shelf = { at: '' }
const server = createServer(({ url, headers }, answer) => {
  const path = join(shelf.at, basename(new URL(url, 'http://localhost').pathname))
  asked.push({ path: basename(path), agent: headers['user-agent'] })
  if (!existsSync(path)) { answer.writeHead(404).end(); return }
  createReadStream(path).pipe(answer.writeHead(200))
})
await new Promise(done => server.listen(0, '127.0.0.1', done))
const address = `http://127.0.0.1:${server.address().port}/`, feed = address + 'appcast.xml'

/** A shelf with version 2 in a disk image as `dmg.sh` makes it, signed with a key. */
function offer(name, key) {
  const at = join(root, name), stage = join(root, name + '-image')
  mkdirSync(at); mkdirSync(stage)
  make(join(stage, 'Inkplane Update Test.app'), '0.4.2', feed, key.open)
  symlinkSync('/Applications', join(stage, 'Applications'))
  run('hdiutil', ['create', '-quiet', '-fs', 'HFS+', '-volname', 'Inkplane Update Test', '-srcfolder', stage, '-format', 'UDZO', join(at, IMAGE)], { stdio: 'ignore' })
  run(join(sparkle, 'bin/generate_appcast'), ['--ed-key-file', key.secret, '--maximum-deltas', '0', '--download-url-prefix', address, at], { stdio: 'pipe' })
  return at
}

try {
  mkdirSync(installs, { recursive: true })
  const good = offer('good', ours), bad = offer('bad', theirs)
  forget()

  make(app, '0.4.1', feed, ours.open)
  const mixed = join(root, 'mixed')
  mkdirSync(mixed)
  copyFileSync(join(good, 'appcast.xml'), join(mixed, 'appcast.xml'))
  copyFileSync(join(bad, IMAGE), join(mixed, IMAGE))
  // A list of somebody else is not even followed, and a file that was put in the place of ours is not opened.
  for (const [at, last, what] of [[bad, 'appcast.xml', 'a list signed by somebody else'], [mixed, IMAGE, 'another file under our list']]) {
    forget()
    asked.length = 0
    shelf.at = at
    run('open', ['-g', app])
    await until('the app asks for ' + last, () => asked.some(one => one.path === last))
    await pause(8)
    await quit()
    await pause(3)
    assert.deepEqual([version(), asked.at(-1).path], ['0.4.1', last], what)
    console.log(what + ': refused')
  }

  forget()
  asked.length = 0
  shelf.at = good
  run('open', ['-g', app])
  await until('the new version is fetched', () => asked.some(one => one.path === IMAGE))
  await pause(8)
  assert.equal(version(), '0.4.1', 'nothing is replaced while it runs')
  await quit()
  await until('the app is replaced', () => version() === '0.4.2')
  run('codesign', ['--verify', '--deep', '--strict', app])
  await pause(1)
  assert.equal(apps(), 0, 'it stays closed')
  run('open', ['-g', app])
  await until('the new version opens', () => apps() === 1)
  await pause(3)
  assert.equal(apps(), 1, 'and it stays open')
  await quit()
  console.log('signed by us: 0.4.1 became 0.4.2 and opens;', asked[0].agent)
} finally {
  if (apps()) apps('one.forceTerminate')
  server.close()
  rmSync(app, { recursive: true, force: true })
  rmSync(root, { recursive: true, force: true })
  forget()
}
