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
   attrs(el,'x y width height fill stroke stroke-width')
   layer=newLayer(kind,n('x',0),n('y',0),n('width'),n('height'))
  }else if(kind==='ellipse'||kind==='circle'){
   attrs(el,kind==='circle'?'cx cy r fill stroke stroke-width':'cx cy rx ry fill stroke stroke-width')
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
   check(color==='none')
   color=el.getAttribute('stroke')
   const w=n('stroke-width',1)
   check(w>0)
   layer.stroke=w
   if(kind!=='path'){layer.x-=w/2;layer.y-=w/2;layer.w+=w;layer.h+=w}
  }
  if(/^#[a-f\d]{3}$/i.test(color))color='#'+[...color.slice(1)].map(c=>c+c).join('')
  check(/^#[a-f\d]{6}$/i.test(color))
  layer.color=color
  if(el.hasAttribute('opacity')){
   const alpha=n('opacity')
   check(alpha>=0&&alpha<=1)
   layer.style={...layer.style,opacity:Math.round(alpha*100)}
  }
  result.layers.push(layer)
 }
 return result
}

function makeSvg(d){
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
 add('rect',{...size,fill:d.background})
 for(const l of d.layers){
  if(l.hidden)continue
  const {kind,x,y,w,h,style:s={}}=l
  if(l.image||l.boolean||s.mask||s.blur||s.shadow||s.gradient)throw Error('effect')
  const t=l.stroke*2<Math.min(w,h)||l.points?l.stroke:0
  const paint=t?{fill:'none',stroke:l.color,'stroke-width':t}:{fill:l.color}
  const cx=x+w/2,cy=y+h/2
  if(s.opacity!=null&&s.opacity!==100)paint.opacity=s.opacity/100
  if(s.rotation||s.flipX||s.flipY)paint.transform=['translate('+cx+' '+cy+')','rotate('+(s.rotation||0)+')','scale('+(s.flipX?-1:1)+' '+(s.flipY?-1:1)+')','translate('+(-cx)+' '+(-cy)+')'].join(' ')
  if(kind==='rect')add(kind,{x:x+t/2,y:y+t/2,width:w-t,height:h-t,...paint})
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
$('svgOut').onclick=()=>{
 if(draft.length)return notice('경로를 먼저 완성하세요.')
 try{download(new Blob([makeSvg(doc)],{type:'image/svg+xml'}),'.svg')}
 catch{notice('이미지·도형 연산·마스크·그라디언트·그림자·블러가 있으면 PNG로 저장하세요.')}
}
