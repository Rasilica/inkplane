let draft=[],editing=false
const fields={rotation:0,opacity:100,shadow:0,blur:0,font:'',tracking:0,leading:120,alignText:'',mask:''}
function syncDesign(l,items){
 const s=l?.style||{}
 $('effects').hidden=!l
 $('gradientRow').hidden=!!l?.image
 $('vector').hidden=l?.kind!=='path'||!!l.boolean||!!(s.rotation||s.flipX||s.flipY)
 $('nodes').setAttribute('aria-pressed',editing)
 $('combine').hidden=items.length!==2||!items.every(a=>['rect','ellipse','path'].includes(a.kind)&&!a.stroke&&!a.group&&!a.hidden&&!a.boolean&&!a.style?.mask)
 for(const [key,v] of Object.entries(fields))$(key).value=s[key]??v
 $('fontSize').value=s.fontSize??l?.h??16
 $('gradient').value=s.gradient||'#ff583b'
 for(const key of ['flipX','flipY'])$(key).setAttribute('aria-pressed',!!s[key])
 $('gradientOn').setAttribute('aria-pressed',!!s.gradient)
}
function styleChange(key,val){
 const l=pick()
 if(!l)return
 const style={...l.style,[key]:val}
 const change={style}
 if(l.kind==='text'&&['leading','fontSize'].includes(key)){
  style.fontSize??=l.h
  change.h=textHeight(l.text,style)
 }
 patch(change)
}
function textHeight(text,s){
 return Math.round(s.fontSize*(1+(text.split('\n').length-1)*(s.leading??120)/100))
}
for(const key of [...Object.keys(fields),'fontSize','gradient']){
 const input=$(key)
 input.onchange=()=>styleChange(key,input.type==='number'?input.valueAsNumber:input.value)
}
for(const key of ['flipX','flipY'])$(key).onclick=()=>styleChange(key,!pick().style?.[key])
$('gradientOn').onclick=()=>styleChange('gradient',pick().style?.gradient?null:$('gradient').value)

