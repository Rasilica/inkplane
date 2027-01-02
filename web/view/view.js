// Bundled as one module after controls.mjs.
const $ = selector => document.querySelector(selector)
const host = window.parent !== window && /^https?:$/.test(location.protocol) ? window.parent : null
const status = $('#status'), pages = $('#pages'), input = $('#file'), main = $('main')
let canvas = $('canvas'), context, space, worker, loading = false, drawing = false, pending = false
let box, index = 0, scale = 1, cx = 0, cy = 0, fitted = true, drag
const tell = (event, fields) => host?.postMessage({ type: 'inkplane:' + event, ...fields }, location.origin)
const width = () => main.clientWidth, height = () => main.clientHeight

function draw() {
  if (!box || !width() || !height()) return
  pending = true
  if (loading || drawing) return
  drawing = true
  requestAnimationFrame(() => {
    if (loading || !width() || !height()) { drawing = false; return }
    pending = false
    const size = raster(width(), height(), devicePixelRatio), zoom = scale * size.ratio
    worker.postMessage({ type: 'draw', zoom, x: cx - size.width / (2 * zoom), y: cy - size.height / (2 * zoom), ...size })
  })
}

function zoom(to, x = width() / 2, y = height() / 2) {
  if (!box || loading) return
  status.textContent = ''
  const next = Math.min(128, Math.max(0.0001, to))
  cx += (x - width() / 2) * (1 / scale - 1 / next)
  cy += (y - height() / 2) * (1 / scale - 1 / next)
  scale = next
  fitted = false
  $('#scale').textContent = scale < 0.01 ? (scale * 100).toPrecision(2) + '%' : Math.round(scale * 100) + '%'
  draw()
}

function fit() {
  if (!box || loading) return
  const [x, y, w, h] = box
  cx = x + w / 2
  cy = y + h / 2
  zoom(w > 0 && h > 0 ? Math.min(4, width() * .9 / w, height() * .9 / h) : 1)
  fitted = true
}

function move(dx, dy) {
  if (!box || loading) return
  status.textContent = ''
  fitted = false
  cx += dx / scale
  cy += dy / scale
  draw()
}

function paint({ pixels, width, height, colorSpace }) {
  if (context && space !== colorSpace) {
    const next = canvas.cloneNode(false)
    canvas.replaceWith(next)
    canvas = next
    context = null
  }
  space = colorSpace
  context ??= canvas.getContext('2d', { alpha: false, colorSpace })
  if (canvas.width !== width) canvas.width = width
  if (canvas.height !== height) canvas.height = height
  context.putImageData(new ImageData(new Uint8ClampedArray(pixels), width, height, { colorSpace }), 0, 0)
}

function busy(value) {
  loading = value
  for (const node of [pages, $('#choose'), $('#open'), ...document.querySelectorAll('nav button')]) node.disabled = value
}

function error(code) {
  status.textContent = ({
    engine: '뷰어를 시작하지 못했습니다. 페이지를 새로 불러오세요.',
    file: '문서를 열 수 없습니다. 파일 형식과 내용을 확인하세요.',
    page: '페이지를 찾을 수 없습니다.',
    draw: '이 화면을 그릴 수 없습니다. 맞춤을 눌러 보세요.',
    busy: '이전 문서를 여는 중입니다.',
  })[code]
  tell('error', { code })
}

function receive({ data }) {
  if (data.type === 'frame') {
    drawing = false
    if (!loading) paint(data)
    if (pending) draw()
    return
  }
  if (data.type === 'error' && data.code === 'draw') { drawing = false; error('draw'); return }
  busy(false)
  if (data.type === 'error') {
    pages.selectedIndex = index
    if (data.code === 'engine') { worker.terminate(); worker = null }
    error(data.code)
    if (pending) draw()
    return
  }
  status.textContent = ''
  box = data.box
  index = data.index
  if (data.type === 'opened') {
    const choices = document.createDocumentFragment()
    for (const [i, name] of data.pages.entries()) choices.append(new Option(name, i))
    pages.replaceChildren(choices)
    $('#welcome').hidden = true
    $('#open').hidden = window !== window.parent
    $('nav').hidden = pages.hidden = canvas.hidden = false
    tell('opened', { count: data.pages.length })
  }
  pages.selectedIndex = index
  fit()
  tell('page', { index })
}

