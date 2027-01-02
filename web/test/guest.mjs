// The other window of invite.test.mjs.
import { handsOf } from './hands.mjs'
import { load } from './modules.mjs'
import { openWindow, wait } from './page.mjs'
import { wire } from './wire.mjs'

const w = await openWindow({}), { $, page, ask } = w
wire(process)
const { button } = await handsOf(w), { openInvite } = await load('invite'), { file } = await load('files')
const does = {
  async answer(code) {
    openInvite()
    const box = page.querySelector('dialog'), field = box.querySelectorAll('textarea').at(-1)
    box.querySelector('input').value = '손님 하나'
    box.querySelector('input').onchange()
    field.value = code
    button('참여', box).click()
    for (let i = 0; i < 100 && !box.querySelectorAll('textarea').some(t => t.readOnly); i++) await wait(20)
    return box.querySelectorAll('textarea').find(t => t.readOnly).value
  },
  draw: name => ask('create_node', { type: 'RECTANGLE', name, width: 10, height: 10 }).then(() => null),
  look: async () => ({ names: (await ask('query_nodes', { type: 'RECTANGLE' })).nodes.map(n => n.name), people: file.live?.now.people.map(p => p.name) ?? null, title: $('title').value, isOpen: !!page.querySelector('dialog'), said: w.said.splice(0), errors: w.errors.splice(0) }),
}
process.on('message', async ({ turn, name, arg }) => { if (turn) process.send({ turn, answer: await does[name](arg).catch(error => ({ error: error.stack })) }) })
process.send({ turn: -1 })