function absolute(l,points=l.points){
 return points.map(([x,y,a,b])=>[l.x+x*l.w/10000,l.y+y*l.h/10000,a*l.w/10000,b*l.h/10000])
}
function outline(l){
 if(l.points)return absolute(l)
 const {x,y,w,h}=l
 if(l.kind==='rect')return corners(l).map(([a,b])=>[a,b,0,0]).sort((a,b)=>Math.atan2(a[1]-y-h/2,a[0]-x-w/2)-Math.atan2(b[1]-y-h/2,b[0]-x-w/2))
 const u=w*.276142375,v=h*.276142375
 return [[x+w/2,y,u,0],[x+w,y+h/2,0,v],[x+w/2,y+h,-u,0],[x,y+h/2,0,-v]]
}
function transformed(l){
 const s=l.style||{},angle=(s.rotation||0)*Math.PI/180
 const a=Math.cos(angle),b=Math.sin(angle),cx=l.x+l.w/2,cy=l.y+l.h/2
 function rotate(x,y){
  if(s.flipX)x=-x
  if(s.flipY)y=-y
  return [a*x-b*y,b*x+a*y]
 }
 return outline(l).map(([x,y,u,v])=>{
  const [dx,dy]=rotate(x-cx,y-cy)
  return [cx+dx,cy+dy,...rotate(u,v)]
 })
}
function makePath(points,open=false,other=null){
 const all=other?points.concat(other[1]):points
 const axis=k=>{
  const values=all.flatMap(p=>[p[k]+Math.abs(p[k+2]),p[k]-Math.abs(p[k+2])])
  const start=Math.floor(Math.min(...values))
  return [start,Math.max(1,Math.ceil(Math.max(...values))-start)]
 }
 const [x,w]=axis(0),[y,h]=axis(1)
 const normalize=nodes=>nodes.map(([a,b,u,v])=>[(a-x)/w,(b-y)/h,u/w,v/h].map(n=>Math.round(n*10000)))
 const layer={...newLayer('path',x,y,w,h),points:normalize(points),open,stroke:open?4:0}
 if(other)layer.boolean=[other[0],normalize(other[1])]
 return layer
}
for(const op of ['union','subtract','intersect'])$(op).onclick=()=>{
 const [i,j]=[...selection].sort((a,b)=>a-b)
 const a=doc.layers[i],b=doc.layers[j]
 const l=makePath(transformed(a),false,[op,transformed(b)])
 l.color=a.color
 apply({merge:[i,j,l]},i)
}
function curve(nodes,closed){
 const path=new Path2D()
 path.moveTo(nodes[0][0],nodes[0][1])
 for(let i=1;i<nodes.length+Number(closed);i++){
  const [x,y,u,v]=nodes[i-1],[a,b,p,q]=nodes[i%nodes.length]
  path.bezierCurveTo(x+u,y+v,a-p,b-q,a,b)
 }
 if(closed)path.closePath()
 return path
}
function drawPath(c,l){
 const a=curve(absolute(l),!l.open)
 if(l.stroke){
  c.strokeStyle=c.fillStyle
  c.lineWidth=l.stroke
  c.lineCap=c.lineJoin='round'
  c.stroke(a)
  return
 }
 if(!l.boolean){c.fill(a,'evenodd');return}
 const [op,nodes]=l.boolean,b=curve(absolute(l,nodes),true)
 if(op==='intersect'){c.clip(b,'evenodd');c.fill(a,'evenodd');return}
 const outside=new Path2D(op==='subtract'?b:a)
 outside.rect(l.x-1,l.y-1,l.w+2,l.h+2)
 if(op==='union')c.fill(a,'evenodd')
 c.clip(outside,'evenodd')
 c.fill(op==='union'?b:a,'evenodd')
}
function finishPath(open){
 if(draft.length<2)return notice('점을 두 개 이상 찍으세요.')
 const layer=makePath(draft,open)
 if(apply({insert:[doc.layers.length,layer]},doc.layers.length)){
  draft=[]
  setTool('select')
 }
}
$('nodes').onclick=()=>{
 editing=!editing
 $('nodes').setAttribute('aria-pressed',editing)
 paint()
}
function penDown(start){
 const {x,y}=start
 const near=(a,b)=>Math.hypot(a-x,b-y)*zoom<8
 if(tool==='path'){
  if(draft.length>=3&&near(...draft[0])){finishPath(false);return true}
  if(draft.length>=32){notice('경로당 최대 32개입니다. Enter로 마치세요.');return true}
  drag={...start,pen:true,nodes:[...draft,[x,y,0,0]],node:draft.length,side:1}
  paint()
  return true
 }
 if(!editing||!pick()?.points)return false
 const nodes=absolute(pick())
 for(const [i,[a,b,u,v]] of nodes.entries()){
  for(const side of [0,1,-1]){
   if(!near(a+side*u,b+side*v))continue
   drag={...start,pen:true,nodes,node:i,side:start.alt?1:side}
   return true
  }
 }
 editing=false
 $('nodes').setAttribute('aria-pressed',false)
 paint()
 return false
}
function penMove(x,y){
 const p=drag.nodes[drag.node]
 if(drag.side){
  p[2]=(x-p[0])*drag.side
  p[3]=(y-p[1])*drag.side
 }else{p[0]=x;p[1]=y}
}
function penUp(d){
 if(tool==='path')draft=d.nodes
 else{
  const {x,y,w,h,points}=makePath(d.nodes)
  patch({x,y,w,h,points})
  editing=true
  $('nodes').setAttribute('aria-pressed',true)
 }
 paint()
}
function showNodes(){
 const nodes=drag?.pen?drag.nodes:editing&&pick()?.points?absolute(pick()):draft
 if(!nodes.length)return
 ctx.save()
 ctx.strokeStyle='#8055ff'
 ctx.lineWidth=1.5/zoom
 ctx.stroke(curve(nodes,editing&&!pick()?.open))
 for(const [x,y,u,v] of nodes){
  ctx.beginPath();ctx.moveTo(x-u,y-v);ctx.lineTo(x+u,y+v);ctx.stroke()
  for(const side of [-1,1,0]){
   ctx.beginPath()
   ctx.arc(x+side*u,y+side*v,(side?3:5)/zoom,0,Math.PI*2)
   ctx.fillStyle=side?'#8055ff':'white'
   ctx.fill();ctx.stroke()
  }
 }
 ctx.restore()
}
