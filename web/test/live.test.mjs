// `inkplane live` with the code of the page: two windows edit, and the file follows.
import assert from 'node:assert/strict'
import { spawn } from 'node:child_process'
import { existsSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import test from 'node:test'
import { fileURLToPath } from 'node:url'
import { engine } from './engine.mjs'
import { until, windowOf } from './window.mjs'
import { linkSocket, share } from '../app/share.js'

const program = fileURLToPath(new URL('../../engine/target/release/inkplane', import.meta.url))

test('windows of one file edit it together and it is saved', { skip: !existsSync(program) && 'the program is not built' }, async () => {
  const folder = mkdtempSync(join(tmpdir(), 'inkplane-live-')), file = join(folder, 'plan.inkplane')
  writeFileSync(join(folder, 'window.html'), '<!--HOSTED-->')
  const server = spawn(program, ['live', file, '--window', join(folder, 'window.html')])
  try {
    const address = await new Promise((done, fail) => { server.stdout.once('data', data => done(String(data).split('\n')[0])); server.stderr.once('data', data => fail(Error(String(data)))) })
    const hosted = JSON.parse((await (await fetch(address)).text()).match(/id="hosted">(.*?)<\/script>/)[1])
    assert.equal(hosted.name, 'plan')
    const load = async () => { const answer = await fetch(new URL(hosted.file, address)); return { seq: Number(answer.headers.get('x-seq')), from: await answer.blob() } }
    const open = async (name, client) => {
      const ask = await windowOf(), url = new URL(hosted.socket, address)
      url.protocol = 'ws'
      url.searchParams.set('name', name)
      url.searchParams.set('disk', '1')
      await ask('share', { name: 'start', data: { client } })
      const live = share({ ask, load, disk: true, dial: () => linkSocket(url), tell() {} })
      live.open()
      await until(() => live.now.isJoined, name + ' is in')
      return { ask, live }
    }
    const [one, two] = [await open('민지', 11), await open('Ben', 12)]
    await until(() => one.live.now.people.length === 1, 'they see each other')
    assert.deepEqual([one.live.now.people[0].name, two.live.now.people[0].name], ['Ben', '민지'])

    const { id } = await one.ask('create_node', { type: 'TEXT', name: 'Title', characters: '안녕하세요' })
    one.live.changed()
    await until(async () => (await two.ask('query_nodes', { name: 'Title' })).nodes.length === 1, 'the text arrives')
    await two.ask('update_node', { id, set: { characters: '반갑습니다' } })
    two.live.changed()
    await until(() => two.live.now.isSettled, 'the room acknowledged the change')
    await until(() => one.live.isSaved && two.live.isSaved && existsSync(file), 'both windows know the file is there')
    const reader = await engine()
    await until(() => { reader.open(readFileSync(file)); return reader.ask('query_nodes', { name: 'Title', full: true }).nodes[0]?.characters === '반갑습니다' }, 'the file has the last text')

    // Stopping the program keeps what was just done.
    await two.ask('update_node', { id, set: { x: 77 } })
    two.live.changed()
    await until(() => two.live.now.isSettled, 'the move is confirmed')
    server.kill('SIGINT')
    await new Promise(done => server.once('exit', done))
    reader.open(readFileSync(file))
    assert.equal(reader.ask('query_nodes', { name: 'Title', full: true }).nodes[0].x, 77)
    one.live.close()
    two.live.close()
  } finally { server.kill(); rmSync(folder, { recursive: true }) }
})
