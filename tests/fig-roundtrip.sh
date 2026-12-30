#!/bin/sh
# Pass a trusted single-frame Figma Design fixture. Never distribute its copies.
set -eu
f=fig/target/release/inkplane-fig
d=$(mktemp -d)
trap 'rm -rf "$d"' EXIT
base=${1:?single-frame .fig required}
cat >"$d/input.json" <<'JSON'
{"version":1,"width":400,"height":300,"background":"#eeddff","assets":{"1":"data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR4AWJiYGD4DwAAAP//cGajQwAAAAZJREFUAwABDgEC81VxbAAAAABJRU5ErkJggg=="},"layers":[
{"kind":"rect","name":"패널 / 왼쪽 🎛","x":40,"y":20,"w":30,"h":40,"color":"#113355","stroke":0,"group":1,"style":{"rotation":37,"radius":8,"innerShadow":{"color":"#123456","opacity":42,"x":-4,"y":3,"blur":8,"spread":2},"border":{"width":5,"color":"#abCDef","align":"center","opacity":37}}},
{"kind":"ellipse","x":120,"y":90,"w":20,"h":20,"color":"#22AA55","stroke":3,"group":1},
{"kind":"text","name":"Title \"FM\"","x":120,"y":90,"w":150,"h":70,"color":"#22AA55","stroke":0,"style":{"rotation":-90,"alignText":"right","fontSize":24,"leading":145,"tracking":-2,"font":"serif"},"text":"한글\nTest","bold":true},
{"kind":"image","name":"Artwork <1>","image":{"id":1,"zoom":100,"fx":50,"fy":50},"x":0,"y":0,"w":30,"h":30,"color":"#000000","stroke":0,"style":{"radius":5,"border":{"width":1,"color":"#ffffff","align":"inside","opacity":100}}},
{"kind":"path","name":"Tuner / Pointer","points":[[0,0,0,0],[10000,0,0,0],[5000,10000,0,0]],"x":5,"y":20,"w":60,"h":80,"color":"#FF0000","stroke":0},
{"kind":"ellipse","name":"LED","x":25,"y":40,"w":30,"h":80,"color":"#0000ff","stroke":0,"style":{"gradient":"#55ff00","border":{"color":"#123456","width":128,"align":"outside","opacity":1}}}]}
JSON
for change in 's/"spread":2/"spread":65/' \
  's/"name":"LED"/"name":" "/' 's/"radius":8/"radius":8193/' 's/"rotation":37/"rotation":37,"opacity":50/' 's/"width":5,/"width":0,/' 's/zoom":100/zoom":150/' 's/ErkJggg==//' 's/5000,10000,0,0/5000,10000,1,0/'; do
  sed "$change" "$d/input.json" >"$d/bad.json"
  if "$f" --append "$base" "$d/bad.json" "$d/bad.fig"; then exit 1; fi
  test ! -e "$d/bad.fig"
done
printf '%s\n' '{"version":1,"width":200,"height":100,"background":"#DD7788","layers":[]}' > "$d/empty.json"
"$f" --append "$base" "$d/empty.json" "$d/blank.fig"
"$f" --frames 2 "$d/blank.fig" "$d/background.json"
for i in 1 2 3 4 5 6 7 8; do
  "$f" --append "$base" "$d/input.json" "$d/$i.fig"
  base="$d/$i.fig"
done
if "$f" "$base" "$d/all.json"; then exit 1; fi
test ! -e "$d/all.json"
"$f" --frames 2-9 "$base" "$d/eight.json"
"$f" --frames 9 "$base" "$d/one.json"
"$f" --append "$base" "$d/one.json" "$d/again.fig"
"$f" --frames 10 "$d/again.fig" "$d/again.json"
node - "$d" <<'JS'
const assert=require('node:assert/strict')
const read=name=>JSON.parse(require('fs').readFileSync(process.argv[2]+'/'+name+'.json','utf8'))
assert.deepEqual(read('empty'),read('background'))
const {frames,assets}=read('eight'),one=read('one')
assert.equal(frames.length,8)
assert.deepEqual({...frames[7],assets},one)
assert.equal(one.layers.length,read('input').layers.length)
assert.equal(one.background,'#EEDDFF')
assert.deepEqual(read('again'),one)
const [rect,ellipse,text,image,path,extra]=one.layers
assert.deepEqual([rect.style.radius,image.style.radius,extra.style.gradient],[8,5,'#55FF00'])
for (const frame of frames) {
 assert.equal(frame.layers.length,6)
 assert.deepEqual(frame.layers[0].style.innerShadow,read('input').layers[0].style.innerShadow)
 assert.deepEqual(frame.layers.map(l=>l.name),read('input').layers.map(l=>l.name))
 assert.equal(frame.background,'#EEDDFF')
 for (const i of [0,3,5]) {
  const b=read('input').layers[i].style.border
  assert.deepEqual(frame.layers[i].style.border,{...b,color:b.color.toUpperCase()})
 }
}
assert.equal(one.assets[image.image.id],read('input').assets[1])
assert.deepEqual(path.points,read('input').layers[4].points)
assert.ok(rect.group && rect.group===ellipse.group && !text.group)
assert.deepEqual([rect.x,rect.y,rect.style.rotation,ellipse.stroke],[40,20,37,3])
assert.equal(text.text,'한글\nTest')
for(const [k,v] of Object.entries(read('input').layers[2].style))assert.equal(text.style[k],v)
JS
