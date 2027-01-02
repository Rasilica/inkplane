// A window without a page: the engine behind the calls of the page's worker.
import assert from 'node:assert/strict'
import { engine } from './engine.mjs'

/** What the worker does for the page. */
export async function windowOf() {
  const { ask, share: step, load } = await engine()
  return async (name, args) => {
    if (name === 'share') return step(args.name, args.data)
    if (name === 'share_receive') {
      const all = { note: { events: [] }, messages: [] }
      for (const message of args.messages) {
        const { note, messages } = step('receive', message)
        all.note = { ...all.note, ...note, events: [...all.note.events, ...note.events] }
        all.messages.push(...messages)
      }
      return all
    }
    if (name === 'share_load') {
      const [data, base] = await Promise.all((args.over ? [args.over, args.from] : [args.from]).map(async file => new Uint8Array(await file.arrayBuffer())))
      return load(data, args.seq, base)
    }
    return ask(name, args)
  }
}

export const until = async (check, what) => {
  for (let i = 0; i < 400; i++) { if (await check()) return; await new Promise(done => setTimeout(done, 10)) }
  assert.fail('waited in vain until ' + what)
}

