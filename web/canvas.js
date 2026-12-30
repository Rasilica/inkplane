const GLASS_SIDE=768
let paintScratch
// Reuse one bounded surface for effects and, on effect-free frames, partial redraw.
function scratch2D(w,h,grow=false,tmp=paintScratch??=document.createElement('canvas')){
 if(grow){w=Math.max(w,tmp.width);h=Math.max(h,tmp.height)}
 const reuse=tmp.width===w&&tmp.height===h
 if(tmp.width!==w)tmp.width=w
 if(tmp.height!==h)tmp.height=h
 const c=tmp.getContext('2d',{willReadFrequently:true})
 if(reuse){
  c.setTransform(1,0,0,1,0,0)
  c.clearRect(0,0,w,h)
 }
 return c
}
let queuedPaint=0,canvasDensity=0
// Continuous input paints once per frame; any direct paint() drops the queued one.
function schedulePaint(){queuedPaint||=requestAnimationFrame(paint)}
function shapeOutline(c,kind,x,y,w,h,r=0){
 if(kind==='ellipse'){c.moveTo(x+w,y+h/2);c.ellipse(x+w/2,y+h/2,w/2,h/2,0,0,Math.PI*2)}
 else if(r>0)c.roundRect(x,y,w,h,Math.min(r,w/2,h/2))
 else c.rect(x,y,w,h)
}
const borderOut=b=>b?.align==='outside'?b.width:b?.align==='center'?b.width/2:0
// Crisp ring over the finished fill; the caller supplies transform, mask, layer alpha and blend.
function drawBorder(c,l,s){
 const {kind,x,y,w,h}=l,{color,width,opacity}=s.border
 const out=borderOut(s.border),inset=width-out
 const radius=kind==='ellipse'?0:Math.min(s.radius||0,w/2,h/2)
 const alpha=c.globalAlpha
 c.globalAlpha=alpha*opacity/100
 c.fillStyle=color
 c.beginPath()
 shapeOutline(c,kind,x-out,y-out,w+2*out,h+2*out,radius&&radius+out)
 if(2*inset<Math.min(w,h))shapeOutline(c,kind,x+inset,y+inset,w-2*inset,h-2*inset,radius-inset)
 c.fill('evenodd')
 c.globalAlpha=alpha
}
function filterPixels(t,filter,...args){
 const {width,height}=t.canvas
 const pixels=t.getImageData(0,0,width,height)
 const ptr=wasm.buffer(pixels.data.length)
 if(!ptr)throw Error('블러 처리 실패')
 new Uint8Array(wasm.memory.buffer,ptr,pixels.data.length).set(pixels.data)
 if(!filter(width,height,...args))throw Error('블러 처리 실패')
 // The filter may have grown linear memory and detached the original view.
 const result=new Uint8ClampedArray(wasm.memory.buffer,ptr,pixels.data.length)
 t.putImageData(new ImageData(result,width,height),0,0)
}
// Inside-only effect of filled rects, ellipses and images; the caller supplies transform, mask, layer alpha and blend.
function drawInnerShadow(c,l,s,scale){
 const {kind,x,y,w,h}=l,{color,opacity,blur,spread,x:dx,y:dy}=s.innerShadow
 if(!c.globalAlpha||!(blur||spread||dx||dy))return
 const radius=kind==='ellipse'?0:Math.max(0,Math.min(s.radius||0,w/2,h/2))
 const hx=x+dx+spread,hy=y+dy+spread,hw=w-2*spread,hh=h-2*spread
 // Everything in the given box except the hole; a vanished hole fills it all.
 const ring=(t,...box)=>{
  t.fillStyle=color
  t.beginPath()
  t.rect(...box)
  if(hw>0&&hh>0)shapeOutline(t,kind,hx,hy,hw,hh,Math.max(0,radius-spread))
  t.fill('evenodd')
 }
 const alpha=c.globalAlpha
 if(!blur){
  c.save()
  c.beginPath()
  shapeOutline(c,kind,x,y,w,h,radius)
  c.clip()
  c.globalAlpha=alpha*opacity/100
  ring(c,x-1,y-1,w+2,h+2)
  c.restore()
  return
 }
 // shortcut: at most one sample per design pixel and GLASS_SIDE per side; tile oversized shapes if needed.
 const ratio=Math.min(1,scale,(GLASS_SIDE-5)/(w+4*blur),(GLASS_SIDE-5)/(h+4*blur))
 const sw=Math.max(1,Math.round(w*ratio)),sh=Math.max(1,Math.round(h*ratio))
 const rx=sw/w,ry=sh/h
 const soft=Math.max(1,Math.round(blur*ratio)),pad=2*soft
 const t=scratch2D(sw+2*pad,sh+2*pad),tmp=t.canvas
 const local=new DOMMatrix().translate(pad,pad).scale(rx,ry).translate(-x,-y)
 t.setTransform(local)
 ring(t,x-pad/rx,y-pad/ry,tmp.width/rx,tmp.height/ry)
 filterPixels(t,wasm.blur,soft)
 const pattern=c.createPattern(tmp,'no-repeat')
 pattern.setTransform(local.inverse())
 c.globalAlpha=alpha*opacity/100
 c.fillStyle=pattern
 c.beginPath()
 shapeOutline(c,kind,x,y,w,h,radius)
 c.fill()
 c.globalAlpha=alpha
}
function draw(c,l,view,frame,replay,index){
 if(l.hidden)return
 if(l.kind==='rect'&&!l.style&&!l.stroke){
  c.fillStyle=l.color
  // Keep path antialiasing at fractional zoom, including scaled exports.
  c.beginPath()
  c.rect(l.x,l.y,l.w,l.h)
  c.fill('evenodd')
  return
 }
 const {x,y,w,h,style:s={}}=l
 // Saving the entire native drawing state per shape can retain hundreds of MiB in long drags.
 if((l.kind==='rect'||l.kind==='ellipse')&&!(s.rotation||s.flipX||s.flipY||s.mask||s.shadow||s.blur||s.glass)){
  const alpha=c.globalAlpha,op=c.globalCompositeOperation
  if(s.opacity!=null)c.globalAlpha=s.opacity/100
  if(s.blend)c.globalCompositeOperation=s.blend
  drawContent(c,l,s)
  if(s.innerShadow&&!l.stroke)drawInnerShadow(c,l,s,Math.hypot(view.a,view.b))
  if(s.border)drawBorder(c,l,s)
  if(s.opacity!=null)c.globalAlpha=alpha
  if(s.blend)c.globalCompositeOperation=op
  return
 }
 c.save()
 c.translate(x+w/2,y+h/2)
 c.rotate((s.rotation||0)*Math.PI/180)
 c.scale(s.flipX?-1:1,s.flipY?-1:1)
 c.translate(-x-w/2,-y-h/2)
 c.globalAlpha=(s.opacity??100)/100
 if(s.blend)c.globalCompositeOperation=s.blend
 if(s.mask){
  c.beginPath()
  if(s.mask==='ellipse')c.ellipse(x+w/2,y+h/2,w/2,h/2,0,0,Math.PI*2)
  else if(s.mask==='hexagon'){
   c.moveTo(x+w/4,y);c.lineTo(x+w*.75,y);c.lineTo(x+w,y+h/2)
   c.lineTo(x+w*.75,y+h);c.lineTo(x+w/4,y+h);c.lineTo(x,y+h/2);c.closePath()
  }
  else{c.moveTo(x+w/2,y);c.lineTo(x+w,y+h/2);c.lineTo(x+w/2,y+h);c.lineTo(x,y+h/2);c.closePath()}
  c.clip()
 }
 const matrix=s.rotation&&(s.shadow||s.blur||s.glass)?c.getTransform():view
 const scale=Math.hypot(matrix.a,matrix.b)
 if(s.shadow){
  c.shadowColor='#0008'
  c.shadowBlur=s.shadow*scale
  c.shadowOffsetY=s.shadow*scale*.65
 }
 if(s.glass&&!l.stroke&&(l.kind==='rect'||l.kind==='ellipse'))drawGlass(c,l,s,scale,view,frame,replay,index)
 else if(s.blur&&!('filter' in c))blurLayer(c,l,s,scale)
 else{
  if(s.blur)c.filter='blur('+s.blur*scale+'px)'
  drawContent(c,l,s)
 }
 const inner=s.innerShadow&&!l.stroke&&(l.kind==='rect'||l.kind==='ellipse'||l.kind==='image')
 if(inner||s.border){
  // The fill already cast the shadow and took the blur.
  c.shadowColor='transparent'
  if(s.blur&&'filter' in c)c.filter='none'
  if(inner)drawInnerShadow(c,l,s,scale)
  if(s.border)drawBorder(c,l,s)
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
 filterPixels(t,wasm.blur,Math.max(1,Math.round(s.blur*ratio)))
 c.drawImage(tmp,l.x-pad,l.y-pad,tmp.width/ratio,tmp.height/ratio)
 tmp.width=0
}
let lensBackdrop
// Include the sources of lower panes, even when those panes are also offscreen.
function lensTile(view,frame,preview,index,box){
 let {left,top,right,bottom}=box
 for(let i=index-1;i>=0;i--){
  const l=i===preview?.index?preview.layer:frame.layers[i],g=l.style?.glass
  if(!g||l.hidden)continue
  const shift=preview?.moving&&selection.has(i)
  const x=view.e+view.a*(l.x+l.w/2+(shift?preview.dx:0))
  const y=view.f+view.d*(l.y+l.h/2+(shift?preview.dy:0))
  const radius=view.a*Math.hypot(l.w,l.h)/2
  if(x+radius<left||x-radius>right||y+radius<top||y-radius>bottom)continue
  const reach=(radius+2*view.a*g.blur)*100/(g.magnification??100)+1
  left=Math.min(left,x-reach);right=Math.max(right,x+reach)
  top=Math.min(top,y-reach);bottom=Math.max(bottom,y+reach)
 }
 left=Math.floor(Math.max(left,view.e));top=Math.floor(Math.max(top,view.f))
 right=Math.ceil(Math.min(right,view.e+view.a*frame.width))
 bottom=Math.ceil(Math.min(bottom,view.f+view.d*frame.height))
 const w=right-left,h=bottom-top
 const k=Math.min(1,GLASS_SIDE/w,GLASS_SIDE/h)
 const surface=lensBackdrop??=document.createElement('canvas')
 const b=scratch2D(Math.min(GLASS_SIDE,Math.ceil(w*k)),Math.min(GLASS_SIDE,Math.ceil(h*k)),false,surface)
 const tile=new DOMMatrix().scale(k).translate(-left,-top)
 b.setTransform(tile.multiply(view))
 return {left,top,right,bottom,b,inverse:tile.inverse(),next:0}
}
// A panned lens can show pixels beyond the canvas. Share the backdrop within this render.
function offscreenLens(canvas,view,frame,replay,index,m,cx,cy,halfW,halfH){
 if(canvas===lensBackdrop)return
 const {x,y}=m.transformPoint({x:cx,y:cy})
 const dx=Math.abs(m.a)*halfW+Math.abs(m.c)*halfH+1
 const dy=Math.abs(m.b)*halfW+Math.abs(m.d)*halfH+1
 const left=Math.max(Math.floor(view.e),Math.floor(x-dx)),top=Math.max(Math.floor(view.f),Math.floor(y-dy))
 const right=Math.min(Math.ceil(view.e+view.a*frame.width),Math.ceil(x+dx))
 const bottom=Math.min(Math.ceil(view.f+view.d*frame.height),Math.ceil(y+dy))
 if(left>=0&&top>=0&&right<=canvas.width&&bottom<=canvas.height)return
 if(right<=left||bottom<=top)return
 let tile=replay.tile
 if(!tile||left<tile.left||right>tile.right||top<tile.top||bottom>tile.bottom){
  tile=replay.tile=lensTile(view,frame,replay.preview,index,{left,top,right,bottom})
 }
 render(tile.b,replay.preview,frame,null,index,tile.next)
 tile.next=index
 return tile.inverse
}
// Refracts what is already painted under the layer, sampled into the layer's unrotated space.
function drawGlass(c,l,s,scale,view,frame,replay,index){
 const {kind,x,y,w,h}=l,{blur,refraction,highlight,tint,lightAngle=225,dispersion=0,magnification=100,saturation=100}=s.glass
 if(s.opacity===0)return
 // A clear point in a full tint still shows the glass under it.
 if(tint===100&&opaqueGradient(s.gradient))return drawContent(c,l,s)
 // A blended pane changes pixels even as a plain copy of its backdrop.
 const filter=blur||refraction||highlight||saturation!==100
 if(!(filter||tint||s.shadow||s.blend||magnification!==100))return
 // Sample clear lenses at display resolution. Filtered rims use design pixels.
 const ratio=Math.min(!filter&&magnification>100?scale:1,scale,(GLASS_SIDE-5)/(w+4*blur),(GLASS_SIDE-5)/(h+4*blur))
 const sw=Math.max(1,Math.round(w*ratio)),sh=Math.max(1,Math.round(h*ratio))
 const rx=sw/w,ry=sh/h
 const soft=blur&&Math.max(1,Math.round(blur*ratio)),pad=2*soft
 const m=c.getTransform()
 // Device box of the local rect grown by (dx,dy), limited to the visible part of the frame.
 const visible=(dx,dy)=>{
  const points=[[x-dx,y-dy],[x+w+dx,y-dy],[x-dx,y+h+dy],[x+w+dx,y+h+dy]].map(([px,py])=>m.transformPoint({x:px,y:py}))
  const xs=points.map(p=>p.x),ys=points.map(p=>p.y)
  const left=Math.max(0,Math.ceil(view.e-.001),Math.floor(Math.min(...xs)))
  const top=Math.max(0,Math.ceil(view.f-.001),Math.floor(Math.min(...ys)))
  const right=Math.min(c.canvas.width,Math.floor(view.a*frame.width+view.e+.001),Math.ceil(Math.max(...xs)))
  const bottom=Math.min(c.canvas.height,Math.floor(view.d*frame.height+view.f+.001),Math.ceil(Math.max(...ys)))
  return right>left&&bottom>top&&[left,top,right-left,bottom-top]
 }
 if(!visible(0,0))return
 const cx=x+w/2,cy=y+h/2,zoom=magnification/100
 const tile=zoom>1&&offscreenLens(c.canvas,view,frame,replay,index,m,cx,cy,(w/2+pad/rx)/zoom,(h/2+pad/ry)/zoom)
 const t=scratch2D(sw+2*pad,sh+2*pad),glassScratch=t.canvas
 const local=new DOMMatrix().translate(pad,pad).scale(rx,ry).translate(-x,-y)
 // Magnify only the backdrop. The tint, border and optical rim stay in shape space.
 const sample=zoom===1?local:local.translate(cx,cy).scale(zoom).translate(-cx,-cy)
 const pixels=sample.multiply(m.inverse())
 t.setTransform(tile?pixels.multiply(tile):pixels)
 if(tile)t.drawImage(lensBackdrop,0,0)
 else{
  const source=visible(pad/rx,pad/ry)
  t.drawImage(c.canvas,...source,...source)
 }
 const radius=kind==='rect'?Math.min((s.radius||0)*ratio,sw/2,sh/2):0
 const accelerated=filter&&!soft&&c===ctx&&tool!=='eyedropper'&&$('glassGPU').checked&&previewGlass(t,s.glass,radius,kind==='ellipse')
 if(filter&&!accelerated)filterPixels(t,wasm.glass,pad,soft,refraction,highlight,radius,kind==='ellipse',lightAngle+1,dispersion,saturation+1)
 t.setTransform(local)
 if(tint){
  t.globalAlpha=tint/100
  t.fillStyle=paintStyle(t,l,s)
  t.fillRect(x-pad/rx,y-pad/ry,glassScratch.width/rx,glassScratch.height/ry)
  t.globalAlpha=1
 }
 // The rim follows the design scale. Mask once, at the full output resolution.
 const pattern=c.createPattern(glassScratch,'no-repeat')
 pattern.setTransform(local.inverse())
 c.fillStyle=pattern
 c.beginPath()
 shapeOutline(c,kind,x,y,w,h,s.radius)
 c.fill()
}
// #rrggbb plus a 0..100 opacity; opaque colors stay as written.
function gradientColor(hex,opacity=100){
 return opacity===100?hex:hex+Math.round(opacity*255/100).toString(16).padStart(2,'0')
}
function opaqueGradient(g){
 return !g?.kind||((g.startOpacity??100)===100&&(g.endOpacity??100)===100&&g.stops.every(p=>(p.opacity??100)===100))
}
function paintStyle(c,l,s){
 const paint=s.gradient
 if(!paint)return l.color
 const {x,y,w,h}=l
 let g,end=paint
 if(typeof paint==='string')g=c.createLinearGradient(x,y,x+w,y+h)
 else{
  end=paint.end
  if(paint.kind==='linear'){
   g=c.createLinearGradient(...linearRamp(l,paint.angle))
  }else{
   const px=x+w*paint.x/100,py=y+h*paint.y/100,turn=(paint.angle||0)*Math.PI/180
   g=paint.kind==='radial'?c.createRadialGradient(px,py,0,px,py,paint.size*Math.max(w,h)/200):c.createConicGradient(turn,px,py)
  }
 }
 g.addColorStop(0,gradientColor(l.color,paint.startOpacity))
 for(const stop of paint.stops||[])g.addColorStop(stop.at/100,gradientColor(stop.color,stop.opacity))
 g.addColorStop(1,gradientColor(end,paint.endOpacity))
 return g
}
function setTextFont(c,l,s){
 c.font=(l.bold?'bold ':'')+(s.fontSize||l.h)+'px '+(s.font||'Arial, sans-serif')
 c.letterSpacing=(s.tracking||0)+'px'
}
function drawContent(c,l,s){
 const {kind,x,y,w,h,stroke}=l
 if(l.image){
  const {id,zoom,fx,fy}=l.image
  const img=pictures.get(id).bitmap
  const scale=Math.max(w/img.width,h/img.height)*zoom/100
  const sw=Math.min(img.width,w/scale),sh=Math.min(img.height,h/scale)
  const ix=(img.width-sw)*fx/100,iy=(img.height-sh)*fy/100
  if(!s.radius)return c.drawImage(img,ix,iy,sw,sh,x,y,w,h)
  // A pattern fill, unlike a clip, lets the shadow follow the rounded corners.
  const pattern=c.createPattern(img,'no-repeat')
  pattern.setTransform(new DOMMatrix([w/sw,0,0,h/sh,x-ix*w/sw,y-iy*h/sh]))
  c.fillStyle=pattern
  c.beginPath()
  shapeOutline(c,'rect',x,y,w,h,s.radius)
  c.fill()
  return
 }
 c.fillStyle=paintStyle(c,l,s)
 if(kind==='path')return drawPath(c,l)
 if(kind==='text'){
  const size=s.fontSize||h,align=s.alignText||'left'
  setTextFont(c,l,s)
  c.textBaseline='middle'
  c.textAlign=align
  const tx=x+(align==='center'?w/2:align==='right'?w:0)
  l.text.split('\n').forEach((line,i)=>c.fillText(line,tx,y+size*(.54+i*(s.leading||120)/100),w))
  return
 }
 c.beginPath()
 const radius=kind==='rect'?Math.min(s.radius||0,w/2,h/2):0
 const path=d=>shapeOutline(c,kind,x+d,y+d,w-2*d,h-2*d,radius-d)
 path(0)
 if(stroke && stroke*2<Math.min(w,h))path(stroke)
 c.fill('evenodd')
}
function render(c,preview,frame=doc,region=null,before=null,start=0){
 c.save()
 const view=c.getTransform(),replay={preview}
 if(!start){
  c.fillStyle=frame.background
  c.fillRect(0,0,frame.width,frame.height)
 }
 // Avoid intersecting two clips when the artboard already covers the viewport.
 if(!region||view.e>0||view.f>0||view.a*frame.width+view.e<c.canvas.width||view.d*frame.height+view.f<c.canvas.height){
  c.beginPath()
  c.rect(0,0,frame.width,frame.height)
  c.clip()
 }
 // Visible artboard area; only an axis-aligned view that hides part of it is worth culling.
 const {a,b,c:skew,d,e,f}=view
 const area=region||{left:0,top:0,right:c.canvas.width,bottom:c.canvas.height}
 const left=(area.left-e)/a,top=(area.top-f)/d,right=(area.right-e)/a,bottom=(area.bottom-f)/d
 const cull=!b&&!skew&&a>0&&d>0&&(left>0||top>0||right<frame.width||bottom<frame.height)
 // One device pixel of slack keeps antialiased edges, including those on the artboard clip.
 const x0=Math.max(0,left)-1/a,y0=Math.max(0,top)-1/d
 const x1=Math.min(frame.width,right)+1/a,y1=Math.min(frame.height,bottom)+1/d
 // Rects, ellipses and images stay in their box, grown by an outer border, unless rotated, shadowed or blurred.
 const seen=(l,dx=0,dy=0)=>{
  if(!cull||l.kind!=='rect'&&l.kind!=='ellipse'&&l.kind!=='image'||
   l.style?.rotation||l.style?.shadow||l.style?.blur)return true
  const out=borderOut(l.style?.border)
  return l.x+dx-out<=x1&&l.x+l.w+dx+out>=x0&&l.y+dy-out<=y1&&l.y+l.h+dy+out>=y0
 }
 const moving=!!preview?.moving
 let translated=false
 for(let i=start,n=before??frame.layers.length;i<n;i++){
  const l=frame.layers[i],shift=moving&&selection.has(i)
  const shown=i===preview?.index?preview.layer:l
  if(!seen(shown,shift?preview.dx:0,shift?preview.dy:0))continue
  if(shift!==translated){
   if(shift)c.translate(preview.dx,preview.dy)
   else c.setTransform(view)
   translated=shift
  }
  draw(c,shown,view,frame,replay,i)
 }
 if(before===null&&preview?.index===-1)draw(c,preview.layer,view,frame,replay,frame.layers.length)
 c.restore()
}
function corners(l){return [[l.x,l.y],[l.x+l.w,l.y],[l.x,l.y+l.h],[l.x+l.w,l.y+l.h]]}
function paint(){
 cancelAnimationFrame(queuedPaint)
 queuedPaint=0
 if(!doc)return
 // A density change alone need not trigger the CSS size observer.
 if(canvasDensity!==devicePixelRatio)sizeCanvas()
 // Preparing the GPU frame first tells whether a partial CPU repaint is possible.
 const accelerated=paintBatch(false)
 const region=redrawRegion(accelerated)
 try{
  if(!region)paintFrame(accelerated,null)
  else if(!region.empty)repaintRegion(region)
 }catch(error){
  // A failed nested draw can leave clips and transforms on the context stack.
  sizeCanvas()
  throw error
 }
 showNodes()
 $('fit').textContent=Math.round(zoom*100)+'%'
}
function paintFrame(accelerated,region){
 ctx.setTransform(canvasDensity,0,0,canvasDensity,0,0)
 ctx.clearRect(0,0,canvas.width,canvas.height)
 ctx.fillStyle='#aaaab4'
 ctx.font='12px system-ui'
 ctx.fillText('아트보드   '+doc.width+' × '+doc.height,ox,oy-10)
 ctx.translate(ox,oy)
 ctx.scale(zoom,zoom)
 canvas.dataset.mode=accelerated?'gpu':'canvas'
 if(accelerated)drawBatch()
 else render(ctx,drag,doc,region)
 // Sample only the artwork, never a handle or a collaborator's cursor.
 if(tool==='eyedropper')return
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
 }else if(l&&rampActive()){
  drawRamp(l)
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
}
function fit(draw=true){
 autoFit=true
 zoom=Math.max(.01,Math.min(2,(canvas.clientWidth-76)/doc.width,(canvas.clientHeight-174)/doc.height))
 ox=(canvas.clientWidth-zoom*doc.width)/2
 oy=(canvas.clientHeight-zoom*doc.height)/2-6
 if(draw)paint()
}
function sizeCanvas(){
 // Assigning the size clears the canvas, so the previous frame cannot be reused.
 resetRedraw()
 canvasDensity=devicePixelRatio||1
 canvas.width=Math.round(canvas.clientWidth*canvasDensity)
 canvas.height=Math.round(canvas.clientHeight*canvasDensity)
}
function resize(){
 sizeCanvas()
 if(autoFit)fit()
 else paint()
}
function magnify(factor,x=canvas.clientWidth/2,y=canvas.clientHeight/2,repaint=paint){
 const z=Math.min(16,Math.max(.01,zoom*factor))
 ox=x-(x-ox)*z/zoom
 oy=y-(y-oy)*z/zoom
 zoom=z
 autoFit=false
 repaint()
}
function point(e){
 const box=canvas.getBoundingClientRect()
 return [(e.clientX-box.left-ox)/zoom,(e.clientY-box.top-oy)/zoom]
}
let sampleFrame=0,samplePointer
function canSample(){
 const l=pick()
 return selection.size<=1&&!l?.image&&!l?.hidden&&(!live()||writer)&&(!shared||!!l&&!l.link)
}
function toggleSampler(){
 if(drag||draft.length||space)return
 if(tool==='eyedropper')setTool('select')
 else if(canSample())setTool('eyedropper')
 else return
 canvas.focus()
}
function hideSample(){
 cancelAnimationFrame(sampleFrame)
 sampleFrame=0
 samplePointer=null
 $('samplePreview').hidden=true
}
function sampleAt(e){
 const [x,y]=point(e)
 if(x<0||y<0||x>=doc.width||y>=doc.height)return
 if(queuedPaint)paint()
 const u=Math.floor((ox+x*zoom)*canvasDensity),v=Math.floor((oy+y*zoom)*canvasDensity)
 if(u<0||v<0||u>=canvas.width||v>=canvas.height)return
 try{
  const [r,g,b,a]=ctx.getImageData(u,v,1,1).data
  if(a)return '#'+[r,g,b].map(n=>n.toString(16).padStart(2,'0')).join('')
 }catch{
  setTool('select')
  notice('캔버스 색상을 읽을 수 없습니다.')
 }
}
function previewSample(e){
 samplePointer=e
 if(sampleFrame)return
 sampleFrame=requestAnimationFrame(()=>{
  sampleFrame=0
  const event=samplePointer
  const color=sampleAt(event)
  if(!color)return hideSample()
  const preview=$('samplePreview')
  preview.style.setProperty('--swatch',color)
  preview.textContent=color.toUpperCase()
  preview.style.left=Math.max(0,Math.min(event.clientX+16,innerWidth-112))+'px'
  preview.style.top=(event.clientY+56>innerHeight?event.clientY-48:event.clientY+16)+'px'
  preview.hidden=false
 })
}
function commitSample(e){
 const color=sampleAt(e)
 if(!color)return
 if(!canSample()||color===(pick()?.color??doc.background).toLowerCase())return setTool('select')
 setTool('select',false)
 setColor(color)
}
// A lost or restored context starts blank.
canvas.addEventListener('contextlost',()=>resetRedraw())
canvas.addEventListener('contextrestored',()=>{resetRedraw();paint()})
canvas.onwheel=e=>{
 e.preventDefault()
 if(tool==='eyedropper')hideSample()
 if(!drag)magnify(Math.exp(-.002*e.deltaY),e.offsetX,e.offsetY,schedulePaint)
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
 if(tool==='eyedropper'&&!space&&e.button===0)return commitSample(e)
 const [x,y]=point(e)
 canvas.setPointerCapture(e.pointerId)
 const start={id:e.pointerId,x,y}
 if(space||tool==='hand'||e.button===1){
  drag={...start,pan:true,cx:e.clientX-ox,cy:e.clientY-oy}
  return
 }
 if(rampActive()){
  const key=rampHit(pick(),x,y)
  if(key!==null){
   drag={...start,ramp:{key,from:pick()},index:single(),layer:pick()}
   return
  }
  stopRamp()
  paint()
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
 // Ctrl/⌘ reaches inside a group, even a selected one.
 const direct=(e.ctrlKey||e.metaKey)&&doc.layers[index]?.group
 const corner=direct?-1:handle(x,y)
 if(corner!==-1){
  drag={...start,index:single(),layer:pick(),corner}
 }else if(index===-1){
  choose(-1)
  drag={...start,marquee:true,w:0,h:0}
 }else{
  if(direct)choose([index])
  else if(!selection.has(index))choose(index)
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
canvas.onpointerleave=()=>{
 if(tool==='eyedropper')hideSample()
 presence(null)
}
canvas.onpointermove=e=>{
 if(shared&&e.timeStamp-(shared.sentAt??-100)>40){shared.sentAt=e.timeStamp;presence(point(e))}
 if(tool==='eyedropper'&&!drag&&!space)return previewSample(e)
 const [x,y]=point(e)
 if(!drag){
  if(tool==='select'&&!space){
   const k=handle(x,y)
   canvas.style.cursor=rampActive()&&rampHit(pick(),x,y)!==null?'grab':k<0?'default':k===0||k===3?'nwse-resize':'nesw-resize'
  }
  return
 }
 if(drag.id!==e.pointerId)return
 if(drag.pen)penMove(x,y)
 else if(drag.pan){
  autoFit=false
  ox=e.clientX-drag.cx
  oy=e.clientY-drag.cy
 }else if(drag.ramp){
  const {from,key}=drag.ramp
  // A stop can travel over half a turn. Resolve the seam against its last preview.
  drag.layer={...from,style:{...from.style,gradient:changeRamp(drag.layer,key,x,y)}}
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
 schedulePaint()
}
canvas.onpointerup=e=>{
 if(!drag||drag.id!==e.pointerId)return
 const d=drag
 drag=null
 if(d.pen)return penUp(d)
 if(d.pan)return
 // Queued first: the edit below usually paints itself, which cancels this.
 schedulePaint()
 if(d.ramp){
  // A remote or keyboard edit replaces the layer object, so a stale drag is dropped.
  const {from}=d.ramp
  if(pick()===from&&JSON.stringify(d.layer.style.gradient)!==JSON.stringify(from.style.gradient))patch({style:d.layer.style})
  return
 }
 if(d.marquee){
  const x=Math.min(d.x,d.x+d.w),y=Math.min(d.y,d.y+d.h)
  selectVisible(l=>l.x>=x&&l.y>=y&&l.x+l.w<=x+Math.abs(d.w)&&l.y+l.h<=y+Math.abs(d.h))
 }else if(d.moving)move(d.dx,d.dy)
 else if(d.index<0)append(d.layer)
 else patch(d.layer)
}
canvas.onlostpointercapture=canvas.onpointercancel=e=>{
 if(!drag||drag.id!==e.pointerId)return
 drag=null
 paint()
}
// macOS turns Ctrl+click into a context menu, which would swallow the direct selection.
canvas.oncontextmenu=e=>{if(e.ctrlKey)e.preventDefault()}
canvas.ondblclick=e=>{
 const index=tool==='select'&&!space&&!editing?wasm.pick(...point(e)):-1
 if(doc.layers[index]?.group&&single()!==index)choose([index])
 else if(pick()?.kind==='text')editText()
}
