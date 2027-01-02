// Scripts for Figma's plugin API, run beside the window on a copy of its document.
import assert from 'node:assert/strict'
import test from 'node:test'
import { handsOf } from './hands.mjs'
import { load } from './modules.mjs'
import { openWindow, send, wait } from './page.mjs'
import { MemoryFile } from './worker.mjs'

const asked = { files: () => [] }
const w = await openWindow({ files: accept => asked.files(accept) }), { ask, state, page } = w
const { settle, button, calm } = await handsOf(w)
const { commandNamed } = await load('keys'), { runScript } = await load('scripts')
const box = () => page.querySelector('dialog')
const codeOf = () => box().querySelector('textarea'), nameOf = () => box().querySelector('input'), said = () => box().querySelector('pre').textContent
const write = (el, value) => { el.value = value; send(el, 'input', {}) }
/** Press the button and wait until it can be pressed for another run. */
async function go() {
  button('실행', box()).click()
  for (let i = 0; i < 400 && (i < 2 || !button('실행', box())); i++) await wait(10)
  await settle()
}

test('a script makes layers in one step, and says what it did', async () => {
  const { undo } = state
  const heard = [], out = await runScript(`
    const frame = figma.createAutoLayout('VERTICAL')
    frame.name = '카드'
    const text = figma.createText()
    await figma.loadFontAsync(text.fontName)
    text.characters = '안녕하세요'
    frame.appendChild(text)
    await new Promise(done => setTimeout(done, 20))
    console.log('made', frame)
    figma.currentPage.selection = [frame]
    figma.viewport.scrollAndZoomIntoView([frame])
    return frame.children.length`, { label: '카드 만들기', hear: (level, text) => heard.push([level, text]) })
  await settle()
  const [id] = state.selection, made = await ask('get_node', { id, depth: 1 })
  assert.deepEqual([out.value, out.changed, made.name, made.layoutMode, made.children[0].characters, state.undo], ['1', 2, '카드', 'VERTICAL', '안녕하세요', undo + 1])
  assert.deepEqual(heard, [['log', `made FRAME "카드" (${id})`]])
  await ask('undo')
  assert.equal((await ask('query_nodes', { name: '카드' })).total, 0)
  calm('a script')
})

test('what a script changes is joined with what was changed meanwhile', async () => {
  const { id } = await ask('create_node', { type: 'RECTANGLE', name: '상자', x: 0, y: 0, width: 50, height: 50 })
  const running = runScript(`const box = figma.currentPage.findOne(n => n.name === '상자')
    await new Promise(done => setTimeout(done, 60))
    box.resize(80, 50)
    return figma.currentPage.children.length`)
  await wait(30)
  await ask('update_node', { id, set: { x: 400 } })
  const { changed } = await running, now = await ask('get_node', { id })
  assert.deepEqual([changed, now.x, now.width], [1, 400, 80])
})

test('a script that fails or is stopped leaves the document as it was', async () => {
  const before = JSON.stringify(await ask('get_document')), { version } = state
  const fails = code => runScript(code).then(() => assert.fail('it went through'), error => error.message)
  assert.match(await fails('const a = figma.createFrame()\na.resize(-1, 4)'), /^line 2: resize needs a width and a height$/)
  assert.match(await fails('figma.createFrame()\n\nconst = 4'), /^line 3: .*SyntaxError/)
  assert.match(await fails('figma.createFrame()\nmissing()'), /^line 2: missing is not defined$/)
  assert.match(await fails('figma.showUI("<b>a</b>")'), /figma.showUI is not available here/)
  const stop = new AbortController(), stopped = runScript('figma.createFrame(); await new Promise(() => {})', { signal: stop.signal })
  setTimeout(() => stop.abort(), 200)
  await assert.rejects(stopped, /멈췄습니다/)
  assert.deepEqual([JSON.stringify(await ask('get_document')), state.version, page.querySelectorAll('iframe').length], [before, version, 0])
})

test('closePlugin ends a script that still waits', async () => {
  const { message } = await runScript('setInterval(() => {}, 5); setTimeout(() => figma.closePlugin("끝"), 30)')
  assert.equal(message, '끝')
})

test('scripts are written, run, kept and loaded in their window', async () => {
  await commandNamed('스크립트 실행…').action()
  write(codeOf(), 'figma.notify("작업 중")\nfigma.createEllipse().name = "점"\nconsole.warn("주의", [1, 2])')
  await go()
  assert.equal(said(), '작업 중\n주의 [1, 2]\n레이어와 스타일 1개를 바꿨습니다. 실행 취소로 한 번에 되돌릴 수 있습니다.\n')
  assert.equal((await ask('query_nodes', { name: '점' })).total, 1)
  button('보관', box()).click()
  assert.equal(w.said.at(-1), '스크립트 이름을 적어 주세요.')
  write(nameOf(), '점 찍기')
  button('보관', box()).click()
  write(nameOf(), '오류')
  write(codeOf(), 'figma.currentPage.appendChild(1)')
  await go()
  assert.match(said(), /^1번째 줄: .*레이어/)
  send(box(), 'close', {})
  // The text written last is there again, and the kept one in the menu.
  await commandNamed('스크립트 실행…').action()
  assert.deepEqual([nameOf().value, codeOf().value], ['오류', 'figma.currentPage.appendChild(1)'])
  const pick = async text => { button('불러오기', box()).click(); await settle(); page.querySelectorAll('.menu button').find(el => el.textContent.startsWith(text)).click(); await settle() }
  await pick('점 찍기')
  assert.match(codeOf().value, /createEllipse/)
  button('보관한 스크립트 지우기', box()).click()
  asked.files = accept => [new MemoryFile(['return 1 + 1'], accept.includes('.js') ? '더하기.js' : 'x')]
  await pick('파일 열기')
  assert.deepEqual([nameOf().value, codeOf().value, JSON.parse(localStorage.getItem('inkplane.scripts')).list], ['더하기', 'return 1 + 1', []])
  send(codeOf(), 'keydown', { key: 'Enter', metaKey: true })
  for (let i = 0; i < 300 && !/끝났습니다/.test(said()); i++) await wait(10)
  assert.equal(said(), '2\n문서를 바꾸지 않고 끝났습니다.\n')
  button('닫기', box()).click()
  calm('the window of scripts')
})
