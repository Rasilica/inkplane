// Values as Figma's plugins know them, and as the engine does.

/** Stands for several values at once. */
export const mixed = Symbol('figma.mixed')

const channel = (hex, at) => parseInt(hex.slice(at, at + 2), 16) / 255
/** {r, g, b, a} of #RRGGBB or #RRGGBBAA. */
export const rgba = hex => ({ r: channel(hex, 1), g: channel(hex, 3), b: channel(hex, 5), a: hex.length > 7 ? channel(hex, 7) : 1 })
export const rgb = hex => { const { r, g, b } = rgba(hex); return { r, g, b } }

const alias = id => ({ type: 'VARIABLE_ALIAS', id })
const defined = object => Object.fromEntries(Object.entries(object).filter(([, value]) => value !== undefined))
const rows = ([a, c, e, b, d, f]) => [[a, c, e], [b, d, f]]
export const IDENTITY = [[1, 0, 0], [0, 1, 0]]

// ── Paints ───────────────────────────────────────────────────────────────

export function paintOut({ type, visible = true, opacity = 1, blendMode = 'NORMAL', color, stops, transform, image, scaleMode, scale, rotation, filters, variable }) {
  const base = { type, visible, opacity, blendMode }
  if (type === 'SOLID') return { ...base, color: rgb(color), boundVariables: variable ? { color: alias(variable) } : {} }
  if (stops) {
    const stop = s => ({ position: s.position, color: rgba(s.color), boundVariables: s.variable ? { color: alias(s.variable) } : {} })
    return { ...base, gradientStops: stops.map(stop), gradientTransform: transform ? rows(transform) : IDENTITY }
  }
  if (!image) return base
  return defined({ ...base, scaleMode, imageHash: image, filters: filters ?? {}, imageTransform: scaleMode === 'CROP' ? transform ? rows(transform) : IDENTITY : undefined, scalingFactor: scaleMode === 'TILE' ? scale ?? 1 : undefined, rotation: scaleMode === 'CROP' ? undefined : rotation ?? 0 })
}

export function paintIn(paint) {
  const { type, visible, opacity, blendMode, color, boundVariables, gradientStops, gradientTransform, scaleMode, imageHash, imageTransform, scalingFactor, rotation, filters } = paint
  const base = { type, visible, opacity, blendMode }
  if (type === 'SOLID') return defined({ ...base, color: color && { r: color.r, g: color.g, b: color.b }, variable: boundVariables?.color?.id })
  if (gradientStops) {
    const stop = s => defined({ position: s.position, color: s.color, variable: s.boundVariables?.color?.id })
    return defined({ ...base, stops: gradientStops.map(stop), transform: gradientTransform?.flat() })
  }
  if (type === 'IMAGE') return defined({ ...base, image: imageHash ?? undefined, scaleMode, transform: scaleMode === 'CROP' ? imageTransform?.flat() : undefined, scale: scalingFactor, rotation, filters })
  throw Error(`a paint of the type ${type} cannot be set here`)
}

export const paintsOut = list => (list ?? []).map(paintOut)
export function paintsIn(list) {
  if (!Array.isArray(list)) throw TypeError('paints have to be a list')
  return list.map(paintIn)
}

// ── Effects and layout guides ────────────────────────────────────────────

export function effectOut({ origin, type, color, variable, visible = true, blendMode, showShadowBehindNode, blurType, ...rest }) {
  const isShadow = type.endsWith('SHADOW'), bound = variable ? { color: alias(variable) } : {}
  return defined({ type, visible, ...rest, color: color && rgba(color), blendMode: isShadow ? blendMode ?? 'NORMAL' : blendMode, showShadowBehindNode: type === 'DROP_SHADOW' ? showShadowBehindNode ?? false : undefined, blurType: type.endsWith('BLUR') ? blurType ?? 'NORMAL' : undefined, secondaryColor: rest.secondaryColor && rgba(rest.secondaryColor), boundVariables: bound })
}

export function effectsIn(list) {
  if (!Array.isArray(list)) throw TypeError('effects have to be a list')
  return list.map(({ boundVariables, ...effect }) => defined({ ...effect, variable: boundVariables?.color?.id }))
}

export const guideOut = ({ origin, visible = true, color, count, ...rest }) => defined({ ...rest, visible, color: rgba(color), count: count === 'AUTO' ? Infinity : count, ...rest.pattern === 'GRID' ? {} : { offset: rest.offset ?? 0 } })
export const guideIn = ({ boundVariables, count, ...rest }) => defined({ ...rest, count: count === Infinity ? 'AUTO' : count })

// ── Text ─────────────────────────────────────────────────────────────────

