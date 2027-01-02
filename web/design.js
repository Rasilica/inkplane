let draft=[],editing=false,rampLayer=-1
const fields={pinX:"start",pinY:"start",rotation:0,opacity:100,shadow:0,blur:0,font:'',tracking:0,leading:120,alignText:'',mask:''}
const glassPresets={
 opal:{blur:7,refraction:76,highlight:94,tint:28,lightAngle:205,dispersion:54,magnification:105,saturation:142},
 prism:{blur:0,refraction:97,highlight:86,tint:3,lightAngle:325,dispersion:100,magnification:118,saturation:168},
 ice:{blur:15,refraction:62,highlight:98,tint:16,lightAngle:260,dispersion:12,magnification:102,saturation:68},
 liquid:{blur:0,refraction:88,highlight:92,tint:6,lightAngle:235,dispersion:42,magnification:108,saturation:132},
 clear:{blur:2,refraction:40,highlight:60,tint:8},
 frost:{blur:18,refraction:20,highlight:45,tint:24},
 smoke:{blur:12,refraction:25,highlight:30,tint:60},
 crystal:{blur:0,refraction:100,highlight:95,tint:7,lightAngle:300,dispersion:85},
 loupe:{blur:0,tint:0,highlight:0,refraction:0,magnification:150},
 lens:{blur:0,refraction:100,highlight:95,tint:7,lightAngle:300,dispersion:85,magnification:145},
 vibrant:{blur:12,refraction:32,highlight:68,tint:10,saturation:165},
 panel:{blur:8,refraction:70,highlight:80,tint:18,lightAngle:235,dispersion:16,magnification:104,saturation:150}
}
const borderDefault={color:'#ffffff',width:2,opacity:80,align:'inside'}
const innerDefault={color:'#10203a',opacity:35,x:0,y:4,blur:8,spread:0}
const innerInputs={x:'innerX',y:'innerY',blur:'innerBlur',spread:'innerSpread',opacity:'innerOpacity'}
const glassInputs={blur:'glassBlur',tint:'glassTint',refraction:'glassRefraction',highlight:'glassHighlight',lightAngle:'glassLightAngle',dispersion:'glassDispersion',magnification:'glassMagnification',saturation:'glassSaturation'}
// Optional keys: a missing value means the same as its default.
const glassDefaults={lightAngle:225,dispersion:0,magnification:100,saturation:100}
const glassValue=(glass,key)=>glass?.[key]??glassDefaults[key]
const sameGlass=(glass,preset)=>!!glass&&Object.keys(glassInputs).every(k=>glassValue(glass,k)===glassValue(preset,k))
function syncMaterial(l){
 const s=l?.style||{},glass=s.glass
 $('radiusRow').hidden=!['rect','image'].includes(l?.kind)
 $('radius').value=s.radius??0
 $('glassRow').hidden=!['rect','ellipse'].includes(l?.kind)||!!l.stroke||!!s.blur
 $('glassFields').hidden=!glass
 const preset=Object.keys(glassPresets).find(name=>sameGlass(glass,glassPresets[name]))
 $('glassPreset').value=glass?preset??'custom':'off'
 for(const [key,id] of Object.entries(glassInputs))$(id).value=glassValue(glass,key)??''
 const border=s.border
 $('borderRow').hidden=!['rect','ellipse','image'].includes(l?.kind)||!!l.stroke||!!l.boolean
 $('borderOn').setAttribute('aria-pressed',!!border)
 $('borderColor').disabled=!border
 $('borderFields').hidden=!border
 for(const [key,id] of Object.entries({color:'borderColor',width:'borderWidth',opacity:'borderOpacity',align:'borderAlign'}))$(id).value=border?.[key]??borderDefault[key]
 const inner=s.innerShadow
 $('innerRow').hidden=$('borderRow').hidden
 $('innerOn').setAttribute('aria-pressed',!!inner)
 $('innerColor').disabled=!inner
 $('innerFields').hidden=!inner
 for(const [key,id] of Object.entries({color:'innerColor',...innerInputs}))$(id).value=inner?.[key]??innerDefault[key]
 $('blur').disabled=!!glass
 $('stroke').disabled=!!(glass||border||inner)
}
function wholeInput(input,max=Number(input.max),min=Number(input.min)){
 const v=input.valueAsNumber
 if(Number.isInteger(v)&&v>=min&&v<=max)return v
 input.reportValidity()
 sync()
 return null
}
$('radius').onchange=()=>{
 const v=wholeInput($('radius'),8192)
 if(v!==null&&v!==(pick()?.style?.radius??0))styleChange('radius',v)
}
$('glassPreset').onchange=()=>{
 const name=$('glassPreset').value
 if(name==='off')return styleChange('glass',null)
 if(glassPresets[name]&&!sameGlass(pick()?.style?.glass,glassPresets[name]))styleChange('glass',glassPresets[name])
}
for(const [key,id] of Object.entries(glassInputs))$(id).onchange=()=>{
 const v=wholeInput($(id))
 if(v!==null&&v!==glassValue(pick()?.style?.glass,key))styleChange('glass',{...pick()?.style?.glass,[key]:v})
}
$('borderOn').onclick=()=>styleChange('border',pick()?.style?.border?null:borderDefault)
function setBorder(key,value){
 const border=pick()?.style?.border
 if(border&&value!==border[key])styleChange('border',{...border,[key]:value})
}
$('borderColor').onchange=()=>setBorder('color',$('borderColor').value)
$('borderAlign').onchange=()=>setBorder('align',$('borderAlign').value)
for(const [key,id] of [['width','borderWidth'],['opacity','borderOpacity']])$(id).onchange=()=>{
 const v=wholeInput($(id))
 if(v!==null)setBorder(key,v)
}
$('innerOn').onclick=()=>styleChange('innerShadow',pick()?.style?.innerShadow?null:innerDefault)
function setInner(key,value){
 const inner=pick()?.style?.innerShadow
 if(inner&&value!==inner[key])styleChange('innerShadow',{...inner,[key]:value})
}
$('innerColor').onchange=()=>setInner('color',$('innerColor').value)
for(const [key,id] of Object.entries(innerInputs))$(id).onchange=()=>{
 const v=wholeInput($(id))
 if(v!==null)setInner(key,v)
}
const gradientGeometry={linear:['angle'],radial:['x','y','size'],angular:['x','y','angle']}
const gradientInputs={angle:'gradientAngle',x:'gradientX',y:'gradientY',size:'gradientSize'}
const gradientDefaults={angle:0,x:50,y:50,size:100}
const maxStops=6
// The whole-degree linear angle closest to the legacy corner-to-corner diagonal.
const diagonal=l=>Math.round(Math.atan2(l.h,l.w)*180/Math.PI)
function setGradient(changes){styleChange('gradient',{...pick().style.gradient,...changes})}
function stopRow(){
 const row=document.createElement('div')
 const color=document.createElement('input'),at=document.createElement('input'),opacity=document.createElement('input'),remove=document.createElement('button')
 row.className='stop'
 color.type='color'
 color.ariaLabel='중간점 색상'
 at.type='number'
 at.step=1
 at.ariaLabel='중간점 위치'
 opacity.type='number'
 opacity.className='stopOpacity'
 opacity.min=0
 opacity.max=100
 opacity.step=1
 opacity.required=true
 opacity.ariaLabel='중간점 불투명도 %'
 remove.type='button'
 remove.textContent='×'
 remove.ariaLabel='중간점 삭제'
 row.append(color,at,opacity,remove)
 const index=()=>Array.prototype.indexOf.call($('gradientStops').children,row)
 const edit=change=>setGradient({stops:pick().style.gradient.stops.map((stop,i)=>i===index()?{...stop,...change}:stop)})
 color.onchange=()=>edit({color:color.value})
 at.onchange=()=>{
  const v=wholeInput(at)
  if(v!==null)edit({at:v})
 }
 opacity.onchange=()=>{
  const v=wholeInput(opacity)
  if(v!==null)edit({opacity:v})
 }
 remove.onclick=()=>{
  const gone=index()
  setGradient({stops:pick().style.gradient.stops.filter((_,i)=>i!==gone)})
  if(!row.isConnected)$('addStop').focus()
 }
 return row
}
function syncGradient(l){
 const paint=l?.style?.gradient
 const fill=paint&&typeof paint!=='string'?paint:null
 const kind=fill?.kind??'legacy',stops=fill?.stops??[],end=fill?.end??paint
 $('gradient').value=end||'#ff583b'
 $('gradientOn').setAttribute('aria-pressed',!!paint)
 $('gradientFields').hidden=!paint
 // Only an object gradient has handles; the mode ends with its selection or effect.
 const usable=!!fill?.kind&&!l.hidden&&!l.image
 $('gradientHandles').hidden=!usable
 if(rampActive()&&(!usable||single()!==rampLayer))stopRamp()
 $('gradientKind').value=kind
 // The legacy string cannot hold stops or alpha, so switching to it would drop them.
 $('gradientKind').querySelector('[value=legacy]').disabled=!!stops.length||!opaqueGradient(fill)
 $('gradientAlpha').hidden=!fill?.kind
 $('startOpacity').value=fill?.startOpacity??100
 $('endOpacity').value=fill?.endOpacity??100
 $('gradientKind').querySelector('[value=angular]').disabled=typeof ctx.createConicGradient!=='function'
 for(const [key,id] of Object.entries(gradientInputs)){
  const used=!!gradientGeometry[kind]?.includes(key)
  $(id).parentElement.hidden=!used
  $(id).value=used?fill[key]:''
 }
 // Rows are reused so keyboard focus survives an edit.
 const list=$('gradientStops')
 while(list.children.length<stops.length)list.append(stopRow())
 while(list.children.length>stops.length)list.lastChild.remove()
 $('stopHeads').hidden=!stops.length
 stops.forEach((stop,i)=>{
  const [color,at,opacity]=list.children[i].querySelectorAll('input')
  color.value=stop.color
  at.min=(stops[i-1]?.at??0)+1
  at.max=(stops[i+1]?.at??100)-1
  at.value=stop.at
  opacity.value=stop.opacity??100
 })
 $('addStop').disabled=stops.length>=maxStops
 if(paint){
  const points=[gradientColor(l.color,fill?.startOpacity),...stops.map(s=>gradientColor(s.color,s.opacity)+' '+s.at+'%'),gradientColor(end,fill?.endOpacity)]
  $('gradientPreview').style.background='linear-gradient(90deg,'+points.join()+'),repeating-conic-gradient(#777 0 25%,#bbb 0 50%) 0 0/12px 12px'
 }
}
$('gradient').onchange=()=>{
 const paint=pick()?.style?.gradient,end=$('gradient').value
 if(paint&&typeof paint!=='string')setGradient({end})
 else styleChange('gradient',end)
}
$('gradientKind').onchange=()=>{
 const l=pick(),paint=l.style.gradient,kind=$('gradientKind').value
 const old=typeof paint==='string'?{end:paint,stops:[],...(kind==='linear'&&{angle:diagonal(l)})}:paint
 if(kind==='legacy'){
  if(old.stops.length||!opaqueGradient(old))return syncGradient(l)
  return styleChange('gradient',old.end)
 }
 const geometry=Object.fromEntries(gradientGeometry[kind].map(key=>[key,old[key]??gradientDefaults[key]]))
 const {end,stops,startOpacity,endOpacity}=old
 styleChange('gradient',{kind,...geometry,end,stops,startOpacity,endOpacity})
}
for(const id of ['startOpacity','endOpacity'])$(id).onchange=()=>{
 const v=wholeInput($(id))
 if(v!==null)setGradient({[id]:v})
}
for(const [key,id] of Object.entries(gradientInputs))$(id).onchange=()=>{
 const v=wholeInput($(id))
 if(v!==null)setGradient({[key]:v})
}
// Splits the longest span in half; the first one wins a tie.
$('addStop').onclick=()=>{
 const l=pick(),paint=l.style.gradient
 const base=typeof paint==='string'?{kind:'linear',angle:diagonal(l),end:paint,stops:[]}:paint
 if(base.stops.length>=maxStops)return
 const points=[{at:0,color:l.color,opacity:base.startOpacity},...base.stops,{at:100,color:base.end,opacity:base.endOpacity}]
 let right=1
 for(let i=2;i<points.length;i++)if(points[i].at-points[i-1].at>points[right].at-points[right-1].at)right=i
 const a=points[right-1],b=points[right]
 const at=Math.floor((a.at+b.at)/2)
 const interpolate=(x,y)=>Math.round(x+(y-x)*(at-a.at)/(b.at-a.at))
 const channel=i=>interpolate(parseInt(a.color.slice(i,i+2),16),parseInt(b.color.slice(i,i+2),16)).toString(16).padStart(2,'0')
 const opacity=interpolate(a.opacity??100,b.opacity??100)
 const stop={at,color:'#'+[1,3,5].map(channel).join(''),...(opacity<100&&{opacity})}
 styleChange('gradient',{...base,stops:[...base.stops.slice(0,right-1),stop,...base.stops.slice(right-1)]})
}
$('blend').onchange=()=>styleChange('blend',$('blend').value||null)
function rampActive(){return rampLayer>=0}
function stopRamp(){
 rampLayer=-1
 if(drag?.ramp)drag=null
 $('gradientHandles').setAttribute('aria-pressed',false)
}
function toggleRamp(){
 if(rampActive())stopRamp()
 else{
  if(drag||$('gradientHandles').hidden)return
  // Leaves node editing; an unfinished path keeps its tool and blocks the mode.
  setTool('select',false)
  if(tool!=='select')return
  rampLayer=single()
  $('gradientHandles').setAttribute('aria-pressed',true)
 }
 paint()
}
$('gradientHandles').onclick=toggleRamp
function syncDesign(l,items){
 const s=l?.style||{}
 $('pins').hidden=!l||!!doc.layout
 $('effects').hidden=!l
 syncMaterial(l)
 syncBatchMask(items)
 $('gradientRow').hidden=!!l?.image
 $('vector').hidden=l?.kind!=='path'||!!l.boolean||!!(s.rotation||s.flipX||s.flipY)
 $('recombine').hidden=!l?.boolean
 if(l?.boolean)$('booleanOp').value=l.boolean[0]
 syncAnchors()
 $('nodes').setAttribute('aria-pressed',editing)
 $('combine').hidden=items.length!==2||!items.every(a=>['rect','ellipse','path'].includes(a.kind)&&!a.stroke&&!a.group&&!a.hidden&&!a.boolean&&!a.style?.mask&&!a.style?.radius&&!a.style?.glass&&!a.style?.border&&!a.style?.innerShadow)
 for(const [key,v] of Object.entries(fields))$(key).value=s[key]??v
 $('fontSize').value=s.fontSize??l?.h??16
 $('blend').value=s.blend??''
 syncGradient(l)
 for(const key of ['flipX','flipY'])$(key).setAttribute('aria-pressed',!!s[key])
}
function syncBatchMask(items){
 const show=items.length>1&&items.every(a=>a.image&&!a.hidden&&!a.link)
 $('batchMask').hidden=!show
 if(!show)return
 const first=items[0].style?.mask||''
 $('batchMaskShape').value=items.every(a=>(a.style?.mask||'')===first)?first:'mixed'
}
$('batchMaskShape').onchange=()=>{
 const mask=$('batchMaskShape').value
 if(mask==='mixed')return
 const effects=[...selection].map(i=>{
  const l=doc.layers[i]
  return [i,l.color,l.stroke||0,{...l.style,mask}]
 })
 if(effects.length>1&&effects.every(([i])=>doc.layers[i].image))apply({effects})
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
for(const key of [...Object.keys(fields),'fontSize']){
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
for(const op of ['union','subtract','intersect','xor'])$(op).onclick=()=>{
 const [i,j]=[...selection].sort((a,b)=>a-b)
 const a=doc.layers[i],b=doc.layers[j]
 const l=makePath(transformed(a),false,[op,transformed(b)])
 l.color=a.color
 apply({merge:[i,j,l]},i)
}
$('booleanOp').onchange=()=>{
 const l=pick()
 if(!l?.boolean||drag||draft.length)return
 patch({boolean:[$('booleanOp').value,l.boolean[1]]})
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
 if(op==='xor'){const both=new Path2D(a);both.addPath(b);c.fill(both,'evenodd');return}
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
 if(editing)stopRamp()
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
   anchorMenu.selectedIndex=i
   syncAnchors()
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

// Write ordinary newlines so JSON, peers, SVG and the .fig converter agree.
$('wrapText').onclick=()=>{
 const l=pick()
 if(l?.kind!=='text')return
 if(!Intl.Segmenter)return notice('줄바꿈을 지원하지 않는 브라우저입니다.')
 const style={...l.style,fontSize:l.style?.fontSize||l.h}
 const c=document.createElement('canvas').getContext('2d')
 setTextFont(c,l,style)
 const fits=text=>c.measureText(text).width<=l.w
 const units=new Intl.Segmenter('ko',{granularity:'grapheme'})
 const lines=[]
 for(const paragraph of l.text.split('\n')){
  let line=''
  for(const word of paragraph.match(/\s+|\S+/gu)||[]){
   if(fits(line+word)){line+=word;continue}
   if(line.trim()&&!/^\s/u.test(word)){
    lines.push(line.trimEnd())
    line=''
   }
   for(const {segment} of units.segment(word)){
    if(line&&!fits(line+segment)){
     lines.push(line.trimEnd())
     line=''
    }
    if(line||segment.trim())line+=segment
   }
  }
  lines.push(line)
 }
 const text=lines.join('\n')
 if(text===l.text)return
 if(text.length>250)return notice('줄바꿈 후 글자가 너무 깁니다. 폭을 넓혀 보세요.')
 patch({text,style,h:textHeight(text,style)})
}

const anchorMenu=$('anchorIndex')
// Inspector order matches the node tuple: x, y, handle x, handle y.
const nodeInputs=['nodeX','nodeY','nodeDX','nodeDY']
const NODE_LIMIT=40000
function syncAnchors(){
 if($('vector').hidden)return
 const {points,open}=pick(),n=points.length
 if(anchorMenu.length!==n)anchorMenu.replaceChildren(...points.map((_,i)=>new Option(String(i+1),String(i))))
 const i=anchorMenu.selectedIndex,a=points[i],b=points[(i+1)%n]
 const {w,h}=pick()
 nodeInputs.forEach((id,k)=>$(id).value=+(a[k]*(k%2?h:w)/10000).toFixed(4))
 const curved=!!(a[2]||a[3])
 $('smoothNode').textContent=curved?'각지게':'부드럽게'
 $('smoothNode').disabled=!curved&&open&&(i===0||i===n-1)
 $('removeNode').disabled=n<=(open?2:3)
 $('splitEdge').disabled=n>=32||open&&i===n-1||curved||!!(b[2]||b[3])||Math.max(Math.abs(a[0]-b[0]),Math.abs(a[1]-b[1]))<2
}
anchorMenu.onchange=syncAnchors
function editNode(k){
 const l=pick(),i=anchorMenu.selectedIndex
 if($('vector').hidden||i<0||drag||draft.length)return
 const input=$(nodeInputs[k])
 const value=Math.round(input.valueAsNumber*10000/(k%2?l.h:l.w))
 if(!Number.isInteger(value)||Math.abs(value)>NODE_LIMIT){
  syncAnchors()
  return notice('값이나 레이어 수를 확인하세요.')
 }
 patch({points:l.points.map((p,j)=>j===i?p.map((v,axis)=>axis===k?value:v):p)})
 anchorMenu.selectedIndex=i
 syncAnchors()
}
nodeInputs.forEach((id,k)=>$(id).onchange=()=>editNode(k))
$('reversePath').onclick=()=>{
 if($('vector').hidden||drag||draft.length)return
 const points=pick().points,index=anchorMenu.selectedIndex
 patch({points:points.map(([x,y,u,v])=>[x,y,-u,-v]).reverse()})
 anchorMenu.selectedIndex=points.length-1-index
 syncAnchors()
}
function editAnchor(action){
 const l=pick(),i=anchorMenu.selectedIndex
 if($('vector').hidden||i<0||drag||draft.length)return
 const p=l.points,n=p.length,a=p[i],b=p[(i+1)%n],prev=p[(i+n-1)%n]
 const points=p.slice()
 if(action==='splitEdge')points.splice(i+1,0,[Math.round((a[0]+b[0])/2),Math.round((a[1]+b[1])/2),0,0])
 else if(action==='removeNode')points.splice(i,1)
 else{
  const handle=k=>a[2]||a[3]?0:Math.round((b[k]-prev[k])/6)
  points[i]=[a[0],a[1],handle(0),handle(1)]
 }
 patch({points})
 anchorMenu.selectedIndex=Math.min(i+Number(action==='splitEdge'),anchorMenu.length-1)
 syncAnchors()
}
for(const action of ['splitEdge','smoothNode','removeNode'])$(action).onclick=()=>editAnchor(action)
