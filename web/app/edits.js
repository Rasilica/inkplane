// Changing the selected layers from the panels.
import { ask, latest, state } from './link.js'
import { queue } from './pointer.js'
import { styleText, typing } from './text.js'

/** Set properties of the selected layers as one step. */
export const change = (set, ids = state.selection) => queue(() => ask('update_node', { ids, set }))

// Commands that leave other layers than the ones they were given; those get selected.
const MAKES = new Set(['group', 'frame_selection', 'ungroup', 'boolean', 'mask', 'flatten', 'outline_stroke', 'vectorize', 'duplicate_node', 'create_component', 'combine_variants', 'create_instance', 'detach_instance', 'create_spec', 'create_mind_map'])
export const run = (name, args) => queue(async () => {
  const made = await ask(name, args)
  if (!MAKES.has(name)) return made
  const ids = made.ids ?? [made.id]
  if (ids[0]) await ask('set_selection', { ids })
  return made
})

/** Text properties go to the selected characters while typing. */
export function changeText(set) {
  if (typing() && !('textAlignHorizontal' in set) && !('textAlignVertical' in set) && !('textAutoResize' in set) && !('listType' in set)) return styleText(set)
  return change(set)
}

/** A change that follows a slider or the pointer and becomes one step. */
export function live(ids = [...state.selection]) {
  let begun = false
  // While typing a gesture is open already, and the text takes the change at the end.
  const send = latest(set => ask('update_node', { ids, set }))
  let last = null
  return {
    set(set) {
      if (typing()) { last = set; return }
      if (!begun) { begun = true; queue(() => ask('gesture')) }
      queue(() => { send(set) })
    },
    end(keep = true) {
      if (typing()) { if (last && keep) changeText(last); return }
      if (!begun) return
      begun = false
      return queue(async () => { await send.rest(); await ask('gesture_end', { keep }) })
    },
  }
}

export let isLive = false
export const setLive = on => { isLive = on }
