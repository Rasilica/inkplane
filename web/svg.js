function svgPath(raw,check){
 check(raw&&raw.length<=16000)
 const parts=raw.match(/[MLHVZCz]|-?(?:\d+\.?\d*|\.\d+)(?:e[+-]?\d+)?|[^,\s]/g)||[]
 let i=0
 const num=()=>{
  const n=Number(parts[i++])
  check(Number.isFinite(n)&&Math.abs(n)<=100000)
  return n
 }
 check(parts[i++]==='M')
 const nodes=[[num(),num(),0,0]]
 const closed=['z','Z'].includes(parts.at(-1))
 if(closed)parts.pop()
 let op='L'
 while(i<parts.length){
  if(['L','H','V','C'].includes(parts[i]))op=parts[i++]
  const prev=nodes.at(-1)
  if(op==='C'){
   const a=num(),b=num(),c=num(),d=num(),x=num(),y=num()
   if(nodes.length===1){prev[2]=a-prev[0];prev[3]=b-prev[1]}
   check(Math.abs(prev[0]+prev[2]-a)<.001&&Math.abs(prev[1]+prev[3]-b)<.001)
   nodes.push([x,y,x-c,y-d])
  }else{
   check(!prev[2]&&!prev[3])
   nodes.push([op==='V'?prev[0]:num(),op==='H'?prev[1]:num(),0,0])
  }
  check(nodes.length<=33)
 }
 if(closed){
  const last=nodes.at(-1),first=nodes[0]
  if(first[0]===last[0]&&first[1]===last[1]){
   check(Math.abs(first[2]-last[2])<.001&&Math.abs(first[3]-last[3])<.001)
   nodes.pop()
  }else check(!last[2]&&!last[3]&&!first[2]&&!first[3])
 }
 check(nodes.length>=2&&nodes.length<=32)
 return makePath(nodes,!closed)
}
const svgNS='http://www.w3.org/2000/svg'
function parseSvg(source){
 function check(ok){if(!ok)throw Error('SVG')}
 source=source.trim().replace(/^<\?xml\s[^?]*\?>/,'')
 check(!/<[!?]/.test(source))
 const root=new DOMParser().parseFromString(source,'application/xml').documentElement
 function attrs(el,allowed){
  check(el.namespaceURI===svgNS)
  for(const a of el.attributes)check(allowed.split(' ').includes(a.name)||(el!==root&&a.name==='opacity'))
 }
 check(root.localName==='svg'&&root.children.length<=10000)
 attrs(root,'xmlns width height viewBox')
 const vb=root.getAttribute('viewBox')?.trim().split(/[ ,]+/).map(Number)
 if(vb)check(vb.length===4&&vb[0]===0&&vb[1]===0)
 function hex(color){
  if(/^#[a-f\d]{3}$/i.test(color))return '#'+[...color.slice(1)].map(c=>c+c).join('')
  check(/^#[a-f\d]{6}$/i.test(color))
  return color
 }
 function number(el,k,fallback){
  const raw=el.getAttribute(k)
  if(raw===null&&fallback!==undefined)return fallback
  check(/^-?(?:\d+\.?\d*|\.\d+)(?:px)?$/.test(raw))
  return parseFloat(raw)
 }
 const result={...blank(),width:number(root,'width',vb?.[2]),height:number(root,'height',vb?.[3])}
 if(vb)check(vb[2]===result.width&&vb[3]===result.height)
 for(const el of root.children){
  check(!el.children.length)
  const n=(k,d)=>number(el,k,d)
  const kind=el.localName
  let layer
  if(kind==='rect'){
   attrs(el,'x y width height rx ry fill stroke stroke-width stroke-opacity')
   layer=newLayer(kind,n('x',0),n('y',0),n('width'),n('height'))
  }else if(kind==='ellipse'||kind==='circle'){
   attrs(el,kind==='circle'?'cx cy r fill stroke stroke-width stroke-opacity':'cx cy rx ry fill stroke stroke-width stroke-opacity')
   const rx=n(kind==='circle'?'r':'rx'),ry=kind==='circle'?rx:n('ry')
   layer=newLayer('ellipse',n('cx',0)-rx,n('cy',0)-ry,2*rx,2*ry)
  }else if(kind==='path'){
   attrs(el,'d fill stroke stroke-width fill-rule')
   check([null,'evenodd'].includes(el.getAttribute('fill-rule')))
   layer=svgPath(el.getAttribute('d'),check)
   check(!layer.open||el.hasAttribute('stroke'))
  }else{
   check(kind==='text')
   attrs(el,'x y fill font-size font-weight font-family dominant-baseline')
   const size=n('font-size',16),middle=el.getAttribute('dominant-baseline')
   check(!middle||middle==='middle')
   check([null,'normal','bold'].includes(el.getAttribute('font-weight')))
   layer=newLayer('text',n('x',0),Math.round(n('y',0)-size*(middle ? .54 : .8)),result.width,size)
   layer.text=el.textContent
   layer.bold=el.getAttribute('font-weight')==='bold'
   const font=el.getAttribute('font-family')
   if(font&&font!=='Arial')layer.style={font}
  }
  let color=el.getAttribute('fill')??'#000000'
  if(el.hasAttribute('stroke')){
   const stroke=hex(el.getAttribute('stroke')),w=n('stroke-width',1)
   check(w>0)
   if(color==='none'){
    check(!el.hasAttribute('stroke-opacity'))
    color=stroke
    layer.stroke=w
    if(kind!=='path'){layer.x-=w/2;layer.y-=w/2;layer.w+=w;layer.h+=w}
   }else{
    const a=n('stroke-opacity',1),opacity=Math.round(a*100)
    check(kind!=='path'&&Number.isInteger(w)&&w<=128&&n('opacity',1)===1)
    check(opacity>=1&&opacity<=100&&opacity/100===a)
    layer.style={border:{color:stroke,width:w,opacity,align:'center'}}
   }
  }else check(!el.hasAttribute('stroke-opacity'))
  layer.color=hex(color)
  if(kind==='rect'&&(el.hasAttribute('rx')||el.hasAttribute('ry'))){
   // A missing axis copies the other; SVG then clamps each axis to its own half side.
   const rx=n('rx',el.hasAttribute('ry')?n('ry'):0),ry=n('ry',rx)
   check(rx===ry&&rx>=0&&rx<=8192)
   const width=n('width'),height=n('height'),r=Math.min(rx,width/2)
   check(r===Math.min(rx,height/2))
   if(r>0){
    // SVG radii follow the stroke centre; layer radii follow the outer edge.
    const outer=r+(layer.stroke||0)/2
    check(outer<=8192&&(Number.isInteger(outer)||outer===Math.min(layer.w,layer.h)/2))
    layer.style={...layer.style,radius:Math.ceil(outer)}
   }
  }
  if(el.hasAttribute('opacity')){
   const alpha=n('opacity')
   check(alpha>=0&&alpha<=1)
   layer.style={...layer.style,opacity:Math.round(alpha*100)}
  }
  result.layers.push(layer)
 }
 return result
}

const svgStroke=l=>l.stroke*2<Math.min(l.w,l.h)||l.points?l.stroke:0
// Layers that SVG vectors cannot reproduce; strict export and the PNG fallback share this.
function svgUnsupported(l){
 const s=l.style||{}
 if(l.image||l.boolean||s.mask||s.blur||s.shadow||s.gradient||s.blend||s.glass||s.innerShadow)return true
 // SVG opacity applies to the combined element, Inkplane composites each pass.
 if(s.border&&(s.border.align!=='center'||(s.opacity??100)!==100))return true
 // A centred SVG stroke cannot round the outer edge by half its width or less.
 const radius=l.kind==='rect'?Math.min(s.radius||0,l.w/2,l.h/2):0
 return radius>0&&radius<=svgStroke(l)/2
}

// base replaces the background and the first base.count layers with one rendered PNG.
function makeSvg(d,base){
 const root=document.createElementNS(svgNS,'svg')
 function put(el,attrs){for(const [key,value] of Object.entries(attrs))el.setAttribute(key,value)}
 function add(tag,attrs){
  const el=document.createElementNS(svgNS,tag)
  put(el,attrs)
  root.append(el)
  return el
 }
 const size={width:d.width,height:d.height}
 put(root,{...size,viewBox:[0,0,d.width,d.height].join(' ')})
 if(base)add('image',{...size,href:base.href})
 else add('rect',{...size,fill:d.background})
 for(let i=base?.count??0;i<d.layers.length;i++){
  const l=d.layers[i]
  if(l.hidden)continue
  const {kind,x,y,w,h,style:s={}}=l
  if(svgUnsupported(l))throw Error('effect')
  const t=svgStroke(l)
  const paint=t?{fill:'none',stroke:l.color,'stroke-width':t}:{fill:l.color}
  if(s.border){
   paint.stroke=s.border.color
   paint['stroke-width']=s.border.width
   paint['stroke-opacity']=s.border.opacity/100
  }
  const cx=x+w/2,cy=y+h/2
  if(s.opacity!=null&&s.opacity!==100)paint.opacity=s.opacity/100
  if(s.rotation||s.flipX||s.flipY)paint.transform=['translate('+cx+' '+cy+')','rotate('+(s.rotation||0)+')','scale('+(s.flipX?-1:1)+' '+(s.flipY?-1:1)+')','translate('+(-cx)+' '+(-cy)+')'].join(' ')
  if(kind==='rect'){
   const radius=Math.min(s.radius||0,w/2,h/2)
   add(kind,{x:x+t/2,y:y+t/2,width:w-t,height:h-t,...(radius&&{rx:radius-t/2}),...paint})
  }
  else if(kind==='ellipse')add(kind,{cx,cy,rx:(w-t)/2,ry:(h-t)/2,...paint})
  else if(kind==='text'){
   const size=s.fontSize||h
   const align=s.alignText||'left'
   const a={...paint,'font-size':size,'font-family':s.font||'Arial','font-weight':l.bold?'bold':'normal','dominant-baseline':'middle'}
   if(s.tracking)a['letter-spacing']=s.tracking
   if(align!=='left')a['text-anchor']=align==='center'?'middle':'end'
   l.text.split('\n').forEach((line,i)=>{
    if(line)add('text',{...a,x:align==='center'?cx:align==='right'?x+w:x,y:y+size*(.54+i*(s.leading||120)/100)}).textContent=line
   })
  }else{
   const nodes=absolute(l)
   let path='M'+nodes[0].slice(0,2).join(' ')
   for(let i=1;i<nodes.length+Number(!l.open);i++){
    const [x,y,u,v]=nodes[i-1],[a,b,p,q]=nodes[i%nodes.length]
    path+=' C'+[x+u,y+v,a-p,b-q,a,b].join(' ')
   }
   add('path',{...paint,d:path+(l.open?'':' Z'),'fill-rule':'evenodd'})
  }
 }
 return new XMLSerializer().serializeToString(root)
}
$('svgIn').onclick=()=>$('svgFile').click()
$('svgFile').onchange=async e=>{
 const file=e.target.files[0]
 e.target.value=''
 if(!file)return
 const token=++pending
 try{
  if(file.size>2000000)throw Error('size')
  const data=parseSvg(await file.text())
  if(token===pending)replaceDocument(data,file.name.replace(/\.svg$/i,''))
 }catch{
  if(token===pending)notice('SVG를 열 수 없습니다. 2 MB 이하의 기본 도형·텍스트 파일을 선택하세요.')
 }
}
const SVG_RASTER_PIXELS=16000000,SVG_PNG_BYTES=12000000
async function flattenedSvg(count){
 const start=revision,source=doc,frame=activeFrame,name=$('title').value
 const changed=()=>start!==revision||source!==doc||frame!==activeFrame||name!==$('title').value||draft.length>0
 if(source.width*source.height>SVG_RASTER_PIXELS)throw Error('size')
 const png=await framePng(source,count)
 if(changed())return null
 if(!png||png.size>SVG_PNG_BYTES)throw Error('size')
 const href=await new Promise((resolve,reject)=>{
  const reader=new FileReader()
  reader.onload=()=>resolve(reader.result)
  reader.onerror=()=>reject(reader.error)
  reader.readAsDataURL(png)
 })
 return changed()?null:makeSvg(source,{count,href})
}
$('svgOut').onclick=async()=>{
 if(draft.length)return notice('경로를 먼저 완성하세요.')
 const save=text=>download(new Blob([text],{type:'image/svg+xml'}),'.svg')
 const count=doc.layers.findLastIndex(l=>!l.hidden&&svgUnsupported(l))+1
 if(!count){
  try{return save(makeSvg(doc))}
  catch{return notice('SVG를 저장할 수 없습니다. PNG로 저장하세요.')}
 }
 if(!confirm('SVG로 표현할 수 없는 효과가 있습니다. 해당 레이어와 그 아래를 PNG 이미지 한 장으로 합쳐 저장할까요? 위쪽 레이어는 벡터로 유지됩니다.'))return
 $('svgOut').disabled=true
 try{
  const text=await flattenedSvg(count)
  if(text===null)notice('SVG를 만드는 중 문서가 바뀌었습니다. 다시 저장하세요.')
  else save(text)
 }catch{notice('SVG를 저장할 수 없습니다. PNG로 저장하세요.')}
 finally{$('svgOut').disabled=false}
}
