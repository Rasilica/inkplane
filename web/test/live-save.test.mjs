// The disk and the room can differ. Run the page against the real local CLI.
import assert from 'node:assert/strict'
import { spawn } from 'node:child_process'
import { once } from 'node:events'
import { existsSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import test from 'node:test'
import { fileURLToPath } from 'node:url'
import { load } from './modules.mjs'
import { openWindow, send } from './page.mjs'
import { until } from './window.mjs'
import { engine } from './engine.mjs'
import { share } from '../app/share.js'

const program = fileURLToPath(new URL('../../engine/target/release/inkplane', import.meta.url))

test('a live window waits for the disk and lets the user save a copy after a conflict', { skip: !existsSync(program) && 'the program is not built', timeout: 20000 }, async () => {
  const folder = mkdtempSync(join(tmpdir(), 'inkplane-disk-')), target = join(folder, 'design.inkplane')
  const page = join(folder, 'window.html'), realFetch = globalThis.fetch
  writeFileSync(page, '<!--HOSTED-->')
  const server = spawn(program, ['live', target, '--window', page])
  let live
  try {
    const address = String((await once(server.stdout, 'data'))[0]).split('\n')[0]
    const hosted = JSON.parse((await (await fetch(address)).text()).match(/id="hosted">(.*?)<\/script>/)[1])
    globalThis.fetch = async (path, options) => {
      const answer = await realFetch(new URL(path, address), options)
      answer.blob = async () => new Blob([await answer.arrayBuffer()])
      return answer
    }
    const w = await openWindow({ hosted, location: new URL(address) })
    const { file, isChanged, saveDocument } = await load('files')
    live = file.live
    const kept = w.$('kept')
    writeFileSync(target, 'external')
    const { id } = await w.ask('create_node', { type: 'RECTANGLE', name: '첫 변경' })
    await until(() => live.now.isJoined && live.now.isSettled, 'the room received the edit')
    assert.equal(isChanged(), true, 'the room is ahead of disk')
    assert.notEqual(kept.textContent, '저장됨')
    await until(() => kept.textContent === '자동 저장 실패', 'the conflict is visible')
    assert.equal(readFileSync(target, 'utf8'), 'external')
    assert.equal(send(globalThis.view, 'beforeunload'), false)
    let offered = false
    globalThis.showSaveFilePicker = async () => { offered = true; return null }
    await saveDocument()
    assert.equal(offered, true, 'Save offers a copy')
    assert.equal(isChanged(), true)

    let copy
    globalThis.showSaveFilePicker = async () => ({
      name: 'recovered.inkplane',
      createWritable: async () => ({ async write(blob) { copy = new Uint8Array(await blob.arrayBuffer()) }, async close() {} }),
      getFile: async () => ({ lastModified: 1 }),
    })
    await saveDocument()
    const reader = await engine()
    reader.open(copy)
    assert.equal(reader.ask('get_node', { id }).name, '첫 변경')
    assert.equal(readFileSync(target, 'utf8'), 'external')
    assert.equal(isChanged(), true, 'the server still has no copy on disk')

    rmSync(target)
    await w.ask('update_node', { id, set: { name: '다음 변경' } })
    await until(() => kept.textContent === '저장됨', 'the retry reached disk')
    assert.equal(isChanged(), false)
    assert.equal(send(globalThis.view, 'beforeunload'), true)
    reader.open(readFileSync(target))
    assert.equal(reader.ask('get_node', { id }).name, '다음 변경')
    assert.deepEqual(w.errors, [])
  } finally {
    live?.close()
    globalThis.fetch = realFetch
    delete globalThis.showSaveFilePicker
    server.kill()
    rmSync(folder, { recursive: true })
  }
})

test('a reconnect cannot acknowledge an offline edit before collection', async () => {
  const link = { close() {} }
  const ask = async (_, { name }) => ({
    messages: [],
    note: { isJoined: false, isSettled: true, seq: 4, events: [{ kind: name }] },
  })
  const live = share({ ask, disk: true, dial: () => link, tell() {} })
  live.open()
  live.changed()
  link.onopen()
  link.ondisk('4')
  await until(() => live.now.seq === 4, 'got the hello response')
  assert.equal(live.isSaved, false)
  live.close()
})

test.after(() => setTimeout(() => process.exit(process.exitCode ?? 0), 50))
