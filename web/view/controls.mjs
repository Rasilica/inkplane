// Deliberately build new commands. Never pass a parent's message directly to the worker.
export function command(event, parent, origin) {
  if (!parent || event.source !== parent || origin === 'null' || event.origin !== origin) return null
  const data = event.data
  switch (data?.type) {
    case 'inkplane:open': {
      const file = data.file instanceof ArrayBuffer ? new Blob([data.file]) : data.file
      return file instanceof Blob && file.size > 0 ? { type: 'open', file } : null
    }
    case 'inkplane:page':
      return Number.isInteger(data.index) && data.index >= 0 && data.index < 2 ** 32 ? { type: 'page', index: data.index } : null
    case 'inkplane:zoom':
      return Number.isFinite(data.scale) && data.scale >= 0.0001 && data.scale <= 128 ? { type: 'zoom', scale: data.scale } : null
    case 'inkplane:fit': return { type: 'fit' }
    default: return null
  }
}

export function raster(w, h, density) {
  const ratio = Math.min(density, 4, 4096 / Math.max(w, h), Math.sqrt(4194304 / (w * h)))
  return { width: Math.max(1, Math.floor(w * ratio)), height: Math.max(1, Math.floor(h * ratio)), ratio }
}
