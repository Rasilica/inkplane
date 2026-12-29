#!/bin/sh
# Pass a trusted single-frame Figma Design fixture. Never distribute its copies.
set -eu
f=fig/target/release/inkplane-fig
d=$(mktemp -d)
trap 'rm -rf "$d"' EXIT
base=${1:?single-frame .fig required}
cat >"$d/input.json" <<'JSON'
{"version":1,"width":400,"height":300,"background":"#eeddff","assets":{"1":"data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR4AWJiYGD4DwAAAP//cGajQwAAAAZJREFUAwABDgEC81VxbAAAAABJRU5ErkJggg=="},"layers":[
{"kind":"rect","x":40,"y":20,"w":30,"h":40,"color":"#113355","stroke":0,"group":1,"style":{"rotation":37}},
{"kind":"ellipse","x":120,"y":90,"w":20,"h":20,"color":"#22AA55","stroke":3,"group":1},
{"kind":"text","x":120,"y":90,"w":150,"h":70,"color":"#22AA55","stroke":0,"style":{"rotation":-90,"alignText":"right","fontSize":24,"leading":145,"tracking":-2,"font":"serif"},"text":"한글\nTest","bold":true},
{"kind":"image","image":{"id":1,"zoom":100,"fx":50,"fy":50},"x":0,"y":0,"w":30,"h":30,"color":"#000000","stroke":0},
{"kind":"path","points":[[0,0,0,0],[10000,0,0,0],[5000,10000,0,0]],"x":5,"y":20,"w":60,"h":80,"color":"#FF0000","stroke":0}]}
JSON
for change in 's/zoom":100/zoom":150/' 's/ErkJggg==//' 's/5000,10000,0,0/5000,10000,1,0/'; do
  sed "$change" "$d/input.json" >"$d/bad.json"
  if "$f" --append "$base" "$d/bad.json" "$d/bad.fig"; then exit 1; fi
  test ! -e "$d/bad.fig"
done
for i in 1 2 3 4 5 6 7 8; do
  "$f" --append "$base" "$d/input.json" "$d/$i.fig"
  base="$d/$i.fig"
done
if "$f" "$base" "$d/all.json"; then exit 1; fi
test ! -e "$d/all.json"
"$f" --frames 2-9 "$base" "$d/eight.json"
"$f" --frames 9 "$base" "$d/one.json"
node - "$d" <<'JS'
const assert=require('node:assert/strict')
const read=name=>JSON.parse(require('fs').readFileSync(process.argv[2]+'/'+name+'.json','utf8'))
const {frames,assets}=read('eight'),one=read('one')
assert.equal(frames.length,8)
assert.deepEqual({...frames[7],assets},one)
const [,rect,ellipse,text,image,path]=one.layers
assert.equal(one.assets[image.image.id],read('input').assets[1])
assert.deepEqual(path.points,read('input').layers[4].points)
assert.ok(rect.group && rect.group===ellipse.group && !text.group)
assert.deepEqual([rect.x,rect.y,rect.style.rotation,ellipse.stroke],[40,20,37,3])
assert.equal(text.text,'한글\nTest')
for(const [k,v] of Object.entries(read('input').layers[2].style))assert.equal(text.style[k],v)
JS
