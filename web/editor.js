'use strict'
const $ = id => document.getElementById(id)
const iconPaths = {
 find:'M17 10a7 7 0 1 1-14 0 7 7 0 0 1 14 0ZM15 15l6 6',
 people:'M3 20v-2a6 6 0 0 1 12 0v2M5 7a4 4 0 1 0 8 0 4 4 0 1 0-8 0M16 4a4 4 0 0 1 0 7M17 14q4 1 4 6',
 clock:'M12 7v5l4 2M3 12a9 9 0 1 0 18 0 9 9 0 1 0-18 0',
 plugin:'M4 4h6v-1a2 2 0 0 1 4 0v1h6v6a2 2 0 1 0 0 4v6H4v-6a2 2 0 1 0 0-4Z',
 play:'M6 4l13 8-13 8Z',
 pipette:'M19 3a2.1 2.1 0 0 0-3 0l-3 3 5 5 3-3a2.1 2.1 0 0 0 0-3ZM11 4l9 9M14 8l-9 9-2 4 4-2 9-9',
 path:'M3 21 6 8l9-4 5 5-4 9ZM3 21l7-7M10 12a2 2 0 1 0 4 0 2 2 0 1 0-4 0',
 undo:'M9 4 4 9l5 5 M4 9h10a6 6 0 0 1 0 12h-3',
 redo:'M15 4l5 5-5 5 M20 9H10a6 6 0 0 0 0 12h3',
 plus:'M5 12h14M12 5v14',minus:'M5 12h14',
 folder:'M3 5h7l2 3h9v12H3Z',save:'M4 3h12l4 4v14H4ZM8 3v6h8V3M8 21v-7h8v7',
 export:'M12 3v12m-5-5 5 5 5-5M4 15v5h16v-5',
 frame:'M3 7h18M3 17h18M7 3v18M17 3v18',rect:'M4 4h16v16H4Z',
 ellipse:'M21 12a9 9 0 1 0-18 0 9 9 0 1 0 18 0',text:'M4 7V4h16v3M12 4v16M8 20h8',
 hand:'M8 12V5a1.5 1.5 0 0 1 3 0v6-8a1.5 1.5 0 0 1 3 0v8-6a1.5 1.5 0 0 1 3 0v7-4a1.5 1.5 0 0 1 3 0v7a7 7 0 0 1-13 4l-4-6q-1-4 3-2l2 2Z',
 select:'M4 3l15 10-7 1-3 7Z',copy:'M8 8h12v12H8ZM15 5V3H3v12h2',
 trash:'M3 6h18M9 6V3h6v3M6 6l1 15h10l1-15M10 10v7M14 10v7',
 up:'M12 20V4l-6 6m6-6 6 6',down:'M12 4v16l-6-6m6 6 6-6',
 left:'M4 3v18M8 7h12v3H8ZM8 14h8v3H8Z',right:'M20 3v18M4 7h12v3H4ZM8 14h8v3H8Z',
 center:'M12 3v4m0 3v4m0 3v4M4 7h16v3H4ZM7 14h10v3H7Z',middle:'M3 12h4m3 0h4m3 0h4M7 4v16h3V4ZM14 7v10h3V7Z',
 close:'M6 6l12 12M6 18 18 6',eye:'M2 12Q12-3 22 12Q12 27 2 12ZM15 12a3 3 0 1 0-6 0 3 3 0 1 0 6 0',
 off:'M3 3l18 18M3 12q2-4 5-5m4-2q6 0 10 7l-3 4m-4 2q-7 3-13-6',
 sample:'M3 4h18v16H3ZM4 17l5-6 4 4 3-3 5 5M15 8h1',
 help:'M22 12a10 10 0 1 0-20 0 10 10 0 1 0 20 0M9 9a3 3 0 1 1 5 2l-2 2v1M12 17h.1',
 layers:'M2 8l10-5 10 5-10 5ZM2 12l10 5 10-5M2 16l10 5 10-5',
 props:'M4 7h5m4 0h7M4 17h9m4 0h3M9 5h4v4H9ZM13 15h4v4h-4Z'
}
function icon(button,name) {
 const svg=document.createElementNS('http://www.w3.org/2000/svg','svg')
 const path=document.createElementNS(svg.namespaceURI,'path')
 path.setAttribute('d',iconPaths[name])
 for(const [key,val] of Object.entries({width:17,height:17,viewBox:'0 0 24 24',fill:'none',stroke:'currentColor','stroke-width':1.7,'stroke-linecap':'round','stroke-linejoin':'round','aria-hidden':true}))svg.setAttribute(key,val)
 svg.append(path)
 button.prepend(svg)
 if(button.title)button.setAttribute('aria-label',button.title)
}
document.querySelectorAll('[data-icon]').forEach(b=>icon(b,b.dataset.icon))
for(const b of document.querySelectorAll('[data-tool]')){
 const key=b.title.match(/\(([A-Z])\)/)?.[1]
 if(key){b.dataset.key=key;b.setAttribute('aria-keyshortcuts',key)}
}
const wasm=new WebAssembly.Instance(new WebAssembly.Module(Uint8Array.from(atob('WASM_DATA'),v=>v.charCodeAt(0)))).exports
const canvas=$('canvas'),ctx=canvas.getContext('2d')
let pictures=new Map()
const names={path:'패스',image:'이미지',rect:'사각형',ellipse:'타원',text:'텍스트'}
const black='#191a20', coral='#ff583b', blue='#3049ee'
const swatches=[black,'#ffffff','#f4f1e8',coral,'#ffbd37','#3fbb85',blue,'#ac91ff']
let doc, selection=new Set(), tool='select', zoom=1, ox=0, oy=0, autoFit=true, drag=null, space=false, timer
const single=()=>selection.size===1?selection.values().next().value:-1
const pick=()=>doc.layers[single()]
function bounds(){
 let x=Infinity,y=Infinity,right=-Infinity,bottom=-Infinity
 for(const i of selection){
  const l=doc.layers[i]
  x=Math.min(x,l.x);y=Math.min(y,l.y)
  right=Math.max(right,l.x+l.w);bottom=Math.max(bottom,l.y+l.h)
 }
 return {x,y,w:right-x,h:bottom-y}
}
function move(dx,dy){
 if(doc.layout||!selection.size||!(dx||dy))return
 if(pick()?.group)patch({x:pick().x+dx,y:pick().y+dy})
 else apply({move:[[...selection],dx,dy]})
}
const blank=()=>({version:1,width:1200,height:800,background:'#ffffff',layers:[]})
function example(){
 const d=blank()
 d.background='#f4f1e8'
 const add=(kind,x,y,w,h,color=black,text='',bold=false,stroke=0)=>d.layers.push({kind,x,y,w,h,color,text,bold,stroke})
 for(let i=0;i<14;i++) add('ellipse',605+21*i,125+22*i,670-32*i,670-32*i,black,'',false,9)
 add('ellipse',680,205,370,370,coral)
 add('ellipse',902,436,202,202,blue)
 add('rect',55,92,1090,3)
 add('text',55,39,420,25,black,'FORM  /  RESEARCH',true)
 add('text',1036,39,122,25,black,'NO.  01',true)
 add('text',48,137,520,150,black,'Orbit',true)
 add('text',48,269,530,150,black,'Studies',true)
 add('text',58,647,390,28,black,'Geometric series',true)
 add('text',58,688,390,28,black,'Seoul     —     2026')
 add('ellipse',57,501,70,70,blue)
 return d
}
function notice(s){
 $('notice').textContent=s
 $('notice').hidden=false
 clearTimeout(timer)
 timer=setTimeout(()=>$('notice').hidden=true,2800)
}
let activeFrame=0
const plainKeys=new Set(['kind','style','x','y','w','h','color','hidden','text','bold','stroke','name'])
function plainShape(l){
 if(l.kind!=='rect'&&l.kind!=='ellipse')return false
 for(const key in l)if(!plainKeys.has(key))return false
 const s=l.style
 if(s==null)return true
 if(typeof s!=='object'||Array.isArray(s))return false
 for(const key in s)if(key!=='opacity'&&key!=='radius')return false
 return true
}
// Key order and defaults mirror Rust serialization of plain shapes.
function shapeStyle(opacity,radius){
 if(opacity==null)return radius?{radius}:{}
 return radius?{opacity,radius}:{opacity}
}
function plainState({version,width,height,background,layers}){
 const styles=new Map()
 const shapes=layers.map(({kind,style:s,x,y,w,h,color,hidden=false,text='',bold=false,stroke=0,name})=>{
  let style
  if(s){
   // Rust validated 0..100 opacity. Reserve 101 for the implicit default.
   const {opacity,radius=0}=s,key=radius*102+(opacity??101)
   style=styles.get(key)
   if(!style){
    style=shapeStyle(opacity,radius)
    // Bound the per-open palette even when every layer has a different style.
    if(styles.size<256)styles.set(key,Object.freeze(style))
   }
  }
  const layer=style?{kind,style,x,y,w,h,color,hidden,text,bold,stroke}:{kind,x,y,w,h,color,hidden,text,bold,stroke}
  if(name!=null)layer.name=name
  return layer
 })
 return [{version,width,height,background,layers:shapes},false,false,0,1]
}
function needsAngular(cmd){
 const angular=l=>l?.style?.gradient?.kind==='angular'
 const frames=cmd.open?.version===2?cmd.open.frames:[cmd.open]
 return cmd.theme?.some(e=>angular(e.component?.[1]))||angular(cmd.appearance)||angular(cmd.set?.[1])||angular(cmd.insert?.[1])||angular(cmd.merge?.[2])||
  frames?.some(f=>f?.layers?.some(angular))
}
// New layers array; untouched layer objects are reused.
function shifted(ids,dx,dy){
 const layers=doc.layers.slice()
 for(const i of ids){
  const l=layers[i]
  layers[i]={...l,x:l.x+dx,y:l.y+dy}
 }
 return layers
}
function patched(delta){
 if(delta.move)return {...doc,layers:shifted(...delta.move)}
 if(!delta.replace)return delta
 const layers=doc.layers.slice()
 for(const [i,l] of delta.replace)layers[i]=l
 return {...doc,layers}
}
function apply(cmd,indices=selection,images=pictures,source,prepare){
 if(typeof ctx.createConicGradient!=='function'&&needsAngular(cmd)){
  notice('이 브라우저에서는 각도형 그라디언트를 사용할 수 없습니다.')
  return false
 }
 if(shared&&!receiving&&(!(cmd.move||cmd.delete||cmd.set||cmd.effects||cmd.appearance||cmd.visibility!==undefined||cmd.insert?.[0]===doc.layers.length)||cmd.set?.[1]?.link||cmd.insert?.[1]?.link)){
  notice('동시 편집 중에는 추가·삭제·이동·속성 변경만 가능합니다.')
  sync()
  return false
 }
 if(live()&&!receiving&&(!writer||cmd.open||cmd.insert?.[1]?.image||['addframe','copyframe','dropframe'].includes(cmd))){
  notice('협업을 종료한 뒤 시도하세요.')
  sync()
  return false
 }
 const book=cmd.open?.version===2
 const bytes=source||new TextEncoder().encode(JSON.stringify(book?{load:cmd.open}:cmd))
 const length=bytes.length+(source?9:0)
 const ptr=wasm.buffer(length)
 if(ptr){
  const input=new Uint8Array(wasm.memory.buffer,ptr,length)
  if(source){
   new TextEncoder().encodeInto(book?'{"load":':'{"open":',input)
   input.set(bytes,8)
   input[length-1]=125
  }else input.set(bytes)
 }
 // Compact results for multi-layer edits (-3) and history (-2).
 const sparse=cmd.theme||cmd.effects||cmd.appearance||cmd.set?.[1]?.link||cmd.group||cmd.ungroup||cmd.swap||cmd.visibility!==undefined
 const index=sparse?-3:cmd==='undo'||cmd==='redo'?-2:cmd.set&&!doc.layout?cmd.set[0]:-1
 // Large plain v1 files need only Rust's validation ACK; source holds the same bytes JS parsed.
 const reuse=!!source&&cmd.open?.version===1&&cmd.open.layout==null&&cmd.open.layers.length>=10000&&cmd.open.layers.every(plainShape)
 const n=ptr && wasm.apply(!!cmd.move||reuse,index)
 if(!n){notice(cmd.open?'올바른 Inkplane 문서가 아닙니다.':'값이나 레이어 수를 확인하세요.'); if(doc)sync(); return false}
 if($('findDialog').open)$('findDialog').close()
 const response=()=>JSON.parse(new TextDecoder().decode(new Uint8Array(wasm.memory.buffer,wasm.buffer(0),n)))
 if(cmd.move||index>=0){
  const layers=cmd.move?shifted(...cmd.move):doc.layers.slice()
  if(index>=0){
   layers[index]=response()
   const row=layerList.querySelector('[data-pos="'+(layers.length-1-index)+'"]')
   if(row){
    const next=layerRow(layers[index],index)
    next.dataset.pos=row.dataset.pos
    row.replaceWith(next)
   }
  }
  doc={...doc,layers}
  painted=undefined
  choose(indices)
  $('undo').disabled=!!shared
  $('redo').disabled=true
  scheduleBackup()
  $('dirty').hidden=false
  sendState(cmd)
  return true
 }
 const [state,undo,redo,active,total]=reuse?plainState(cmd.open):response()
 pictures=images
 const resized=doc&&!state.move&&!state.replace&&(state.width!==doc.width||state.height!==doc.height)
 painted=undefined
 doc=patched(state)
 if(cmd.open||active!==activeFrame||cmd==='dropframe')anchorMenu.replaceChildren()
 activeFrame=active
 const boards=$('boards')
 if(boards.length!==total){
  boards.replaceChildren(...Array.from({length:total},(_,i)=>new Option('프레임 '+(i+1),i)))
  const jump=$('jump')
  jump.length=5
  for(let n=1;n<=8;n++){
   const option=new Option('프레임 '+n,'frame'+n)
   option.disabled=n>total
   jump.add(option)
  }
 }
 boards.selectedIndex=active
 $('addFrame').disabled=$('copyFrame').disabled=total>=8
 $('dropFrame').disabled=total===1
 renderRows(true)
 prepare?.()
 choose(indices)
 if(!prepare&&resized&&autoFit)fit()
 $('undo').disabled=!!shared||!undo
 $('redo').disabled=!!shared||!redo
 if(cmd.open)resetBackup()
 else if(cmd.frame===undefined)scheduleBackup()
 if(cmd.frame===undefined)$('dirty').hidden=!!cmd.open
 sendState(cmd)
 return true
}
function members(i){
 const g=doc.layers[i]?.group
 if(!g)return i<0?[]:[i]
 const ids=[]
 for(let j=0;j<doc.layers.length;j++)if(doc.layers[j].group===g)ids.push(j)
 return ids
}
function choose(indices){
 editing=false
 const previous=single()
 selection=typeof indices==='number'?new Set(members(indices)):new Set(indices)
 if(single()!==previous&&anchorMenu.length)anchorMenu.selectedIndex=0
 sync()
 if(shared&&shared.ids.length===doc.layers.length)presence()
}
function toggle(i){
 // A lone group member counts as its whole group, so toggling never leaves a partial group.
 const next=new Set(pick()?.group?members(single()):selection),had=next.has(i)
 for(const j of members(i)){
  if(had)next.delete(j)
  else next.add(j)
 }
 choose(next)
}
$('selectGroup').onclick=()=>choose(single())
$('editMember').onclick=()=>{
 if($('editMember').hidden)return
 let top=-1
 for(const i of selection)if(i>top)top=i
 choose([top])
}
function selectVisible(matches){
 const excluded=new Set()
 const ids=[]
 doc.layers.forEach((l,i)=>{
  if(!l.hidden&&matches(l))ids.push(i)
  else if(l.group)excluded.add(l.group)
 })
 choose(ids.filter(i=>!excluded.has(doc.layers[i].group)))
}
function patch(changes){
 if(!pick())return
 const next={...pick(),...changes}
 if(Object.keys(changes).some(k=>next[k]!==pick()[k]))apply({set:[single(),next]})
}
function paper(w,h,c){apply({paper:[w,h,c]},-1)}
function setColor(color){
 if(!color.startsWith('#'))color='#'+color
 if(pick())patch({color})
 else paper(doc.width,doc.height,color)
}
function sync(){
 // Never sample into a new selection or a replacement document.
 if(tool==='eyedropper')setTool('select',false)
 $('sampleColor').disabled=!canSample()
 const l=pick(),t=l?.kind==='text',multi=selection.size>1
 const box=multi?bounds():l
 $('count').textContent=doc.layers.length
 $('frame').classList.toggle('active',!box)
 const items=Array.from(selection,i=>doc.layers[i])
 syncDesign(l,items)
 syncReuse(l,box)
 const group=items[0]?.group
 const grouped=group&&items.every(item=>item.group===group)
 const member=l?.group
 $('selectGroup').hidden=!member
 $('editMember').hidden=$('ungroup').hidden=!grouped||!!member
 $('group').hidden=!!doc.layout||!multi||items.some(item=>item.group||item.hidden!==items[0].hidden)
 $('kind').textContent=member?'그룹 '+member+' · '+names[l.kind]:grouped?'그룹 '+group+' · '+selection.size+'개':multi?selection.size+'개 선택':l?names[l.kind]:'아트보드'
 $('geo').textContent=multi?'선택 영역':l?'위치 및 크기':'크기'
 const input=$('layerName'),name=l?.name||''
 $('nameRow').hidden=!l
 // A peer can edit another property while this name is still being typed.
 if(!receiving||!shared||!l||document.activeElement!==input||input.defaultValue!==name){
  if(input.defaultValue!==name)input.defaultValue=name
  input.value=name
 }
 input.placeholder=l?autoName(l,single()):''
 $('type').hidden=!t
 $('text').value=l?.text||''
 $('bold').setAttribute('aria-pressed',!!l?.bold)
 $('order').hidden=!box||!!member
 $('align').hidden=$('up').parentElement.hidden=!l
 $('order').firstElementChild.textContent=multi?'선택한 레이어':'레이어 순서'
 $('fill').parentElement.hidden=multi||!!l?.image
 $('crop').hidden=!l?.image
 if(l?.image){
  $('cropZoom').value=l.image.zoom
  $('focusX').value=l.image.fx
  $('focusY').value=l.image.fy
 }
 $('up').disabled=single()===doc.layers.length-1
 $('down').disabled=single()<=0
 $('fill').textContent=l?(l.stroke?'선 색상':'채우기'):'배경색'
 $('color').value=$('hex').value=l?.color??doc.background
 $('line').hidden=!l||t||!!l.boolean
 $('stroke').value=l?.stroke??0
 for(const k of ['x','y','w','h']){
  const size=k==='w'||k==='h'
  $(k).parentElement.hidden=!box&&!size
  $(k).readOnly=size?multi||(!box&&!!doc.layout?.hug):!!doc.layout
  $(k).value=box?box[k]:k==='w'?doc.width:doc.height
 }
 if(doc.layout)$('align').hidden=true
 $('hint').textContent=doc.layout?'자동 배치 중입니다. 레이어 순서로 위치를 바꾸세요.':l?.image?'확대율을 높인 뒤 가로와 세로 위치를 조절하세요. 50%가 중앙입니다.':multi?'선택한 레이어를 끌거나 방향키로 옮기세요. Shift를 누르고 클릭하면 선택에 추가하거나 뺄 수 있습니다.':t?'Shift+Enter로 줄을 바꾸고 Enter로 적용하세요.':l?'모서리를 끌어 크기를 바꾸세요. 선 두께를 0으로 설정하면 안이 채워집니다.':'빈 곳에서 드래그하거나 Shift를 누르고 클릭해 여러 레이어를 선택하세요.'
 const list=$('layers')
 if(l){
  const top=(doc.layers.length-1-single())*rowHeight
  if(top<list.scrollTop)list.scrollTop=top
  else if(top+rowHeight>list.scrollTop+list.clientHeight)list.scrollTop=top+rowHeight-list.clientHeight
 }
 renderRows()
 paint()
}
const rowHeight=34
const layerList=$('layers')
layerList.style.setProperty('--row-height',rowHeight+'px')
layerList.onscroll=()=>renderRows()
layerList.addEventListener('focusin',e=>{
 if(e.target.matches(":focus-visible")){
  e.target.parentElement.scrollIntoView({block:"nearest"})
  renderRows()
 }
})
new ResizeObserver(()=>renderRows()).observe(layerList)
function renderRows(reset=false){
 const list=layerList,n=doc.layers.length
 const start=Math.max(0,Math.min(n-1,Math.floor(list.scrollTop/rowHeight))-8)
 const end=Math.min(n,Math.ceil((list.scrollTop+list.clientHeight)/rowHeight)+8)
 if(reset)list.replaceChildren()
 list.style.setProperty('--above',start*rowHeight+'px')
 list.style.setProperty('--below',(n-end)*rowHeight+'px')
 for(const row of Array.from(list.children)){
  const pos=Number(row.dataset.pos)
  if(pos<start||pos>=end)row.remove()
 }
 let row=list.firstElementChild
 for(let pos=start;pos<end;pos++){
  const i=n-1-pos
  if(!row||Number(row.dataset.pos)!==pos){
   row=list.insertBefore(layerRow(doc.layers[i],i),row)
   row.dataset.pos=pos
  }
  const active=selection.has(i)
  if(row.classList.contains('active')!==active){
   row.classList.toggle('active',active)
   row.firstElementChild.setAttribute('aria-pressed',active)
  }
  row=row.nextElementSibling
 }
}
function autoName(item,i){return item.kind==='text'?item.text:names[item.kind]+' '+(i+1)}
function layerRow(item,i){
  const row=document.createElement('div'),label=document.createElement('button'),eye=document.createElement('button')
  label.setAttribute('aria-pressed',false)
  row.className='layer'+(item.hidden?' muted':'')
  const span=document.createElement('span')
  span.textContent=item.name||autoName(item,i)
  if(item.link)span.textContent=item.link[1]+" · "+span.textContent
  if(item.group)span.textContent='그룹 '+item.group+' · '+span.textContent
  label.title=span.textContent
  label.append(span)
  icon(label,item.image?'sample':item.kind)
  label.firstChild.style.color=item.color
  label.firstChild.style.filter='brightness(1.35) drop-shadow(0 0 1px #ffffff70)'
  if(parseInt(item.color.slice(1),16)<0x303030)label.firstChild.style.color='#aaaab5'
  label.onclick=e=>{if(e.shiftKey)toggle(i);else{choose(e.ctrlKey||e.metaKey?[i]:i);closePanels()}}
  label.ondblclick=e=>{if(!e.shiftKey)choose([i])}
  eye.title=item.hidden?'표시':'숨기기'
  icon(eye,item.hidden?'off':'eye')
  eye.onclick=()=>{
   const next=new Set(selection)
   for(const j of members(i))next.delete(j)
   apply({visibility:i},next)
  }
  row.append(label,eye)
  return row
}
function setTool(name,draw=true){
 if(draft.length&&name!==tool)return notice('Enter로 경로를 완성하거나 Esc로 취소하세요.')
 if(name!==tool||name==='select'){editing=false;$('nodes').setAttribute('aria-pressed',false)}
 if(tool==='eyedropper'&&name!==tool)hideSample()
 tool=name
 $('sampleColor').setAttribute('aria-pressed',tool==='eyedropper')
 if(name!=='select')stopRamp()
 document.querySelectorAll('[data-tool]').forEach(b=>b.classList.toggle('active',b.dataset.tool===tool))
 canvas.style.cursor=space||tool==='hand'?'grab':tool==='select'?'default':tool==='text'?'text':'crosshair'
 closePanels()
 if(draw)paint()
}
function closePanels(){for(const id of ['left','right'])$(id).classList.remove('shown')}
function newLayer(kind,x,y,w,h){
 return {kind,x,y,w,h,color:kind==='text'?black:blue,text:kind==='text'?'텍스트':'',bold:kind==='text',stroke:0,hidden:false}
}
function append(l){
 if(!apply({insert:[doc.layers.length,l]},doc.layers.length))return
 setTool('select')
 if(l.kind==='text')editText()
}
function editText(){
 if(innerWidth<=820)$('right').classList.add('shown')
 $('text').select()
}
function remove(){if(selection.size&&!pick()?.group)apply({delete:[...selection]},-1)}
function duplicate(){
 if(!selection.size||pick()?.group)return
 const copies=Array.from(selection,(_,i)=>doc.layers.length+i)
 if(apply({duplicate:[...selection]},copies)){
  setTool('select')
  if(pick()?.kind==='text')editText()
 }
}
function reorder(delta){apply({swap:[single(),single()+delta]},single()+delta)}
