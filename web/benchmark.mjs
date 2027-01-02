// Opening, drawing and saving a real file in WASM. Prints numbers only. node web/benchmark.mjs FILE
import { engine } from './test/engine.mjs'
import { readFileSync } from 'node:fs'
const MB = n => +(n / 1048576).toFixed(1), data = readFileSync(process.argv[2])
const e = await engine(), out = { fileMB: MB(data.length), baseMB: MB(e.memory()) }
const clock = (name, f) => { const t = performance.now(), r = f(); out[name] = +(performance.now() - t).toFixed(1); return r }
clock('openMs', () => e.open(data)); out.openMB = MB(e.memory())
const pages = e.ask('get_document').pages; out.pages = pages.length
if (!pages.length) throw Error("No pages to measure")
const shots = pages.map(p => {
  const t = performance.now(); e.ask('set_page', { id: p.id })
  const b = e.ask('page_box'), box = Array.isArray(b) ? b : b?.box; if (!box) return
  const z = Math.min(1440 / box[2], 900 / box[3], 1)
  const draw = () => { const t = performance.now(); e.call('draw', '', z, box[0], box[1], 1440, 900); return performance.now() - t }
  const first = draw(), a = [1, 2, 3, 4, 5].map(draw).sort((x, y) => x - y)
  return [performance.now() - t, first, a[2]]
}).filter(Boolean)
if (!shots.length) throw Error("No visible pages to measure")
out.firstDrawMs = +Math.max(...shots.map(s => s[1])).toFixed(1); out.againDrawMs = +Math.max(...shots.map(s => s[2])).toFixed(1); out.drawnMB = MB(e.memory())
const id = e.ask('create_node', { type: 'RECTANGLE', x: 0, y: 0, width: 10, height: 10 }).id
out.moveMs = +[...Array(21)].map((_, i) => { const t = performance.now(); e.ask('update_node', { id, set: { x: i } }); return performance.now() - t }).sort((a, b) => a - b)[10].toFixed(2)
clock('saveMs', () => out.savedMB = MB(e.save().length)); out.endMB = MB(e.memory())
console.log(JSON.stringify(out))
