// On-canvas handles for the object gradients (linear, radial, angular).
// Local coordinates are the layer's unrotated document coordinates.
function linearRamp(l,angle){
 const {x,y,w,h}=l,turn=(angle||0)*Math.PI/180
 const dx=Math.cos(turn),dy=Math.sin(turn),half=(Math.abs(w*dx)+Math.abs(h*dy))/2
 const cx=x+w/2,cy=y+h/2
 return [cx-dx*half,cy-dy*half,cx+dx*half,cy+dy*half]
}
// Handle positions in document coordinates, after the layer's flip and rotation.
function rampHandles(l){
 const paint=l?.style?.gradient
 if(!paint?.kind||l.hidden)return null
 const {x,y,w,h,style:s}=l,stops=paint.stops||[]
 const turn=(s.rotation||0)*Math.PI/180,cos=Math.cos(turn),sin=Math.sin(turn)
 const place=(key,color,px,py)=>{
  const u=(px-x-w/2)*(s.flipX?-1:1),v=(py-y-h/2)*(s.flipY?-1:1)
  return {key,color,x:x+w/2+u*cos-v*sin,y:y+h/2+u*sin+v*cos}
 }
 if(paint.kind==='linear'){
  const [x0,y0,x1,y1]=linearRamp(l,paint.angle)
  const start=place('start',l.color,x0,y0),end=place('end',paint.end,x1,y1)
  const mid=stops.map((p,i)=>place(i,p.color,x0+(x1-x0)*p.at/100,y0+(y1-y0)*p.at/100))
  return {lines:[[start,end]],handles:[start,end,...mid]}
 }
 const cx=x+w*paint.x/100,cy=y+h*paint.y/100,center=place('center',l.color,cx,cy)
 if(paint.kind==='radial'){
  const r=paint.size*Math.max(w,h)/200,size=place('size',paint.end,cx+r,cy)
  const mid=stops.map((p,i)=>place(i,p.color,cx+r*p.at/100,cy))
  return {lines:[[center,size]],handles:[center,size,...mid]}
 }
 const r=.38*Math.min(w,h)
 const around=(key,color,degrees)=>place(key,color,cx+r*Math.cos(degrees*Math.PI/180),cy+r*Math.sin(degrees*Math.PI/180))
 const angle=around('angle',paint.end,paint.angle)
 const mid=stops.map((p,i)=>around(i,p.color,paint.angle+p.at*3.6))
 return {lines:[[center,angle]],circle:{x:center.x,y:center.y,r},handles:[center,angle,...mid]}
}
function drawRamp(l){
 const ramp=rampHandles(l)
 if(!ramp)return
 ctx.save()
 ctx.setLineDash([])
 ctx.beginPath()
 for(const [a,b] of ramp.lines){
  ctx.moveTo(a.x,a.y)
  ctx.lineTo(b.x,b.y)
 }
 if(ramp.circle){
  const {x,y,r}=ramp.circle
  ctx.moveTo(x+r,y)
  ctx.arc(x,y,r,0,Math.PI*2)
 }
 for(const [color,width] of [['#000a',3],['#fff',1]]){
  ctx.strokeStyle=color
  ctx.lineWidth=width/zoom
  ctx.stroke()
 }
 for(const h of ramp.handles){
  ctx.beginPath()
  ctx.arc(h.x,h.y,5/zoom,0,Math.PI*2)
  const g=l.style.gradient
  const opacity=typeof h.key==='number'?g.stops[h.key].opacity:
   h.key==='center'||h.key==='start'?g.startOpacity:g.endOpacity
  ctx.fillStyle=gradientColor(h.color,opacity)
  ctx.fill()
  if(opacity<100){
   ctx.strokeStyle=h.color
   ctx.lineWidth=4/zoom
   ctx.stroke()
  }
  for(const [color,width] of [['#000a',4],['#fff',2]]){
   ctx.strokeStyle=color
   ctx.lineWidth=width/zoom
   ctx.stroke()
  }
 }
 ctx.restore()
}
function rampHit(l,x,y){
 let key=null,best=10/zoom
 for(const h of rampHandles(l)?.handles||[]){
  const distance=Math.hypot(h.x-x,h.y-y)
  if(distance<=best){
   key=h.key
   best=distance
  }
 }
 return key
}
// Returns a new gradient for a handle dragged to (x,y), or the current one when nothing can change.
function changeRamp(l,key,x,y){
 const paint=l.style.gradient,{w,h,style:s}=l
 const turn=(s.rotation||0)*Math.PI/180,cos=Math.cos(turn),sin=Math.sin(turn)
 const rx=x-l.x-w/2,ry=y-l.y-h/2
 const px=l.x+w/2+(rx*cos+ry*sin)*(s.flipX?-1:1),py=l.y+h/2+(ry*cos-rx*sin)*(s.flipY?-1:1)
 const clamp=(v,lo,hi)=>Math.max(lo,Math.min(hi,Math.round(v)))
 const degrees=(dx,dy)=>(Math.round(Math.atan2(dy,dx)*180/Math.PI)+360)%360
 const linear=paint.kind==='linear'
 const cx=l.x+w*(linear?50:paint.x)/100,cy=l.y+h*(linear?50:paint.y)/100
 const dx=px-cx,dy=py-cy,distance=Math.hypot(dx,dy)
 if(key==='center')return {...paint,x:clamp((px-l.x)/w*100||0,0,100),y:clamp((py-l.y)/h*100||0,0,100)}
 if(key==='size')return {...paint,size:clamp(distance*200/Math.max(w,h)||0,1,200)}
 if(key==='start'||key==='end'||key==='angle'){
  const sign=key==='start'?-1:1
  return distance<1e-6?paint:{...paint,angle:degrees(dx*sign,dy*sign)}
 }
 const stop=paint.stops?.[key]
 if(!stop)return paint
 let at
 if(linear){
  const [x0,y0,x1,y1]=linearRamp(l,paint.angle)
  at=((px-x0)*(x1-x0)+(py-y0)*(y1-y0))/((x1-x0)**2+(y1-y0)**2)*100
 }else if(paint.kind==='radial')at=distance*200/(paint.size*Math.max(w,h))*100
 else{
  if(distance<1e-6)return paint
  // Take the turn nearest the current stop so crossing the 0/360 seam never jumps.
  const raw=(degrees(dx,dy)-paint.angle+360)%360/3.6
  at=stop.at+((raw-stop.at+150)%100)-50
 }
 const lo=(paint.stops[key-1]?.at??0)+1,hi=(paint.stops[key+1]?.at??100)-1
 if(!Number.isFinite(at)||lo>hi)return paint
 return {...paint,stops:paint.stops.map((p,i)=>i===key?{...p,at:clamp(at,lo,hi)}:p)}
}
