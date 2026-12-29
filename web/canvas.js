function draw(c,l){
 if(l.hidden)return
 const {x,y,w,h,style:s={}}=l
 c.save()
 c.translate(x+w/2,y+h/2)
 c.rotate((s.rotation||0)*Math.PI/180)
 c.scale(s.flipX?-1:1,s.flipY?-1:1)
 c.translate(-x-w/2,-y-h/2)
 c.globalAlpha=(s.opacity??100)/100
 if(s.mask){
  c.beginPath()
  if(s.mask==='ellipse')c.ellipse(x+w/2,y+h/2,w/2,h/2,0,0,Math.PI*2)
  else{c.moveTo(x+w/2,y);c.lineTo(x+w,y+h/2);c.lineTo(x+w/2,y+h);c.lineTo(x,y+h/2);c.closePath()}
  c.clip()
 }
 const scale=Math.hypot(c.getTransform().a,c.getTransform().b)
 if(s.shadow){
  c.shadowColor='#0008'
  c.shadowBlur=s.shadow*scale
  c.shadowOffsetY=s.shadow*scale*.65
 }
 if(s.blur&&!('filter' in c))blurLayer(c,l,s,scale)
 else{
  if(s.blur)c.filter='blur('+s.blur*scale+'px)'
  drawContent(c,l,s)
 }
 c.restore()
}
function blurLayer(c,l,s,scale){
 const pad=2*s.blur+l.stroke
 const w=l.w+2*pad,h=l.h+2*pad
 // shortcut: cap fallback scratch storage at 4 MiB until tiled rendering is needed.
 const ratio=Math.min(scale,1024/w,1024/h)
 const tmp=document.createElement('canvas')
 tmp.width=Math.min(1024,Math.ceil(w*ratio))
 tmp.height=Math.min(1024,Math.ceil(h*ratio))
 const t=tmp.getContext('2d')
 t.scale(ratio,ratio)
 t.translate(pad-l.x,pad-l.y)
 drawContent(t,l,s)
 const pixels=t.getImageData(0,0,tmp.width,tmp.height)
 const ptr=wasm.buffer(pixels.data.length)
 new Uint8Array(wasm.memory.buffer,ptr,pixels.data.length).set(pixels.data)
 if(!wasm.blur(tmp.width,tmp.height,Math.max(1,Math.round(s.blur*ratio))))throw Error('블러 처리 실패')
 pixels.data.set(new Uint8Array(wasm.memory.buffer,ptr,pixels.data.length))
 t.putImageData(pixels,0,0)
 c.drawImage(tmp,l.x-pad,l.y-pad,tmp.width/ratio,tmp.height/ratio)
 tmp.width=0
}
function drawContent(c,l,s){
 const {kind,x,y,w,h,color,stroke}=l
 if(l.image){
  const {id,zoom,fx,fy}=l.image
  const img=pictures.get(id).bitmap
  const scale=Math.max(w/img.width,h/img.height)*zoom/100
  const sw=Math.min(img.width,w/scale),sh=Math.min(img.height,h/scale)
  c.drawImage(img,(img.width-sw)*fx/100,(img.height-sh)*fy/100,sw,sh,x,y,w,h)
  return
 }
 c.fillStyle=color
 if(s.gradient){
  const g=c.createLinearGradient(x,y,x+w,y+h)
  g.addColorStop(0,color);g.addColorStop(1,s.gradient)
  c.fillStyle=g
 }
 if(kind==='path')return drawPath(c,l)
 if(kind==='text'){
  const size=s.fontSize||h,align=s.alignText||'left'
  c.font=(l.bold?'bold ':'')+size+'px '+(s.font||'Arial, sans-serif')
  c.textBaseline='middle'
  c.textAlign=align
  c.letterSpacing=(s.tracking||0)+'px'
  const tx=x+(align==='center'?w/2:align==='right'?w:0)
  l.text.split('\n').forEach((line,i)=>c.fillText(line,tx,y+size*(.54+i*(s.leading||120)/100),w))
  return
 }
 c.beginPath()
 const path=d=>{
  if(kind==='rect')c.rect(x+d,y+d,w-2*d,h-2*d)
  else{c.moveTo(x+w-d,y+h/2);c.ellipse(x+w/2,y+h/2,w/2-d,h/2-d,0,0,Math.PI*2)}
 }
 path(0)
 if(stroke && stroke*2<Math.min(w,h))path(stroke)
 c.fill('evenodd')
}
function render(c,preview,frame=doc){
 c.save()
 c.fillStyle=frame.background
 c.fillRect(0,0,frame.width,frame.height)
 c.beginPath()
 c.rect(0,0,frame.width,frame.height)
 c.clip()
 frame.layers.forEach((l,i)=>{
  if(preview?.moving&&selection.has(i)){
   c.save()
   c.translate(preview.dx,preview.dy)
   draw(c,l)
   c.restore()
  }else draw(c,i===preview?.index?preview.layer:l)
 })
 if(preview?.index===-1)draw(c,preview.layer)
 c.restore()
}
function corners(l){return [[l.x,l.y],[l.x+l.w,l.y],[l.x,l.y+l.h],[l.x+l.w,l.y+l.h]]}
function paint(){
 if(!doc)return
 const ratio=devicePixelRatio||1
 ctx.setTransform(ratio,0,0,ratio,0,0)
 ctx.clearRect(0,0,canvas.width,canvas.height)
 ctx.fillStyle='#aaaab4'
 ctx.font='12px system-ui'
 ctx.fillText('아트보드   '+doc.width+' × '+doc.height,ox,oy-10)
 ctx.translate(ox,oy)
 ctx.scale(zoom,zoom)
 const accelerated=paintBatch()
 canvas.dataset.mode=accelerated?'gpu':'canvas'
 if(!accelerated)render(ctx,drag)
 drawPeer()
 ctx.strokeStyle='#8260ff'
 ctx.lineWidth=1.5/zoom
 if(drag?.moving){
  ctx.save()
  ctx.strokeStyle='#ff3088'
  ctx.lineWidth=1.25/zoom
  ctx.beginPath()
  if(Number.isFinite(drag.gx)){
   ctx.moveTo(drag.gx,-oy/zoom)
   ctx.lineTo(drag.gx,(canvas.clientHeight-oy)/zoom)
  }
  if(Number.isFinite(drag.gy)){
   ctx.moveTo(-ox/zoom,drag.gy)
   ctx.lineTo((canvas.clientWidth-ox)/zoom,drag.gy)
  }
  ctx.stroke()
  ctx.restore()
  ctx.translate(drag.dx,drag.dy)
 }
 const l=drag?.layer||pick()
 if(drag?.marquee){
  const {x,y,w,h}=drag
  ctx.fillStyle='#8260ff20'
  ctx.fillRect(x,y,w,h)
  ctx.strokeRect(x,y,w,h)
 }else if(l&&!l.hidden){
  ctx.strokeRect(l.x,l.y,l.w,l.h)
  ctx.fillStyle='white'
  for(const [x,y] of corners(l)){
   ctx.fillRect(x-4/zoom,y-4/zoom,8/zoom,8/zoom)
   ctx.strokeRect(x-4/zoom,y-4/zoom,8/zoom,8/zoom)
  }
 }else if(selection.size>1){
  for(const i of selection){
   const item=doc.layers[i]
   if(!item.hidden)ctx.strokeRect(item.x,item.y,item.w,item.h)
  }
  const box=bounds()
  ctx.setLineDash([5/zoom,4/zoom])
  ctx.strokeRect(box.x,box.y,box.w,box.h)
  ctx.setLineDash([])
 }
 showNodes()
 $('fit').textContent=Math.round(zoom*100)+'%'
}
function fit(){
 autoFit=true
 zoom=Math.max(.01,Math.min(2,(canvas.clientWidth-76)/doc.width,(canvas.clientHeight-174)/doc.height))
 ox=(canvas.clientWidth-zoom*doc.width)/2
 oy=(canvas.clientHeight-zoom*doc.height)/2-6
 paint()
}
function resize(){
 canvas.width=Math.round(canvas.clientWidth*devicePixelRatio)
 canvas.height=Math.round(canvas.clientHeight*devicePixelRatio)
 if(autoFit)fit()
 else paint()
}
function magnify(factor,x=canvas.clientWidth/2,y=canvas.clientHeight/2){
 const z=Math.min(16,Math.max(.01,zoom*factor))
 ox=x-(x-ox)*z/zoom
 oy=y-(y-oy)*z/zoom
 zoom=z
 autoFit=false
 paint()
}
function point(e){
 const box=canvas.getBoundingClientRect()
 return [(e.clientX-box.left-ox)/zoom,(e.clientY-box.top-oy)/zoom]
}
canvas.onwheel=e=>{
 e.preventDefault()
 if(!drag)magnify(Math.exp(-.002*e.deltaY),e.offsetX,e.offsetY)
}
function handle(x,y){
 const l=pick()
 if(!l||l.hidden)return -1
 return corners(l).findIndex(([a,b])=>Math.hypot(a-x,b-y)*zoom<8)
}
canvas.onpointerdown=e=>{
 if(drag||e.button>1)return
 closePanels()
 canvas.focus()
 const [x,y]=point(e)
 canvas.setPointerCapture(e.pointerId)
 const start={id:e.pointerId,x,y}
 if(space||tool==='hand'||e.button===1){
  drag={...start,pan:true,cx:e.clientX-ox,cy:e.clientY-oy}
  return
 }
 if(penDown({...start,alt:e.altKey}))return
 if(tool!=='select'){
  const size=tool==='text'?[280,60]:[160,120]
  drag={...start,index:-1,layer:newLayer(tool,Math.round(x),Math.round(y),...size)}
  paint()
  return
 }
 const index=wasm.pick(x,y)
 if(e.shiftKey&&index>=0){toggle(index);return}
 const corner=handle(x,y)
 if(corner!==-1){
  drag={...start,index:single(),layer:pick(),corner}
 }else if(index===-1){
  choose(-1)
  drag={...start,marquee:true,w:0,h:0}
 }else{
  if(!selection.has(index))choose(index)
  if(doc.layout)return
  const ptr=wasm.buffer(doc.layers.length)
  const mask=new Uint8Array(wasm.memory.buffer,ptr,doc.layers.length)
  mask.fill(0)
  for(const i of selection)mask[i]=1
  wasm.prepare_snap()
  drag={...start,moving:true,dx:0,dy:0,rawX:0,rawY:0}
 }
}
function updateSnap(alt){
 drag.dx=drag.rawX
 drag.dy=drag.rawY
 drag.gx=drag.gy=NaN
 if(alt)return
 const ptr=wasm.snap(drag.dx,drag.dy,zoom)
 const data=new DataView(wasm.memory.buffer,ptr,16)
 drag.dx=data.getInt32(0,true)
 drag.gx=data.getFloat32(4,true)
 drag.dy=data.getInt32(8,true)
 drag.gy=data.getFloat32(12,true)
}
for(const type of ['keydown','keyup'])window.addEventListener(type,e=>{
 if(e.key==='Alt'&&drag?.moving&&!e.repeat){
  updateSnap(e.altKey)
  paint()
 }
})
canvas.onpointerleave=()=>presence(null)
canvas.onpointermove=e=>{
 if(shared&&e.timeStamp-(shared.sentAt??-100)>40){shared.sentAt=e.timeStamp;presence(point(e))}
 const [x,y]=point(e)
 if(!drag){
  if(tool==='select'&&!space){
   const k=handle(x,y)
   canvas.style.cursor=k<0?'default':k===0||k===3?'nwse-resize':'nesw-resize'
  }
  return
 }
 if(drag.id!==e.pointerId)return
 if(drag.pen)penMove(x,y)
 else if(drag.pan){
  autoFit=false
  ox=e.clientX-drag.cx
  oy=e.clientY-drag.cy
 }else if(drag.marquee){
  drag.w=x-drag.x
  drag.h=y-drag.y
 }else if(drag.moving){
  drag.rawX=Math.round(x-drag.x)
  drag.rawY=Math.round(y-drag.y)
  updateSnap(e.altKey)
 }else{
  const [a,b]=drag.index<0?[drag.x,drag.y]:corners(pick())[3-drag.corner]
  const w=Math.max(1,Math.round(Math.abs(x-a))),h=Math.max(1,Math.round(Math.abs(y-b)))
  if(drag.index<0&&Math.max(w,h)*zoom<4)return
  drag.layer={...drag.layer,x:Math.round(Math.min(a,x)),y:Math.round(Math.min(b,y)),w,h}
 }
 paint()
}
canvas.onpointerup=e=>{
 if(!drag||drag.id!==e.pointerId)return
 const d=drag
 drag=null
 if(d.pen)return penUp(d)
 if(d.pan)return
 if(d.marquee){
  const x=Math.min(d.x,d.x+d.w),y=Math.min(d.y,d.y+d.h)
  selectVisible(l=>l.x>=x&&l.y>=y&&l.x+l.w<=x+Math.abs(d.w)&&l.y+l.h<=y+Math.abs(d.h))
 }else if(d.moving)move(d.dx,d.dy)
 else if(d.index<0)append(d.layer)
 else patch(d.layer)
 paint()
}
canvas.onlostpointercapture=canvas.onpointercancel=()=>{drag=null;paint()}
canvas.ondblclick=()=>{if(pick()?.kind==='text')editText()}
