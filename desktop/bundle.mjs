// Add only the desktop adapter, keeping the editor and its fonts byte for byte.
import { readFileSync, writeFileSync } from 'node:fs'
import assert from 'node:assert/strict'

const [, , input, output] = process.argv
const source = readFileSync(input, 'utf8')
const boot = '<script type="module">import \'main\'</script>'
assert.equal(source.split(boot).length, 2, 'unrecognized editor bundle')
const read = name => readFileSync(new URL(name, import.meta.url), 'utf8')
const js = read('bridge.mjs') + '\n' + read('attach.mjs')
assert.doesNotMatch(js, /<\/script/i)
writeFileSync(output, source.replace(boot, () => boot + '\n<script type="module">' + js + '</script>'))
