// What a person does at the window of page.mjs.
import assert from 'node:assert/strict'
import { load } from './modules.mjs'
import { send, wait } from './page.mjs'

export async function handsOf({ $, ask, errors, page, said }) {
  const canvas = $('canvas'), { toScreen } = await load('view'), { queue } = await load('pointer')
  /** Wait for what was begun, and for the panels that follow a moment later. */
  const settle = async () => { for (let i = 0; i < 2; i++) { await queue(() => {}); await wait(45); await ask('state') } }
  const key = (code, more = {}) => send(page.activeElement, 'keydown', { code, key: code.replace(/^Key/, '').toLowerCase(), ...more })
  const point = ([x, y]) => { const [clientX, clientY] = toScreen(x, y); return { clientX, clientY, offsetX: clientX, offsetY: clientY, pointerId: 1, pointerType: 'mouse' } }
  const drag = async (from, to, drop = true, more = {}) => {
    send(canvas, 'pointerdown', { ...point(from), ...more })
    for (const by of [.3, .7, 1]) { send(canvas, 'pointermove', { ...point(from.map((v, i) => v + (to[i] - v) * by)), ...more }); await wait(8) }
    if (drop) send(canvas, 'pointerup', { ...point(to), ...more })
    await settle()
  }
  const click = async (at, more = {}) => { for (const kind of ['pointerdown', 'pointerup']) send(canvas, kind, { ...point(at), ...more }); await settle() }
  const button = (label, within = page.body) => within.querySelectorAll('button').find(b => (b.getAttribute('aria-label') ?? b.textContent) === label)
  const input = (label, within = $('panel')) => within.querySelectorAll('input').find(b => b.getAttribute('aria-label') === label)
  const choose = async (label, value, within = $('panel')) => { const select = within.querySelectorAll('select').find(s => s.getAttribute('aria-label') === label); select.value = select.options.find(o => o.value === value || o.textContent === value).value; send(select, 'change'); await settle() }
  const type = async (el, value) => { el.focus(); el.value = value; send(el, 'input'); send(el, 'keydown', { key: 'Enter' }); send(el, 'change'); el.blur(); await settle() }
  const node = id => ask('get_node', { id })
  const pickItem = async text => { const item = page.querySelector('.menu')?.querySelectorAll('button').find(b => b.firstChild.textContent === text); assert.ok(item, `“${text}” is in the menu`); item.click(); await settle() }
  /** Nothing may go wrong but what the engine refuses, which is said in Korean. */
  const calm = where => {
    const wrong = errors.splice(0).filter(e => !/^(Error|\w+: [a-z])/.test(e) || /^(Type|Reference|Range|Syntax)Error|Cannot read/.test(e)), foreign = said.splice(0).filter(text => !/[가-힣]/.test(text))
    assert.deepEqual([wrong, foreign], [[], []], where)
  }
  return { canvas, settle, key, point, drag, click, button, input, type, choose, node, pickItem, calm }
}
