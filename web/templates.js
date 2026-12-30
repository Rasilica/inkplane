const templates = (() => {
 const make = (width, height, background, layers) => ({
  version: 1, width, height, background, layers
 })
 const layer = (kind, x, y, w, h, color, text = '', bold = false, stroke = 0) =>
  ({ kind, x, y, w, h, color, text, bold, stroke })
 const rect = (x, y, w, h, color, stroke = 0) =>
  layer('rect', x, y, w, h, color, '', false, stroke)
 const ellipse = (x, y, w, h, color, stroke = 0) =>
  layer('ellipse', x, y, w, h, color, '', false, stroke)
 const text = (x, y, w, h, color, value, bold = false) =>
  layer('text', x, y, w, h, color, value, bold)

 const styled = (base, style) => ({ ...base, style })
 const path = (x, y, w, h, color, points, stroke = 0, open = false) =>
  ({ ...layer('path', x, y, w, h, color, '', false, stroke), points, ...(open && { open }) })
 const type = (x, y, w, size, color, value, style = {}, bold = false) =>
  styled(text(x, y, w, Math.round(size * 1.3), color, value, bold),
   { font: 'system-ui', fontSize: size, ...style })
 const centered = (x, y, w, size, color, value, bold) =>
  type(x, y, w, size, color, value, { alignText: 'center' }, bold)
 const pane = (base, radius, blur = 10, tint = 36, gradient) =>
  styled(base, { ...(radius && { radius }), ...(gradient && { gradient }), glass: { blur, refraction: 76, tint, highlight: 90 },
   border: { color: '#c1e9ff', width: 1, opacity: 22, align: 'inside' } })

 const tideScene = () => [
  styled(rect(0, 0, 420, 520, '#09273a'), { gradient: '#3f6c7a' }),
  styled(ellipse(-150, 264, 720, 270, '#e7a68f'), { blur: 58, opacity: 88 }),
  styled(ellipse(20, 360, 520, 150, '#ffd6b3'), { blur: 38, opacity: 90 }),
  styled(ellipse(-190, 190, 430, 150, '#8b7f8c'), { blur: 56, opacity: 45 }),
  styled(ellipse(196, 270, 204, 204, '#ff9b73'), { blur: 34, opacity: 70 }),
  styled(ellipse(222, 296, 152, 152, '#ffad78'), { gradient: '#ee5b50' }),
  styled(path(0, 390, 420, 100, '#668a8c', [
   [0, 5200, 900, -900], [2400, 3000, 900, 1100], [4600, 7000, 900, 0],
   [6700, 4800, 800, -1000], [8300, 5700, 800, 0], [10000, 2200, 500, -900],
   [10000, 10000, 0, 0], [0, 10000, 0, 0]
  ]), { gradient: '#416b73' }),
  styled(path(0, 366, 278, 122, '#2f626a', [
   [0, 1200, 900, 0], [2100, 2600, 900, 1500], [4300, 5400, 1000, 400],
   [6900, 6900, 900, 700], [10000, 10000, 0, 0], [0, 10000, 0, 0]
  ]), { gradient: '#17454f' }),
  styled(path(232, 408, 188, 76, '#285b63', [
   [0, 10000, 900, -900], [3300, 5600, 1100, -1100], [6200, 4000, 1100, -600],
   [10000, 0, 600, 0], [10000, 10000, 0, 0]
  ]), { gradient: '#103945' }),
  styled(rect(0, 472, 420, 418, '#2b626c'), { gradient: '#04131e' }),
  ...tideWater()
 ]

 const swell = (y, h, color, gradient, crest) => styled(path(0, y, 420, h, color, [
  [0, crest, 900, -700], [2600, 1000, 1000, 500], [5300, crest, 1000, 0],
  [7800, 500, 900, 200], [10000, crest, 700, 500], [10000, 10000, 0, 0], [0, 10000, 0, 0]
 ]), { gradient })
 const glint = ([x, y, w, opacity]) =>
  styled(rect(x, y, w, 3, '#ffb08a'), { radius: 2, opacity })
 const tideWater = () => [
  swell(492, 100, '#245864', '#123b4a', 2600),
  ...[[244, 480, 108, 95], [264, 490, 76, 75], [230, 501, 58, 65], [306, 505, 66, 80],
   [255, 514, 90, 55]].map(glint),
  swell(548, 140, '#174454', '#0a2838', 1700),
  ...[[270, 567, 86, 65], [228, 590, 62, 45], [318, 624, 70, 40], [250, 680, 96, 30]].map(glint),
  swell(690, 130, '#0d3040', '#061b29', 2400),
  swell(778, 112, '#08212f', '#020d16', 1900)
 ]

 const tideHeader = () => [
  pane(ellipse(24, 32, 48, 48, '#123749'), 0, 8, 28),
  pane(ellipse(348, 32, 48, 48, '#123749'), 0, 8, 28),
  path(43, 48, 8, 16, '#ffffff', [[10000, 0, 0, 0], [0, 5000, 0, 0], [10000, 10000, 0, 0]], 2, true),
  path(365, 47, 14, 18, '#ffffff',
   [[0, 0, 0, 0], [10000, 0, 0, 0], [10000, 10000, 0, 0], [5000, 7200, 0, 0], [0, 10000, 0, 0]], 2),
  type(110, 47, 200, 14, '#ffffff', 'TIDE WATCH', { alignText: 'center', tracking: 4 }, true),
  type(24, 122, 340, 68, '#fff8ef', 'Cannon', { font: 'serif' }),
  type(24, 192, 340, 68, '#fff8ef', 'Beach', { font: 'serif' }),
  rect(24, 275, 24, 2, '#ffc2a3'),
  type(58, 267, 180, 13, '#ffffff', 'OREGON COAST', { tracking: 3, shadow: 4 }, true)
 ]

 const tideChart = () => [
  ...[634, 662, 690].map(y => styled(rect(48, y, 324, 1, '#b9d5da'), { opacity: 18 })),
  styled(path(48, 634, 324, 56, '#ffb493', [
   [0, 7143, 640, 1600], [1914, 10000, 1967, 0], [7315, 0, 1967, 0], [10000, 5000, 895, 2600]
  ], 3, true), { gradient: '#ffe0bd' }),
  styled(rect(200, 624, 2, 76, '#ffffff'), { opacity: 55 }),
  styled(ellipse(192, 651, 18, 18, '#ff8a66'), { shadow: 12 }),
  ellipse(196, 655, 10, 10, '#ffffff'),
  ...[48, 129, 210, 291, 371].map(x => styled(rect(x, 700, 1, 5, '#d7e8ea'), { opacity: 70 })),
  type(48, 708, 50, 13, '#d7e8ea', 'Noon'),
  centered(181, 708, 58, 13, '#d7e8ea', '6 PM'),
  type(322, 708, 50, 13, '#d7e8ea', '12 AM', { alignText: 'right' })
 ]

 const tidePanel = () => [
  pane(rect(24, 520, 372, 266, '#092635'), 28, 9, 44),
  type(48, 540, 140, 13, '#d7e8ea', 'TIDE HEIGHT', { tracking: 2 }, true),
  type(48, 562, 100, 44, '#ffffff', '4.2'),
  type(116, 582, 40, 18, '#d7e8ea', 'ft'),
  styled(rect(270, 540, 102, 32, '#315660'), { radius: 16 }),
  path(284, 550, 11, 12, '#ffc2a3',
   [[0, 4500, 0, 0], [5000, 0, 0, 0], [10000, 4500, 0, 0]], 2, true),
  path(289, 550, 1, 12, '#ffc2a3', [[0, 0, 0, 0], [0, 10000, 0, 0]], 2, true),
  type(304, 547, 60, 14, '#ffffff', 'Rising', {}, true),
  type(252, 585, 120, 13, '#d7e8ea', 'Now  5:40 PM', { alignText: 'right' }),
  ...tideChart(),
  styled(rect(48, 729, 324, 1, '#ffffff'), { opacity: 22 }),
  type(48, 736, 140, 13, '#b9d5da', 'Low tide  1.2 ft'),
  type(48, 752, 140, 15, '#ffffff', '2:18 PM', {}, true),
  type(232, 736, 140, 13, '#ffc9ad', 'High tide  6.9 ft', { alignText: 'right' }),
  type(232, 752, 140, 15, '#ffffff', '8:46 PM', { alignText: 'right' }, true)
 ]

 const tideNav = () => [
  pane(rect(24, 798, 372, 68, '#0b2a39'), 34, 10, 42),
  styled(rect(32, 805, 112, 54, '#d9f0ee'), { radius: 27, opacity: 18 }),
  ...[816, 824].map(y => path(76, y, 24, 6, '#ffc2a3', [
   [0, 5000, 1200, -5000], [3300, 5000, 1200, 5000],
   [6700, 5000, 1200, -5000], [10000, 5000, 1200, 5000]
  ], 2, true)),
  centered(48, 837, 80, 13, '#ffffff', 'Tides', true),
  ellipse(203, 814, 14, 14, '#ffffff', 2),
  ...[[209, 809, 2, 3], [209, 830, 2, 3], [198, 820, 3, 2], [219, 820, 3, 2]]
   .map(box => rect(...box, '#ffffff')),
  centered(170, 837, 80, 13, '#ffffff', 'Weather'),
  path(325, 811, 18, 22, '#ffffff', [
   [5000, 10000, -1800, -1600], [0, 3900, 0, -2200], [5000, 0, 2800, 0],
   [10000, 3900, 0, 2200]
  ], 2),
  ellipse(331, 817, 6, 6, '#ffffff'),
  centered(294, 837, 80, 13, '#ffffff', 'Places')
 ]

 // Color stops run from the layer color (0%) to `end` (100%).
 const fill = (kind, geometry, end, stops = []) =>
  ({ gradient: { kind, ...geometry, end, stops: stops.map(([at, color]) => ({ at, color })) } })
 const opal = angle => fill('angular', { x: 50, y: 50, angle }, '#aebcff', [
  [17, '#8ff3e4'], [33, '#e9ffb0'], [49, '#ffc59e'], [64, '#ff9fd2'], [80, '#b79bff']
 ])
 const disc = (size, color, stroke = 0, style = {}) =>
  styled(ellipse(382 - size / 2, 570 - size / 2, size, size, color, stroke), style)

 const phaseRecord = () => [
  disc(452, '#000000', 0, { shadow: 48 }),
  disc(440, '#aebcff', 0, opal(300)),
  ...[[424, 30], [320, 150], [224, 250]].map(([size, angle]) =>
   disc(size, '#aebcff', 12, { ...opal(angle), blend: 'screen', opacity: 80 })),
  ...Array.from({ length: 19 }, (_, i) =>
   disc(412 - i * 12, i % 3 ? '#061018' : '#ffffff', 1, { opacity: i % 3 ? 42 : 30 })),
  disc(440, '#000000', 0, {
   ...fill('angular', { x: 50, y: 50, angle: 210 }, '#000000',
    [[8, '#d9f6ff'], [16, '#000000'], [50, '#000000'], [58, '#ffe4f4'], [66, '#000000']]),
   blend: 'screen', opacity: 62
  }),
  disc(160, '#10141a', 0, fill('linear', { angle: 60 }, '#05070a')),
  disc(144, '#3a424d', 1),
  centered(292, 526, 180, 14, '#e8edf2', 'SIDE A', true),
  disc(18, '#04080d', 0),
  disc(24, '#c9d3dc', 3),
  centered(292, 596, 180, 11, '#aeb9c4', '33⅓ RPM')
 ]

 const phaseTicket = () => [
  pane(rect(40, 724, 640, 136, '#8fa6bd'), 24, 14, 36, {
   kind: 'linear', angle: 24, startOpacity: 76, end: '#7f9ebe', endOpacity: 64,
   stops: [
    { at: 24, color: '#536c87', opacity: 48 },
    { at: 42, color: '#edf8ff', opacity: 88 },
    { at: 46, color: '#b0cee9', opacity: 70 },
    { at: 47, color: '#b0cee9', opacity: 0 },
    { at: 75, color: '#66839e', opacity: 54 }
   ]
  }),
  type(68, 744, 250, 13, '#ffffff', 'ADMIT ONE', { tracking: 4 }, true),
  type(68, 770, 330, 34, '#ffffff', 'Listening Room', {}, true),
  type(68, 824, 330, 13, '#e4edf5', 'ONE NIGHT  ·  FULL SPECTRUM', { tracking: 2 }),
  styled(rect(470, 744, 1, 96, '#ffffff'), { opacity: 45 }),
  rect(494, 744, 162, 74, '#f4f7fa'),
  ...[3, 1, 2, 1, 4, 2, 1, 3, 1, 1, 4, 1, 2, 3, 1, 2, 1, 4, 1, 3, 2, 3, 1, 1, 4, 1, 3, 2].reduce((bars, w) => {
   const x = bars.length ? bars.at(-1).x + bars.at(-1).w + 3 : 505
   return [...bars, rect(x, 752, w, 58, '#05080c')]
  }, []),
  centered(494, 824, 162, 12, '#ffffff', 'PS 0720 0900')
 ]

 const phaseShift = () => make(720, 900, '#050c14', [
  styled(rect(0, 0, 720, 900, '#0d2235'), fill('linear', { angle: 115 }, '#03070c', [[55, '#06111e']])),
  styled(ellipse(180, 250, 760, 700, '#24506a'),
   { ...fill('radial', { x: 50, y: 50, size: 100 }, '#000000', [[45, '#14263f']]), blend: 'screen' }),
  type(40, 34, 300, 13, '#c9d8e6', 'SOUND IN COLOUR', { tracking: 4 }, true),
  type(380, 34, 300, 13, '#c9d8e6', 'Nº 07', { alignText: 'right', tracking: 2 }, true),
  rect(40, 62, 640, 1, '#c9d8e6'),
  type(34, 64, 660, 151, '#ffffff', 'Phase', { tracking: -6 }, true),
  type(34, 194, 660, 151, '#ffffff', 'Shift', { tracking: -6 }, true),
  ...phaseRecord(),
  styled(ellipse(130, 300, 300, 300, '#8ea6bd'),
   { ...fill('radial', { x: 50, y: 50, size: 100 }, '#000000', [[35, '#2b3542']]), blend: 'screen' }),
  ...phaseTicket()
 ])

 const linear = (angle, end, stops) => fill('linear', { angle }, end, stops).gradient
 const box = (x, y, w, h, color, style) => styled(rect(x, y, w, h, color), style)
 const oval = (x, y, w, h, color, style, stroke) => styled(ellipse(x, y, w, h, color, stroke), style)
 const edge = (color, width, opacity = 100) => ({ color, width, opacity, align: 'inside' })
 const dent = (opacity, blur, y) => ({ color: '#000000', opacity, x: 0, y, blur, spread: 0 })
 const part = (group, prefix, list) =>
  list.map(([name, base]) => ({ ...base, group, name: prefix + ' / ' + name }))
 const polar = (angle, radius) => [
  Math.round(836 + radius * Math.sin(angle * Math.PI / 180)),
  Math.round(495 - radius * Math.cos(angle * Math.PI / 180))
 ]

 const radioCase = () => part(1, 'Case', [
  ['Ground shadow', oval(123, 617, 838, 58, '#1d3444', { blur: 26, opacity: 52 })],
  ...[188, 768].map((x, i) => ['Contact ' + (i + 1), oval(x, 641, 124, 14, '#132231', { blur: 7, opacity: 68 })]),
  ['Left foot', box(204, 616, 92, 34, '#59534a', { radius: 12, gradient: linear(90, '#24221f') })],
  ['Right foot', box(784, 616, 92, 34, '#59534a', { radius: 12, gradient: linear(90, '#24221f') })],
  ['Thickness', box(116, 143, 848, 486, '#c9bc9f', { radius: 46, shadow: 29, gradient: linear(0, '#807967', [[3, '#b6ac97'], [50, '#ada391'], [96, '#9d9587']]) })],
  ['Shell', box(116, 128, 848, 486, '#fffaea', {
   radius: 46, gradient: linear(60, '#d3cbb7', [[32, '#f8f3e5'], [72, '#eee8d6']]),
   border: edge('#fffdf4', 2, 74), innerShadow: { color: '#7d6c4b', opacity: 40, x: -4, y: -10, blur: 20, spread: 0 }
  })],
  ['Top light', box(160, 131, 750, 5, '#ffffff', { radius: 2, blur: 2, opacity: 76 })]
 ])

 const radioBrand = () => part(2, 'Brand', [
  ...[14, 28, 42, 28, 14].map((h, i) =>
   ['Wave ' + (i + 1), box(162 + i * 11, 189 - h / 2, 7, h, '#f26a21', { radius: 3 })]),
  ['Wordmark', type(228, 156, 190, 52, '#25231f', 'sona', { tracking: -2 }, true)],
  ['Model', type(612, 180, 300, 14, '#5d564a', 'FIELD RADIO   /   01', { alignText: 'right', tracking: 2 }, true)]
 ])

 const speaker = () => part(3, 'Speaker', Array.from({ length: 24 * 22 }, (_, i) =>
  [String(i + 1), oval(163 + i % 24 * 15, 235 + Math.floor(i / 24) * 15, 10, 10, '#050504',
   { gradient: linear(87, '#fffcf0', [[66, '#242320'], [82, '#3c3b36'], [91, '#fffcf0']]) })]))

 const tuner = () => part(4, 'Tuner', [
  ['Bezel', box(569, 225, 346, 164, '#45433e', {
   radius: 20, shadow: 12, gradient: linear(90, '#090908', [[22, '#171715']]), border: edge('#77736a', 2)
  })],
  ['Backlight', box(580, 236, 324, 142, '#ff9d2e', {
   radius: 12, gradient: linear(90, '#f56a12', [[55, '#ff8a1c']]),
   border: edge('#3a1b08', 2), innerShadow: dent(65, 16, 6)
  })],
  ['Frequency', type(600, 239, 199, 78, '#24160f', '96.4', { tracking: -3 }, true)],
  ['Band', type(804, 255, 76, 21, '#21150d', 'FM', { alignText: 'right', tracking: 2 }, true)],
  ['Unit', type(804, 287, 76, 14, '#21150d', 'MHz', { alignText: 'right', tracking: 1 }, true)],
  ...Array.from({ length: 51 }, (_, i) => {
   const h = i % 10 === 0 ? 22 : i % 5 === 0 ? 15 : 9
   return ['Tick ' + (i + 1), box(606 + Math.round(i * 5.4), 346 - h, i % 5 ? 1 : 2, h, '#271509', { opacity: 89 })]
  }),
  ...[88, 92, 96, 100, 104, 108].map((value, i) =>
   ['Scale ' + value, centered(585 + i * 54, 351, 44, 13, '#21150d', String(value), true)]),
  ['Needle', box(719, 313, 3, 36, '#fff8e4', { radius: 1, shadow: 4 })],
  ['Glass', box(580, 236, 324, 142, '#ffffff', {
   radius: 12, glass: { blur: 0, refraction: 3, highlight: 24, tint: 65 },
   gradient: { kind: 'linear', angle: 27, end: '#ffffff', startOpacity: 12, endOpacity: 6,
    stops: [{ at: 32, color: '#ffffff', opacity: 20 }, { at: 33, color: '#ffffff', opacity: 0 },
     { at: 70, color: '#ffffff', opacity: 0 }, { at: 76, color: '#ffffff', opacity: 10 }] }
  })]
 ])

 const keys = () => part(5, 'Keys',
  [['TONE', 575, '#ff8a3d', '#d94d0b'], ['BAND', 657, '#5b5d5c', '#242626']].flatMap(([label, x, top, end]) => [
   [label + ' label', centered(x, 445, 73, 13, '#4c463b', label, true)],
   [label + ' bezel', box(x, 469, 73, 76, '#8f8570', {
    radius: 16, gradient: linear(90, '#fffaf0'), innerShadow: dent(48, 8, 4)
   })],
   [label + ' key', box(x + 6, 474, 61, 63, top, {
    radius: 11, shadow: 10, gradient: linear(90, end), border: edge('#ffffff', 1, 38), innerShadow: dent(46, 5, -6)
   })],
   [label + ' cap', box(x + 7, 474, 59, 54, top, {
    radius: 10, gradient: linear(75, end), border: edge('#ffffff', 1, 25)
   })],
   [label + ' notch', box(x + 26, 483, 21, 3, '#1f1e1b', { radius: 1, opacity: 50 })]
  ]))

 const knob = () => part(6, 'Knob', [
  ...Array.from({ length: 31 }, (_, i) => {
   const angle = i * 9 - 135, major = i % 3 === 0, [x, y] = polar(angle, major ? 75 : 73)
   return ['Scale ' + (i + 1), box(x - 1, y - (major ? 5 : 3), major ? 3 : 1, major ? 10 : 6, '#5d564a', { rotation: angle })]
  }),
  ['Legend', centered(782, 568, 108, 12, '#554e44', 'VOLUME', true)],
  ['Rim', oval(774, 433, 124, 124, '#ffffff', { shadow: 24, gradient: linear(65, '#716f69', [[48, '#c9c8c2']]) })],
  ['Metal', oval(779, 438, 114, 114, '#f4f3ee', {
   ...fill('angular', { x: 50, y: 50, angle: 225 }, '#f4f3ee',
    [[14, '#85847f'], [31, '#e8e7e2'], [49, '#73726e'], [66, '#ffffff'], [83, '#92918b']])
  })],
  ['Face', oval(795, 454, 82, 82, '#efeee8', {
   gradient: linear(65, '#999892', [[52, '#cecdc7']]), border: edge('#ffffff', 2, 75)
  })],
  ['Indicator', box(852, 453, 6, 26, '#f26a21', { radius: 3, rotation: 36 })]
 ])

 const fieldRadio = () => make(1080, 760, '#a9c4d6', [
  { ...box(0, 0, 1080, 760, '#d6e6f0', { gradient: linear(42, '#7895ad', [[52, '#adc7d9']]) }), name: 'Background' },
  ...radioCase(), ...radioBrand(), ...speaker(), ...tuner(), ...keys(), ...knob()
 ])

 // One full cycle per pane, so every material has the same background.
 const labWave = (i, color, thickness) => {
  const points = Array.from({ length: 17 }, (_, n) => {
   const angle = n * Math.PI / 2 + (i - 7.5) * .083
   return [n * 625, Math.round(5000 - 4600 * Math.sin(angle)), 208, Math.round(-2410 * Math.cos(angle))]
  })
  return path(60, 255 + i * 10, 1160, 130, color, points, thickness, true)
 }
 const labBands = () => part(2, 'Spectrum', [
  ...['#2044ff','#10c9ff','#ff4385'].map((color, i) =>
   ['Glow '+(i+1), styled(labWave(2 + i * 6, color, 50), { opacity: 76, blur: 32 })]),
  ...['#3639f2','#2f64ff','#178cff','#0abaff','#06e4ff','#61fff2','#ccffe2','#fffdb3',
   '#ffda68','#ffad30','#ff7519','#ff4035','#fe305a','#f92496','#ce32eb','#863af8']
   .map((color, i) => ['Band '+(i+1), labWave(i, color, i % 4 === 0 ? 4 : 7)])
 ])
 const labSamples = () => [
  ['Frosted', { ...glassPresets.frost }],
  ['Vibrant', { ...glassPresets.vibrant }],
  ['Magnifier', { ...glassPresets.lens }],
  ['Monochrome', { blur: 0, refraction: 80, highlight: 90, tint: 0, saturation: 0 }]
 ].flatMap(([title, glass], i) => {
  const x = 74 + 290 * i
  return part(10 + i, title, [
   ['Glass', box(x, 232, 262, 326, '#ffffff', {
    radius: 72, glass, border: edge('#ffffff', 2, 70),
    innerShadow: { color: '#142956', x: -3, y: -5, blur: 10, spread: 0, opacity: 30 }
   })],
   ['Edge light', styled(rect(x + 5, 237, 252, 316, '#ffffff', 1), {
    radius: 67, gradient: { kind: 'linear', angle: 57, end: '#ffffff', startOpacity: 95, endOpacity: 55,
     stops: [{ at: 32, color: '#ffffff', opacity: 8 }, { at: 72, color: '#ffffff', opacity: 0 }] }
   })],
   ['Glint', styled(path(x + 8, 240, 89, 73, '#ffffff', [
    [0, 10000, 0, -8200], [10000, 0, 6980, 0]
   ], 5, true), { blur: 2, opacity: 85 })],
   ['Caustic', styled(path(x + 166, 472, 88, 77, '#e0f8ff', [
    [0, 10000, 7620, 0], [10000, 0, 0, -8350]
   ], 5, true), { blur: 3, opacity: 83 })]
  ])
 })

 const glassLab = () => make(1280, 800, '#0c0d14', [
  { ...box(0, 0, 1280, 800, '#1b2137', fill('radial', { x: 46, y: 50, size: 116 }, '#090a11')), name: 'Background' },
  ...part(1, 'Plate', [
   ['Title', type(65, 38, 735, 103, '#faf9ff', 'Glass Lab', { tracking: -3 }, true)],
   ['Edition', type(810, 78, 393, 17, '#e7eaff', 'INKPLANE', { alignText: 'right', tracking: 4 }, true)],
   ['Series', type(800, 111, 402, 19, '#aaaec3', 'Material study   /   01', { alignText: 'right' })],
   ['Rule', rect(75, 186, 1130, 1, '#454957')],
   ...[0, 1, 2].map(i => ['Symbol '+(i+1), oval(947 + i * 12, 80, 34, 48, ['#386cff','#3be0ff','#f4fbff'][i],
    { rotation: 28, blend: 'screen', opacity: 84 }, 2)])
  ]),
  ...labBands(),
  ...labSamples(),
  ...[['Frosted', 'Blur   18 px'], ['Vibrant', 'Saturation   165%'],
   ['Magnifier', 'Zoom   145%'], ['Monochrome', 'Saturation   0%']].flatMap(([label, value], i) => {
   const x = 74 + i*290
   return part(20+i, label+' caption', [
    ['Number', type(x, 604, 55, 15, '#97a0c4', '0'+(i+1), { tracking: 2 }, true)],
    ['Line', rect(x+44, 614, 218, 1, '#474957')],
    ['Material', type(x, 643, 262, 34, '#ffffff', label, { tracking: 0 }, true)],
    ['Setting', type(x, 704, 262, 20, '#b8bed6', value)]
   ])
  })
 ])

 const chromaInks = [
  '#0b173c', '#0f2256', '#123078', '#133c9d', '#184ecd', '#195ff2', '#3079ff', '#4e9bff',
  '#75c5f9', '#a0e3f7', '#e5fafe', '#fcfbef', '#227fff', '#1463e6', '#0d44b8', '#082f8a',
  '#071653', '#074588', '#006fbc', '#069fcd', '#1cbbdb', '#50d5da', '#a1e6db', '#fffcdd',
  '#ffea97', '#ffcf50', '#ffae18', '#ff9504', '#ff7f00', '#ff6215', '#ff4112', '#ec213d',
  '#b81642', '#820d39', '#470f38', '#f8e9cf', '#ffcf3d', '#ffa013', '#ff621e', '#fe3f16',
  '#ec252d', '#d10f39', '#a7133b', '#741035'
 ]
 const ribbon = (color, i) => {
  const t = i / (chromaInks.length - 1)
  const mid = 5000 + Math.round(900 * Math.sin(t * Math.PI * 2))
  const bent = 5000 + Math.round(880 * Math.cos(t * Math.PI * 2))
  return path(0, 276 + Math.round(300 * t), 840, 247, color, [
   [0, 10000, 2550, 0], [mid, bent, 1350, -2850], [10000, 0, 2550, 0]
  ], i % 11 === 0 ? 5 : 8, true)
 }
 const ring = (size, dx, dy, color, stroke, opacity) =>
  oval(425 - size / 2 + dx, 557 - size / 2 + dy, size, size, color, { opacity }, stroke)

 const chroma = () => make(840, 1080, '#f6efdf', [
  { ...type(44, 92, 748, 184, '#0c1633', 'Chroma', { tracking: -4 }, true), name: 'Type / Title' },
  ...part(1, 'Mark', [
   ['Ring one', ellipse(48, 48, 22, 22, '#0a2472', 1)],
   ['Ring two', ellipse(60, 48, 22, 22, '#d9301e', 1)],
   ['Ring three', ellipse(54, 58, 22, 22, '#e3a92b', 1)]
  ]),
  ...part(2, 'Type', [
   ['Museum', type(98, 56, 320, 13, '#14213d', 'MUSEUM OF LIGHT', { tracking: 3 }, true)],
   ['Edition', type(672, 56, 120, 13, '#14213d', '01 / 04', { alignText: 'right', tracking: 2 }, true)]
  ]),
  ...part(3, 'Spectrum', chromaInks.map((color, i) =>
   ['Ribbon ' + String(i + 1).padStart(2, '0'), ribbon(color, i)])),
  ...part(4, 'Lens', [
   ['Cast shadow', oval(195, 342, 519, 518, '#281548', {
    blur: 29, opacity: 37, blend: 'multiply',
    gradient: { kind: 'radial', x: 45, y: 43, size: 125, startOpacity: 0, end: '#251437',
     stops: [{ at: 59, color: '#371753', opacity: 0 }, { at: 92, color: '#4b3c74', opacity: 95 }] }
   })],
   ['Lower glow', oval(326, 762, 288, 71, '#fffabe', { blur: 23, rotation: -10, blend: 'screen', opacity: 95 })],
   ['Glass', oval(162, 294, 526, 526, '#e9f7ff', {
    glass: { ...glassPresets.lens }, border: edge('#ffffff', 2, 85),
    innerShadow: { color: '#142956', x: -4, y: -6, blur: 10, spread: 0, opacity: 55 }
   })],
   ['Cyan fringe', ring(526, -2, -1, '#18b4ea', 2, 48)],
   ['Ruby fringe', ring(526, 2, 2, '#e0316b', 1, 45)],
   ['Reflected light', oval(169, 301, 512, 512, '#ffffff', {
    gradient: { kind: 'linear', angle: 57, end: '#ffffff', startOpacity: 100, endOpacity: 66,
     stops: [{at: 25, color: '#d3f6ff', opacity: 32}, {at: 39, color: '#ffffff', opacity: 6},
      {at: 60, color: '#fff8ff', opacity: 0}, {at: 80, color: '#fffbef', opacity: 0}] }
   }, 5)],
   ['Inner edge', ring(500, 0, 0, '#ffffff', 1, 60)],
   ['Highlight', styled(path(191, 319, 155, 152, '#ffffff', [
    [0, 10000, 1350, -4500], [10000, 0, 4500, -1350]
   ], 10, true), { blur: 4, opacity: 96 })],
   ['Glint', oval(356, 309, 24, 7, '#ffffff', { rotation: -15, blur: 1, opacity: 96 })],
   ['Caustic', styled(path(462, 657, 190, 142, '#fffdeb', [
    [10000, 0, -1400, 4700], [0, 10000, -4500, 550]
   ], 7, true), { blur: 3, opacity: 97 })]
  ]),
  ...part(5, 'Caption', [
   ['Rule', rect(48, 894, 744, 1, '#14213d')],
   ['Theme', type(48, 916, 744, 42, '#0c1633', 'Light & Matter', { tracking: -1 }, true)],
   ['Dates', type(48, 996, 360, 18, '#14213d', '07.12 — 09.28', { tracking: 1 })],
   ['Venue', type(432, 996, 360, 18, '#14213d', 'South Hall, Seoul', { alignText: 'right' })]
  ])
 ])

 return [
  ['Solar Exhibition', () => make(800, 1000, '#f3ebda', [
   rect(48, 46, 704, 3, '#222222'),
   text(48, 64, 420, 22, '#222222', 'ARTS AND SCIENCE  /  01', true),
   text(48, 125, 704, 106, '#222222', 'SOLAR', true),
   text(48, 225, 704, 106, '#222222', 'FORMS', true),
   ellipse(138, 352, 524, 524, '#e96038'),
   ellipse(203, 417, 394, 394, '#f3ebda', 7),
   ellipse(284, 498, 232, 232, '#f7b53b'),
   text(48, 914, 440, 24, '#222222', 'A STUDY IN LIGHT AND SPACE', true),
   text(48, 953, 600, 19, '#222222', 'MAY 12 — JUNE 28    /    GALLERY 04')
  ])],
  ['Night Market', () => make(800, 1000, '#17243c', [
   rect(40, 40, 720, 920, '#f7d66d', 4),
   ellipse(390, 120, 300, 300, '#f7d66d'),
   ellipse(450, 120, 300, 300, '#17243c'),
   text(75, 90, 320, 22, '#f7d66d', 'AFTER HOURS  /  2026', true),
   text(70, 385, 660, 105, '#ffffff', 'NIGHT', true),
   text(70, 490, 660, 105, '#ffffff', 'MARKET', true),
   rect(75, 642, 650, 3, '#f7d66d'),
   text(75, 680, 600, 30, '#f7d66d', 'FOOD  •  MUSIC  •  MAKERS', true),
   text(75, 748, 600, 25, '#ffffff', 'FRIDAY  /  6 PM — LATE'),
   text(75, 798, 600, 25, '#ffffff', 'RIVER STREET COURTYARD')
  ])],
  ['Fresh Notes', () => make(1080, 1080, '#e7f0df', [
   rect(54, 54, 972, 972, '#285747', 3),
   ellipse(670, 100, 280, 280, '#d2e683'),
   ellipse(744, 174, 132, 132, '#285747'),
   text(85, 88, 500, 26, '#285747', 'THE WEEKLY EDIT  /  08', true),
   text(78, 280, 840, 112, '#285747', 'Fresh', true),
   text(78, 390, 840, 112, '#285747', 'notes.', true),
   rect(84, 570, 912, 4, '#285747'),
   text(84, 620, 800, 38, '#285747', 'Small ideas for a brighter day', true),
   text(84, 690, 780, 27, '#285747', 'Make room for something new.'),
   rect(84, 865, 260, 76, '#285747'),
   text(112, 887, 210, 29, '#ffffff', 'READ MORE', true)
  ])],
  ['Studio Launch', () => make(1080, 1080, '#e95a49', [
   rect(55, 55, 970, 970, '#fff5e9', 4),
   ellipse(640, 180, 300, 300, '#f6c55b'),
   ellipse(720, 260, 140, 140, '#e95a49'),
   text(90, 95, 550, 25, '#fff5e9', 'INTRODUCING  /  STUDIO DAY', true),
   text(85, 270, 550, 100, '#fff5e9', 'MAKE', true),
   text(85, 375, 550, 100, '#fff5e9', 'SPACE', true),
   text(90, 595, 850, 34, '#fff5e9', 'A new place for good ideas.', true),
   rect(90, 705, 900, 3, '#fff5e9'),
   text(90, 750, 740, 27, '#fff5e9', 'OPENING THIS SUMMER'),
   text(90, 915, 740, 23, '#fff5e9', 'CREATE  /  CONNECT  /  REPEAT', true)
  ])],
  ['Focus Dashboard', () => make(1200, 800, '#eff1f7', [
   rect(0, 0, 220, 800, '#202740'),
   text(30, 40, 170, 28, '#ffffff', 'FOCUS.', true),
   text(30, 140, 165, 21, '#c7cde0', 'OVERVIEW', true),
   text(30, 193, 165, 21, '#c7cde0', 'PROJECTS'),
   text(30, 246, 165, 21, '#c7cde0', 'CALENDAR'),
   text(270, 55, 700, 44, '#202740', 'Good morning, Alex', true),
   text(270, 112, 600, 23, '#68718a', 'Here is your work at a glance.'),
   rect(270, 180, 265, 160, '#ffffff'),
   rect(555, 180, 265, 160, '#ffffff'),
   rect(840, 180, 265, 160, '#ffffff'),
   text(295, 207, 210, 21, '#68718a', 'IN PROGRESS', true),
   text(295, 255, 200, 48, '#202740', '08', true),
   text(580, 207, 210, 21, '#68718a', 'COMPLETED', true),
   text(580, 255, 200, 48, '#202740', '24', true),
   text(865, 207, 210, 21, '#68718a', 'UP NEXT', true),
   text(865, 255, 200, 48, '#202740', '03', true),
   rect(270, 380, 835, 315, '#ffffff'),
   text(300, 410, 500, 28, '#202740', 'This week', true),
   rect(300, 485, 760, 3, '#eff1f7'),
   ellipse(300, 520, 24, 24, '#7085ed'),
   text(344, 518, 560, 24, '#202740', 'Review the new direction'),
   ellipse(300, 590, 24, 24, '#d3d9e8'),
   text(344, 588, 560, 24, '#202740', 'Prepare the project update')
  ])],
  ['Product Landing', () => make(1200, 800, '#f8f7f3', [
   text(55, 45, 200, 30, '#222c35', 'MORROW', true),
   text(750, 51, 300, 20, '#222c35', 'PRODUCT    ABOUT    JOURNAL'),
   rect(1040, 35, 105, 48, '#222c35'),
   text(1054, 49, 80, 18, '#ffffff', 'SIGN IN', true),
   text(65, 210, 530, 68, '#222c35', 'Make time', true),
   text(65, 278, 530, 68, '#222c35', 'for better.', true),
   text(68, 390, 490, 25, '#69767a', 'A little more focus, every day.'),
   rect(68, 470, 210, 64, '#d7e991'),
   text(95, 490, 165, 24, '#222c35', 'GET STARTED', true),
   rect(700, 145, 400, 500, '#d7e991'),
   ellipse(750, 195, 300, 300, '#779a89'),
   rect(800, 435, 200, 145, '#f8f7f3'),
   text(825, 480, 150, 26, '#222c35', 'DAY ONE', true),
   text(68, 700, 800, 20, '#69767a', 'DESIGNED FOR THE WAY YOU WORK')
  ])],
  ['Jazz Sessions', () => make(800, 1000, '#f2c85b', [
   rect(45, 45, 710, 910, '#242123', 4),
   rect(85, 140, 135, 600, '#242123'),
   rect(240, 220, 135, 520, '#db5346'),
   rect(395, 110, 135, 630, '#242123'),
   rect(550, 290, 135, 450, '#db5346'),
   ellipse(105, 160, 95, 95, '#f2c85b'),
   ellipse(415, 130, 95, 95, '#f2c85b'),
   text(85, 55, 630, 28, '#242123', 'LIVE AT THE CORNER ROOM', true),
   rect(70, 590, 660, 180, '#f2c85b'),
   text(85, 610, 630, 94, '#242123', 'JAZZ', true),
   text(85, 780, 620, 36, '#242123', 'SESSIONS  /  EVERY THURSDAY', true),
   text(85, 855, 620, 24, '#242123', 'DOORS 7 PM  •  MUSIC 8 PM')
  ])],
  ['Weekend Workshop', () => make(800, 1000, '#e6e1f4', [
   ellipse(95, 95, 610, 610, '#8a72cb'),
   ellipse(150, 150, 500, 500, '#e6e1f4'),
   ellipse(225, 225, 350, 350, '#c1e2cf'),
   text(75, 58, 650, 24, '#29253e', 'THE MAKING CLUB  /  WORKSHOP 03', true),
   rect(55, 490, 690, 238, '#29253e'),
   text(85, 515, 630, 70, '#ffffff', 'MAKE IT', true),
   text(85, 590, 630, 70, '#ffffff', 'TOGETHER', true),
   text(75, 775, 650, 30, '#29253e', 'A weekend of hands-on ideas', true),
   text(75, 835, 650, 24, '#29253e', 'SATURDAY 10 AM — 4 PM'),
   text(75, 885, 650, 24, '#29253e', 'ALL MATERIALS INCLUDED')
  ])],
  ['Reading List', () => make(1080, 1080, '#f6f1e9', [
   rect(50, 50, 980, 980, '#333b35', 3),
   text(90, 90, 800, 26, '#333b35', 'THE SUNDAY LIST  /  ISSUE 04', true),
   text(85, 170, 900, 83, '#333b35', 'Good reads', true),
   text(90, 280, 800, 28, '#6c776c', 'Three ideas to take into the week.'),
   rect(90, 370, 900, 3, '#333b35'),
   ellipse(90, 420, 70, 70, '#e4b569'),
   text(185, 428, 700, 34, '#333b35', '01  The art of paying attention', true),
   rect(90, 530, 900, 3, '#c8c8bd'),
   ellipse(90, 580, 70, 70, '#a8c6ac'),
   text(185, 588, 700, 34, '#333b35', '02  A slower kind of progress', true),
   rect(90, 690, 900, 3, '#c8c8bd'),
   ellipse(90, 740, 70, 70, '#b9acd4'),
   text(185, 748, 700, 34, '#333b35', '03  Making room for curiosity', true),
   text(90, 950, 700, 22, '#6c776c', 'SAVE THIS LIST FOR LATER', true)
  ])],
  ['Event Ticket', () => make(1200, 600, '#eee9df', [
   rect(45, 45, 1110, 510, '#1f4c49'),
   rect(865, 45, 290, 510, '#d5e7b8'),
   text(90, 85, 650, 24, '#d5e7b8', 'FIELD NOTES  /  LIVE', true),
   text(85, 170, 720, 75, '#ffffff', 'IDEAS IN', true),
   text(85, 250, 720, 75, '#ffffff', 'MOTION', true),
   rect(90, 380, 700, 3, '#d5e7b8'),
   text(90, 415, 680, 26, '#ffffff', 'A DAY OF TALKS AND CONVERSATION'),
   text(90, 465, 680, 23, '#d5e7b8', 'OCTOBER 18  /  THE GREENHOUSE'),
   text(900, 95, 220, 23, '#1f4c49', 'ADMIT ONE', true),
   ellipse(910, 190, 200, 200, '#1f4c49'),
   ellipse(960, 240, 100, 100, '#d5e7b8'),
   text(900, 450, 220, 24, '#1f4c49', 'DOORS  09:30', true)
  ])],
  ['Tide Watch', () => make(420, 890, '#04131e',
   [...tideScene(), ...tideHeader(), ...tidePanel(), ...tideNav()])],
  ...(typeof globalThis.CanvasRenderingContext2D?.prototype.createConicGradient === 'function'
   ? [['Phase Shift', phaseShift], ['Field Radio', fieldRadio]] : []),
  ['Chroma', chroma],
  ['Glass Lab', glassLab]
 ]
})()

