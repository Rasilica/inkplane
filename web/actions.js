const click=(id,fn)=>{$(id).onclick=fn}
let pending=0
function replaceDocument(data,name,images=new Map(),source){
 if((draft.length||!$('dirty').hidden)&&!confirm('저장하지 않은 변경 사항을 버리고 문서를 바꿀까요?'))return
 flushBackup()
 drag=null
 const previous=pictures
 // Tool and viewport are set before apply() syncs, so a replacement paints only once.
 if(!apply({open:data},-1,images,source,()=>{draft=[];setTool('select',false);fit(false)}))return
 documentId=newDocumentId()
 pending++
 for(const p of previous.values())p.bitmap.close()
 $('title').value=name
 $('layers').scrollTop=0
 return true
}
function download(blob,extension){
 const a=document.createElement('a')
 a.href=URL.createObjectURL(blob)
 a.download=($('title').value.trim()||'Inkplane').replace(/[\\/:*?"<>|]/g,'_')+extension
 a.click()
 setTimeout(()=>URL.revokeObjectURL(a.href),30000)
}
const maxProjectBytes=50000000
function projectData(){
 let project=doc
 if($('boards').length>1){
  const n=wasm.snapshot()
  if(!n)throw Error('size')
  project=JSON.parse(new TextDecoder().decode(new Uint8Array(wasm.memory.buffer,wasm.buffer(0),n)))
 }
 const assets={}
 for(const frame of project.frames||[doc]){
  for(const {image} of frame.layers)if(image)assets[image.id]=pictures.get(image.id).data
 }
 if(Object.keys(assets).length)project={...project,assets}
 return project
}
// The editor replaces doc on edits. Do not retain a large buffer just for a later save.
const encodedProjects=new WeakMap()
function projectBytes(project=projectData()){
 const reusable=project===doc&&doc.layers.length>=10000&&typeof WeakRef==='function'
 const previous=reusable&&encodedProjects.get(project)?.deref()
 if(previous)return previous
 const encoder=new TextEncoder()
 function encode(json){
  // UTF-8 cannot be shorter than the UTF-16 code unit count.
  if(json.length>maxProjectBytes)return
  const bytes=encoder.encode(json)
  if(bytes.length<=maxProjectBytes)return bytes
 }
 let bytes=encode(JSON.stringify(project))
 if(!bytes){
  // Rust already omits default style fields. Compact only layer defaults here.
  const defaults={hidden:false,bold:false,text:'',stroke:0}
  bytes=encode(JSON.stringify(project,function(k,v){
   if(Object.hasOwn(defaults,k)&&defaults[k]===v&&Object.hasOwn(this,'kind')&&Object.hasOwn(this,'w'))return
   return v
  }))
 }
 if(!bytes)throw Error('size')
 if(reusable)encodedProjects.set(project,new WeakRef(bytes))
 return bytes
}
async function save(compress=false){
 if(draft.length)return notice('경로를 먼저 완성하세요. Enter로 끝내거나 첫 점을 클릭하세요.')
 let project
 try{project=projectBytes()}catch{return notice('프로젝트가 너무 큽니다. 프레임이나 레이어를 줄여주세요.')}
 let blob=new Blob([project],{type:'application/json'})
 if(compress){
  const start=revision,frame=activeFrame,name=$('title').value
  try{
   blob=await new Response(blob.stream().pipeThrough(new CompressionStream('gzip'))).blob()
   if(blob.size>maxProjectBytes)throw Error('size')
  }catch{return notice('압축 저장에 실패했습니다. 일반 저장을 이용하세요.')}
  if(start!==revision||activeFrame!==frame||name!==$('title').value||draft.length)return notice('압축 중 문서가 바뀌었습니다. 다시 저장하세요.')
 }
 download(blob,compress?'.inkplane.json.gz':'.inkplane.json')
 // Finish a queued recovery write before the user can confirm this revision and leave.
 const saved=revision
 await flushBackup()
 if(saved!==revision)return
 $('confirmed').hidden=$('dirty').hidden
 notice('다운로드 후 왼쪽에서 저장 완료를 확인하세요.')
}
click('confirmed',()=>{
 $('dirty').hidden=true
 $('confirmed').hidden=true
})
function framePng(frame,before=null){
 return new Promise(resolve=>{
  const out=document.createElement('canvas')
  try{
   out.width=frame.width
   out.height=frame.height
   render(out.getContext('2d',{willReadFrequently:true}),null,frame,null,before)
   out.toBlob(resolve,'image/png')
  }finally{
   // toBlob snapshots synchronously. Release the drawing surface during encoding.
   out.width=0
  }
 })
}
async function exportPng(){
 if(draft.length)return notice('경로를 먼저 완성하세요. Enter로 끝내거나 첫 점을 클릭하세요.')
 try{
  const blob=await framePng(doc)
  if(!blob)throw Error('png')
  download(blob,'.png')
 }catch{notice('PNG를 만들 수 없습니다. 크기를 줄여보세요.')}
}
async function decodePicture(data,images){
 if(typeof data!=='string'||!/^data:image\/(png;base64,iVBORw0KGgo|jpeg;base64,\/9j\/)/.test(data))throw Error('format')
 let bytes=data.length,pixels=0
 for(const p of images.values()){
  bytes+=p.data.length
  pixels+=p.bitmap.width*p.bitmap.height
 }
 if(bytes>16000000||images.size>=1000)throw Error('size')
 const img=new Image()
 img.src=data
 await img.decode()
 if(!img.naturalWidth||!img.naturalHeight||pixels+img.naturalWidth*img.naturalHeight>16000000)throw Error('pixels')
 return {data,bitmap:await createImageBitmap(img)}
}
click('addPhoto',()=>$('photo').click())
$('photo').onchange=async e=>{
 const file=e.target.files[0]
 e.target.value=''
 if(!file)return
 const token=++pending
 try{
  if(file.size>12000000)throw Error('size')
  const data=await new Promise((resolve,reject)=>{
   const reader=new FileReader()
   reader.onload=()=>resolve(reader.result)
   reader.onerror=()=>reject(reader.error)
   reader.readAsDataURL(file)
  })
  const picture=await decodePicture(data,pictures)
  if(token!==pending||drag){picture.bitmap.close();return}
  let id=1
  while(pictures.has(id))id++
  const {width,height}=picture.bitmap
  const scale=Math.min(1,doc.width/width,doc.height/height)
  const w=Math.max(1,Math.round(width*scale)),h=Math.max(1,Math.round(height*scale))
  const layer=newLayer('image',Math.round((doc.width-w)/2),Math.round((doc.height-h)/2),w,h)
  layer.image={id,zoom:100,fx:50,fy:50}
  const images=new Map(pictures).set(id,picture)
  if(apply({insert:[doc.layers.length,layer]},doc.layers.length,images))setTool('select')
  else picture.bitmap.close()
 }catch{
  if(token===pending)notice('PNG·JPEG 파일과 이미지 용량을 확인하세요.')
 }
}
for(const [key,id] of [['zoom','cropZoom'],['fx','focusX'],['fy','focusY']]){
 $(id).onchange=()=>patch({image:{...pick().image,[key]:$(id).valueAsNumber}})
}
click('resetCrop',()=>patch({image:{id:pick().image.id,zoom:100,fx:50,fy:50}}))
$('file').onchange=async e=>{
 const file=e.target.files[0]
 if(!file)return
 e.target.value=''
 await readProject(file)
}
async function projectSource(file,recover){
 if(recover||!/[.]gz$/i.test(file.name))return new Uint8Array(await file.arrayBuffer())
 let total=0
 const limit=new TransformStream({transform(chunk,controller){
  total+=chunk.byteLength
  if(total>maxProjectBytes)throw Error('size')
  controller.enqueue(chunk)
 }})
 const stream=file.stream().pipeThrough(new DecompressionStream('gzip')).pipeThrough(limit)
 return new Uint8Array(await new Response(stream).arrayBuffer())
}
async function readProject(file,recover=false,original){
 const token=++pending
 if(file.size>maxProjectBytes)return notice('50 MB 이하의 프로젝트를 선택하세요.')
 const images=new Map()
 // Native Blob reads and decompression return a private buffer. A custom reader may lend one.
 const owned=file instanceof Blob&&file.arrayBuffer===Blob.prototype.arrayBuffer
 let bytes
 try{
  bytes=await projectSource(file,recover)
  if(token!==pending)return
  const parsed=JSON.parse(new TextDecoder('utf-8',{fatal:true}).decode(bytes))
  const {assets={},...data}=parsed
  // Reuse validated UTF-8 for asset-free documents. Strip any UTF-8 BOM.
  const source=Object.hasOwn(parsed,'assets')?undefined:bytes.subarray(bytes[0]===239?3:0)
  const frames=data.version===2?data.frames:[data]
  if(!Array.isArray(frames)||!frames.length||frames.length>8||frames.some(f=>!Array.isArray(f?.layers)||f.layers.length>100000))return notice('올바른 Inkplane 문서가 아닙니다.')
  for(const frame of frames)for(const l of frame.layers){
   if(l.image==null||images.has(l.image.id))continue
   const id=l.image.id
   if(!Number.isInteger(id)||id<1||!Object.hasOwn(assets,id))throw Error('asset')
   images.set(id,await decodePicture(assets[id],images))
   if(token!==pending)return
  }
  if(token===pending&&replaceDocument(data,recover?file.name:file.name.replace(/(\.inkplane)?\.json(\.gz)?$/i,''),images,source)&&recover){
   if(original)documentId=original
   $('dirty').hidden=false
   $('versionsDialog').close()
   notice('복구했습니다. 파일로 저장해 두세요.')
  }
 }catch{
  if(token===pending)notice('파일을 읽을 수 없습니다. 프로젝트를 확인하세요.')
 }finally{
  if(images!==pictures)for(const p of images.values())p.bitmap.close()
  if(owned)bytes?.buffer.transfer?.(0)
 }
}
function undo(){if(!$('undo').disabled)apply('undo',-1)}
function redo(){if(!$('redo').disabled)apply('redo',-1)}
click('new',()=>replaceDocument(blank(),'제목 없음'))
click('example',()=>replaceDocument(example(),'Orbit Studies'))
click('open',()=>$('file').click())
click('save',()=>save())
$('gzip').hidden=typeof CompressionStream!=='function'||typeof DecompressionStream!=='function'
click('gzip',()=>save(true))
click('export',exportPng)
click('undo',undo)
click('redo',redo)
click('fit',fit)
click('plus',()=>magnify(1.25))
click('minus',()=>magnify(.8))
click('help',()=>$('keys').showModal())
function changeFrame(cmd){
 $('boards').selectedIndex=activeFrame
 if(drag||draft.length)return notice('진행 중인 작업을 마치거나 Esc로 취소하세요.')
 if(cmd==='dropframe'&&!confirm('현재 프레임을 삭제할까요? 삭제한 프레임은 복구할 수 없습니다.'))return
 if(cmd==='copyframe'||cmd==='addframe'){
  try{
   const project=projectData()
   const frames=project.frames||[doc]
   projectBytes({version:2,active:frames.length,frames:[...frames,cmd==='copyframe'?doc:blank()],assets:project.assets})
  }catch{return notice('50 MB를 초과해 프레임을 추가할 수 없습니다.')}
 }
 if(!apply(cmd,-1))return
 pending++
 $('layers').scrollTop=0
 setTool('select')
 fit()
}
$('boards').onchange=e=>changeFrame({frame:e.target.selectedIndex})
for(const id of ['addFrame','copyFrame','dropFrame'])click(id,()=>changeFrame(id.toLowerCase()))
click('frame',()=>{choose(-1);fit();closePanels()})
click('add',()=>append(newLayer('rect',Math.round(doc.width/2)-80,Math.round(doc.height/2)-60,160,120)))
click('down',()=>reorder(-1))
click('up',()=>reorder(1))
click('delete',remove)
$('sampleColor').onclick=toggleSampler
click('duplicate',duplicate)
for(const id of ['group','ungroup'])click(id,()=>{
 if(!$(id).hidden)apply({[id]:[...selection]})
})
click('bold',()=>patch({bold:!pick().bold}))
for(const [id,panel] of [['showLayers','left'],['showProps','right']]){
 click(id,()=>{
  const opening=!$(panel).classList.contains('shown')
  closePanels()
  if(opening)$(panel).classList.add('shown')
 })
}
for(const c of swatches){
 const b=document.createElement('button')
 b.style.background=c
 b.title=c
 b.setAttribute('aria-label',c)
 b.onclick=()=>setColor(c)
 $('palette').append(b)
}
for(const b of document.querySelectorAll('[data-tool]'))b.onclick=()=>setTool(b.dataset.tool)
for(const b of document.querySelectorAll('[data-align]'))b.onclick=()=>{
 const {w,h}=pick()
 const x=doc.width-w
 patch({left:{x:0},center:{x:Math.round(x/2)},right:{x},middle:{y:Math.round((doc.height-h)/2)}}[b.dataset.align])
}
for(const k of ['x','y','w','h','stroke'])$(k).onchange=()=>{
 const val=$(k).valueAsNumber
 if(!Number.isInteger(val)){sync();return}
 if(selection.size>1){
  const box=bounds()
  move(k==='x'?val-box.x:0,k==='y'?val-box.y:0)
 }
 else if(pick())patch({[k]:val})
 else{
  paper(k==='w'?val:doc.width,k==='h'?val:doc.height,doc.background)
  fit()
 }
}
$('hex').onchange=$('color').onchange=e=>setColor(e.target.value)
$('text').onkeydown=e=>{
 if(e.key==='Enter'&&!e.shiftKey&&!e.isComposing){e.preventDefault();e.target.blur()}
}
$('text').onchange=e=>{
 const text=e.target.value,l=pick()
 if(!l)return
 if(!text.includes('\n')&&!l.style?.fontSize)return patch({text})
 const style={...l.style,fontSize:l.style?.fontSize||l.h}
 patch({text,style,h:textHeight(text,style)})
}
document.querySelectorAll('input').forEach(input=>input.onkeydown=e=>{
 if(!e.isComposing && e.key==='Enter')input.blur()
})
$('findLayers').onclick=()=>{
 if(!drag&&!draft.length&&(!live()||writer))openLayerFind()
}
$('layerName').onkeydown=e=>{
 // Safari reports the Enter/Escape that ends IME composition only as keyCode 229.
 if(e.isComposing||e.keyCode===229)return
 if(e.key==='Escape'){e.preventDefault();e.target.value=pick()?.name||''}
 if(e.key==='Escape'||e.key==='Enter')e.target.blur()
}
$('layerName').onchange=e=>{
 const l=pick(),name=e.target.value.trim()
 if(!l)return
 if(name===(l.name||''))e.target.value=name
 else patch({name:name||null})
}
window.addEventListener('keydown',e=>{
 if((live()&&!writer)||document.querySelector('dialog[open]')||e.isComposing)return
 const key=e.key.toLowerCase(),cmd=e.metaKey||e.ctrlKey
 if(cmd&&key==='s'){
  e.preventDefault()
  if(!drag){document.activeElement.blur();save()}
  return
 }
 if(e.target.matches('input,textarea,select'))return
 if(tool==='path'&&!drag&&key==='enter'){e.preventDefault();finishPath(true);return}
 if(tool==='path'&&draft.length&&['backspace','delete'].includes(key)){e.preventDefault();draft.pop();paint();return}
 if(key==='escape'&&tool==='eyedropper'){e.preventDefault();drag=null;setTool('select');return}
 if(key==='escape'&&rampActive()){drag=null;stopRamp();paint();return}
 if(key==='escape'){
  // A group member backs out one level: node editing first, then its whole group.
  const member=!drag&&tool==='select'&&pick()?.group,index=single(),nodes=editing
  drag=null;draft=[];setTool('select')
  choose(member?(nodes?[index]:index):-1)
  return
 }
 if(drag)return
 if(cmd&&key==='f'&&!e.shiftKey&&!e.altKey&&!draft.length){
  e.preventDefault()
  $('findLayers').click()
  return
 }
 if(key==='f2'&&selection.size===1){
  e.preventDefault()
  if(innerWidth<=820)$('right').classList.add('shown')
  $('layerName').focus()
  $('layerName').select()
  return
 }
 // e.code, because Option changes e.key on macOS.
 if(cmd&&e.altKey&&!e.shiftKey&&(e.code==='KeyC'||e.code==='KeyV')){
  e.preventDefault()
  if(!e.repeat&&tool==='select')e.code==='KeyC'?copyStyle():pasteStyle()
  return
 }
 if(cmd){
  if(key==='a'){e.preventDefault();setTool('select');selectVisible(()=>true)}
  if(key==='z'){e.preventDefault();e.shiftKey?redo():undo()}
  if(key==='g'){e.preventDefault();$(e.shiftKey?'ungroup':'group').click()}
  if(key==='d'){e.preventDefault();duplicate()}
  return
 }
 if(key==='enter'&&!e.repeat&&tool==='select'&&(e.target===document.body||e.target===canvas)&&!$('editMember').hidden){
  e.preventDefault();$('editMember').click();return
 }
 if(key==='?'){e.preventDefault();$('keys').showModal();return}
 if(key===' '&&e.target.tagName!=='BUTTON'){e.preventDefault();space=true;setTool(tool)}
 const shortcut={p:'path',v:'select',h:'hand',r:'rect',o:'ellipse',t:'text'}[key]
 if(shortcut)setTool(shortcut)
 if(key==='i'&&!e.repeat&&!e.altKey&&!e.shiftKey&&!draft.length)toggleSampler()
 if(key==='0')fit()
 if(key==='g'&&!e.altKey&&!e.shiftKey&&!e.repeat&&!$('gradientFields').hidden&&!$('gradientHandles').hidden)toggleRamp()
 if(key==='delete'||key==='backspace'){e.preventDefault();remove()}
 const delta={arrowup:[0,-1],arrowdown:[0,1],arrowleft:[-1,0],arrowright:[1,0]}[key]
 if(delta&&selection.size){
  e.preventDefault()
  const step=e.shiftKey?10:1
  move(step*delta[0],step*delta[1])
 }
})
function releaseSpace(){if(space){space=false;setTool(tool)}}
window.onkeyup=e=>{if(e.key===' ')releaseSpace()}
window.onblur=()=>{releaseSpace();drag=null;paint()}
window.onbeforeunload=e=>{if(draft.length||!$('dirty').hidden){e.preventDefault();e.returnValue=true}}
new ResizeObserver(resize).observe(canvas)
replaceDocument(example(),'Orbit Studies')
resize()