export const lineHeightOut = value => value === undefined || value === 'AUTO' ? { unit: 'AUTO' } : spacingOut(value)
export const spacingOut = value => typeof value === 'string' ? { unit: 'PERCENT', value: parseFloat(value) } : { unit: typeof value === 'number' ? 'PIXELS' : 'PERCENT', value: value ?? 0 }
export function lengthIn(given) {
  if (typeof given === 'number') return given
  if (given?.unit === 'AUTO') return 'AUTO'
  if (!['PIXELS', 'PERCENT'].includes(given?.unit) || !Number.isFinite(given.value)) throw TypeError('a length has to be {unit, value}')
  return given.unit === 'PERCENT' ? given.value + '%' : given.value
}

// ── Prototypes ───────────────────────────────────────────────────────────

const TRIGGERS = { DRAG: 'ON_DRAG' }, EASINGS = { OUT_CUBIC: 'EASE_OUT', IN_CUBIC: 'EASE_IN', INOUT_CUBIC: 'EASE_IN_AND_OUT', LINEAR: 'LINEAR', IN_BACK_CUBIC: 'EASE_IN_BACK', OUT_BACK_CUBIC: 'EASE_OUT_BACK', INOUT_BACK_CUBIC: 'EASE_IN_AND_OUT_BACK', GENTLE_SPRING: 'GENTLE' }
const NAVIGATIONS = { SWAP_STATE: 'CHANGE_TO' }
const back = (names, name) => Object.keys(names).find(key => names[key] === name) ?? name
// Moves are one word in the engine: PUSH_FROM_LEFT is a push to the right edge's other side.
const MOVES = { MOVE_IN: 'MOVE_FROM_', MOVE_OUT: 'MOVE_OUT_TO_', PUSH: 'PUSH_FROM_', SLIDE_IN: 'SLIDE_FROM_' }
const ACROSS = { LEFT: 'RIGHT', RIGHT: 'LEFT', TOP: 'BOTTOM', BOTTOM: 'TOP' }
// Figma names where a screen moves to; the engine where it comes from, or where it leaves to.
const turned = (kind, side) => kind === 'MOVE_OUT' ? side : ACROSS[side]

function transitionOut({ transition, duration = 0, easing = 'OUT_CUBIC' }) {
  if (!transition) return null
  const base = { easing: { type: EASINGS[easing] ?? easing }, duration }
  for (const [type, prefix] of Object.entries(MOVES)) if (transition.startsWith(prefix)) return { type, direction: turned(type, transition.slice(prefix.length)), matchLayers: false, ...base }
  return { type: transition, ...base }
}

function transitionIn(given) {
  if (!given) return {}
  const { type, direction, duration = 0.3, easing } = given
  return { transition: MOVES[type] ? MOVES[type] + turned(type, direction) : type, duration, easing: back(EASINGS, easing?.type ?? 'EASE_OUT') }
}

export function reactionOut(given) {
  const { trigger, action, target, navigation, url, delay } = given
  const does = action === 'INTERNAL_NODE' ? { type: 'NODE', destinationId: target ?? null, navigation: NAVIGATIONS[navigation] ?? navigation ?? 'NAVIGATE', transition: transitionOut(given), preserveScrollPosition: false }
    : action === 'URL' ? { type: 'URL', url: url ?? '' } : { type: action }
  const actions = action === 'NONE' ? [] : [does]
  return { trigger: defined({ type: TRIGGERS[trigger] ?? trigger, timeout: trigger === 'AFTER_TIMEOUT' ? delay ?? 0 : undefined, delay: trigger.startsWith('MOUSE') ? delay ?? 0 : undefined }), actions, action: actions[0] }
}

/** One for each action, as the engine keeps them. */
export function reactionsIn(list) {
  return list.flatMap(({ trigger, actions, action }) => (actions ?? [action]).filter(Boolean).map(does => {
    const on = { trigger: back(TRIGGERS, trigger?.type ?? 'ON_CLICK'), delay: trigger?.timeout ?? trigger?.delay ?? 0 }
    if (does.type === 'URL') return { ...on, action: 'URL', url: does.url }
    if (does.type !== 'NODE') return { ...on, action: does.type }
    return defined({ ...on, action: 'INTERNAL_NODE', target: does.destinationId ?? undefined, navigation: back(NAVIGATIONS, does.navigation ?? 'NAVIGATE'), ...transitionIn(does.transition) })
  }))
}

// ── Variables ────────────────────────────────────────────────────────────

export function variableOut(value) {
  if (typeof value === 'string' && /^#([0-9A-F]{6}|[0-9A-F]{8})$/.test(value)) return rgba(value)
  if (value?.alias) return alias(value.alias)
  // What a formula gives.
  return value?.formula !== undefined ? variableOut(value.value) : value
}
export const variableIn = value => value?.type === 'VARIABLE_ALIAS' ? { alias: value.id } : value

/** Values of two readings are the same. */
export const same = (a, b) => a === b || JSON.stringify(a) === JSON.stringify(b)
