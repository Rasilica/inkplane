import test from 'node:test'
import assert from 'node:assert/strict'
import { execFileSync, spawnSync } from 'node:child_process'
import { mkdtempSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { fileURLToPath } from 'node:url'

test('release review checks intermediate commits without printing private data', t => {
  const cwd = mkdtempSync(join(tmpdir(), 'release-'))
  t.after(() => rmSync(cwd, { recursive: true, force: true }))
  const git = (...args) => execFileSync('git', args, { cwd })
  const check = () => spawnSync(process.execPath, [fileURLToPath(new URL('../privacy.mjs', import.meta.url))], { cwd, encoding: 'utf8' })
  git('init', '-q')
  git('config', 'user.name', 'Test')
  git('config', 'user.email', 'test@localhost')
  const commit = () => git('commit', '-qm', 'fixture', '--allow-empty')
  commit()
  git('update-ref', 'refs/remotes/origin/main', 'HEAD')
  commit()
  assert.equal(check().status, 0)
  const email = ['private', 'example.org'].join('@')
  for (const [file, data, author] of [['notes', email, false], ['backup.db', 'data', false], ['.inkplane-1-0.part', 'bytes', false], ['client.inkplane', 'bytes', false], ['clean', 'ok', true]]) {
    if (author) git('config', 'user.email', email)
    writeFileSync(join(cwd, file), data)
    git('add', file)
    commit()
    git('rm', '-q', file)
    commit()
    const result = check()
    assert.equal(result.status, 1)
    assert.ok(!result.stderr.includes(email))
    git('update-ref', 'refs/remotes/origin/main', 'HEAD')
  }
})
