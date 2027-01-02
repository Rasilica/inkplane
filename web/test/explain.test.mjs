import assert from 'node:assert/strict'
import { readdirSync, readFileSync } from 'node:fs'
import test from 'node:test'
import { explain } from '../app/explain.js'

test('errors of the engine are told in Korean', () => {
  assert.equal(explain('nothing is selected'), '먼저 레이어를 선택해 주세요.')
  assert.equal(explain('layer 1:2 (Box (a)) was changed meanwhile; read it again and repeat the change'), '작업하는 동안 ‘Box (a)’ 레이어가 바뀌었습니다. 다시 시도해 주세요.')
  assert.equal(explain('command 2 (group): nothing is selected'), '먼저 레이어를 선택해 주세요.')
  assert.equal(explain('something new'), 'something new')
  assert.equal(explain('cannot open the file: this is not a .fig file'), 'Figma 또는 Inkplane 문서가 아닙니다.')
  assert.equal(explain('cannot open the file: something new'), '파일이 손상되었거나 지원하지 않는 형식이라서 열 수 없습니다. (something new)')
})

test('every text in the list is one the engine or the window says', () => {
  const root = new URL('../../', import.meta.url), sources = []
  const read = folder => { for (const entry of readdirSync(folder, { withFileTypes: true })) { const url = new URL(entry.name + (entry.isDirectory() ? '/' : ''), folder); if (entry.isDirectory()) read(url); else if (/\.(rs|js)$/.test(entry.name) && entry.name !== 'explain.js') sources.push(readFileSync(url, 'utf8')) } }
  read(new URL('engine/src/', root))
  read(new URL('web/app/', root))
  read(new URL('web/sandbox/', root))
  const said = sources.join('\n').replace(/\$\{[^{}]*\}/g, '{}').replace(/\{[A-Za-z_.]*\}/g, '{}')
  const list = readFileSync(new URL('web/app/explain.js', root), 'utf8').match(/`\n([^`]*)`/)[1].trim().split('\n').map(line => line.split(' = ')[0])
  // The last one is said by the server of a team.
  const strange = list.filter(text => !said.includes(text) && !['there is nothing to undo', 'there is nothing to redo', 'you have no access to this document'].includes(text) && !/^(a link|this is not a document)/.test(text))
  assert.deepEqual(strange, [])
})