function templateThumbnail(make){
 const thumb=document.createElement('canvas')
 thumb.width=thumb.height=0
 let cached
 thumb.paint=async current=>{
  if(thumb.width)return
  if(cached&&current){
   let bitmap
   try{
    bitmap=await createImageBitmap(cached)
    if(!current())return
    thumb.width=bitmap.width
    thumb.height=bitmap.height
    thumb.getContext('2d').drawImage(bitmap,0,0)
    return
   }catch{
    if(!current())return
    cached=null
   }finally{bitmap?.close()}
  }
  const frame=make(),scale=Math.min(336/frame.width,272/frame.height)
  thumb.width=Math.round(frame.width*scale)
  thumb.height=Math.round(frame.height*scale)
  const c=thumb.getContext('2d')
  c.scale(scale,scale)
  render(c,null,frame)
  // Keep only built-in previews costly to redraw, and only when PNG halves their size.
  if(!current||frame.layers.length<60||!globalThis.createImageBitmap)return
  const limit=thumb.width*thumb.height*2
  thumb.toBlob?.(png=>{if(png&&png.size<=limit)cached=png})
 }
 return thumb
}

let galleryObserver
document.getElementById('templates').onclick=()=>{
 const gallery=$('gallery'),dialog=$('library')
 if(!gallery.children.length){
  for(const [name,make] of templates){
   const button=document.createElement('button')
   button.append(templateThumbnail(make),name)
   button.onclick=()=>{
    dialog.close()
    replaceDocument(make(),name)
   }
   gallery.append(button)
  }
  dialog.addEventListener('close',()=>{
   // close is queued, so a same-turn reopen must keep its thumbnails
   if(dialog.open)return
   galleryObserver?.disconnect()
   for(const thumb of gallery.querySelectorAll('canvas'))if(thumb.width)thumb.width=thumb.height=0
  })
 }
 dialog.showModal()
 galleryObserver?.disconnect()
 const thumbs=gallery.querySelectorAll('canvas')
 if(!globalThis.IntersectionObserver){
  for(const thumb of thumbs)thumb.paint()
  return
 }
 galleryObserver=new IntersectionObserver((entries,observer)=>{
  const alive=()=>dialog.open&&observer===galleryObserver
  if(!alive())return
  for(const {isIntersecting,target} of entries)if(isIntersecting){
   target.paint(alive)
   observer.unobserve(target)
  }
 },{root:dialog})
 for(const thumb of thumbs)galleryObserver.observe(thumb)
}
