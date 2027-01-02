import test from 'node:test'
import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'

for (const dir of ['fig', 'engine']) {
  test(dir + ' uses reviewed archive dependencies', () => {
    const lock = readFileSync(new URL('../../' + dir + '/Cargo.lock', import.meta.url), 'utf8')
    for (const [name, version] of [['ruzstd', '0.9.1'], ['zip', '9.10.1']]) {
      const versions = [...lock.matchAll(/^name = "(ruzstd|zip)"\nversion = "([^"]+)"/gm)]
      assert.deepEqual(versions.filter(m => m[1] === name).map(m => m[2]), [version], name)
    }
  })
}