function run(action) {
  if (!action) return
  if (loading) { error('busy'); return }
  if (action.type === 'zoom') { zoom(action.scale); return }
  if (action.type === 'fit') { fit(); return }
  if (action.type === 'page' && (!box || action.index >= pages.length)) { error('page'); return }
  if (!worker) {
    const url = URL.createObjectURL(new Blob([$('#worker').textContent], { type: 'text/javascript' }))
    worker = new Worker(url)
    URL.revokeObjectURL(url)
    worker.onmessage = receive
    worker.onerror = () => {
      worker.terminate()
      worker = box = null
      busy(false)
      drawing = pending = false
      error('engine')
    }
    action = { ...action, engine: $('#engine').textContent }
  }
  busy(true)
  drag = null
  status.textContent = action.type === 'open' ? '문서를 여는 중…' : ''
  if (action.type !== 'open' || origin !== 'null') { worker.postMessage(action); return }
  // WebKit lets no worker of a page on disk read files.
  action.file.arrayBuffer().then(file => worker?.postMessage({ ...action, file }), () => { busy(false); error('file') })
}

if (window === window.parent) {
  $('#choose').hidden = false
  $('#open').onclick = $('#choose').onclick = () => input.click()
  input.onchange = () => {
    const file = input.files[0]
    if (file) run({ type: 'open', file })
    input.value = ''
  }
} else {
  $('#help').textContent = '이 페이지에서 공유한 문서가 여기에 표시됩니다.'
  addEventListener('message', event => run(command(event, host, location.origin)))
}
window.ondragover = event => event.preventDefault()
window.ondrop = event => {
  event.preventDefault()
  const file = event.dataTransfer.files[0]
  if (window === window.parent && file) run({ type: 'open', file })
}
$('#about').onclick = () => $('dialog').showModal()
$('#close').onclick = () => $('dialog').close()
pages.onchange = () => run({ type: 'page', index: pages.selectedIndex })
$('#less').onclick = () => zoom(scale / 1.25)
$('#more').onclick = () => zoom(scale * 1.25)
$('#fit').onclick = fit
main.addEventListener('wheel', e => {
  if (e.target !== canvas) return
  e.preventDefault()
  zoom(scale * Math.exp(-Math.sign(e.deltaY) * .15), e.offsetX, e.offsetY)
}, { passive: false })
main.onpointerdown = e => {
  if (e.target !== canvas || e.button !== 0 || loading) return
  canvas.setPointerCapture(e.pointerId)
  drag = { id: e.pointerId, x: e.clientX, y: e.clientY }
}
main.onpointermove = e => {
  if (e.pointerId !== drag?.id) return
  move(drag.x - e.clientX, drag.y - e.clientY)
  drag = { id: e.pointerId, x: e.clientX, y: e.clientY }
}
main.onlostpointercapture = e => { if (drag?.id === e.pointerId) drag = null }
main.onkeydown = e => {
  if (e.target !== canvas || e.metaKey || e.ctrlKey || e.altKey) return
  const action = { ArrowLeft: () => move(-48, 0), ArrowRight: () => move(48, 0), ArrowUp: () => move(0, -48),
    ArrowDown: () => move(0, 48), '0': fit, '+': () => zoom(scale * 1.25), '=': () => zoom(scale * 1.25), '-': () => zoom(scale / 1.25) }[e.key]
  if (action) { e.preventDefault(); action() }
}
new ResizeObserver(() => fitted ? fit() : draw()).observe(main)
tell('ready')
