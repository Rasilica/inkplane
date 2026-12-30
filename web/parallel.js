// Initial IDs are negative. New layers sort by logical time, then author.
let shared,offline
const layerFields=['x','y','w','h','color','stroke','hidden','text','bold','jump','points','open','boolean','name']
const styleDefaults={pinX:"start",pinY:"start",rotation:0,flipX:false,flipY:false,opacity:null,mask:'',gradient:null,shadow:0,blur:0,font:'',tracking:0,leading:null,fontSize:null,alignText:'',radius:0,glass:null,border:null,innerShadow:null,blend:null}
// Rust omits default paint fields; compare absent keys as their defaults.
const styleValue=(style,key)=>style?.[key]??styleDefaults[key]
// Only merge when both tabs retained the same layer order and invitation history.
function mergeOffline(frame,resume,received){
 if(!offline||offline.host||!resume||offline.token!==resume||!fixedFrame(doc)||
    offline.id!==documentId||doc.layers.length!==frame.layers.length)return frame
 // Recover the common base even if the last acknowledgement was lost.
 const bases=new Map()
 for(const [stamp,edits] of offline.pending){
  if(!Number.isSafeInteger(received)||stamp<=received)continue
  for(const [i,key,value] of edits){
   const base=bases.get(i)??{...offline.base.layers[i]}
   if(Object.hasOwn(styleDefaults,key))base.style={...styleDefaults,...base.style,[key]:value}
   else base[key]=value
   bases.set(i,base)
  }
 }
 const equal=(a,b)=>JSON.stringify(a)===JSON.stringify(b)
 function merge(base,local,remote,keys,value=(source,key)=>source?.[key]){
  const result={...remote}
  for(const key of keys){
   const before=value(base,key)
   if(!equal(before,value(remote,key))||equal(before,value(local,key)))continue
   if(local[key]===undefined)delete result[key]
   else result[key]=local[key]
  }
  return result
 }
 const layers=frame.layers.map((remote,i)=>{
  const base=bases.get(i)??offline.base.layers[i],local=doc.layers[i]
  const result=merge(base,local,remote,layerFields)
  if(!equal(base.style,local.style)){
   const style=merge(base.style,local.style??{},remote.style,Object.keys(styleDefaults),styleValue)
   if(!equal(style,remote.style??{}))result.style=style
  }
  return result
 })
 if(equal(layers,frame.layers)||!confirm('전달되지 않은 수정과 연결이 끊긴 동안 바꾼 속성을 상대에게 보낼까요? 충돌하면 초대자의 값이 유지됩니다.'))return frame
 return {...frame,layers}
}
function startParallel(host,token,confirmEdits=false){
 offline=null
 shared={history:[],host,token,confirmEdits,pending:[],ids:doc.layers.map((_,i)=>i-doc.layers.length),last:0,clock:0,versions:new Map(),previous:doc}
 $('undo').disabled=$('redo').disabled=true
 role(true)
}
function fixedFrame(frame){
 return !frame.layout&&frame.layers.every(l=>!l.link&&!l.group&&!l.image)
}
function presence(point=shared?.cursor??null){
 if(!shared||receiving||!live())return
 shared.cursor=point
 const ids=Array.from(selection,i=>shared.ids[i]).slice(0,128)
 sendBody(JSON.stringify({presence:{ids,point}}))
}
function drawPeer(){
 const remote=shared?.remote
 if(!remote)return
 ctx.save()
 ctx.strokeStyle=ctx.fillStyle='#ff478a'
 ctx.lineWidth=2/zoom
 for(const id of remote.ids){
  const l=doc.layers[shared.ids.indexOf(id)]
  if(l&&!l.hidden)ctx.strokeRect(l.x,l.y,l.w,l.h)
 }
 if(remote.point){
  ctx.translate(...remote.point)
  ctx.scale(1/zoom,1/zoom)
  ctx.beginPath();ctx.moveTo(0,0);ctx.lineTo(6,18);ctx.lineTo(10,10);ctx.lineTo(18,6);ctx.fill()
 }
 ctx.restore()
}
function publishLayers(cmd){
 const changes=[],edits=[]
 shared.revert=null
 const stamp=2*(shared.clock+1)+Number(shared.host)
 if(cmd.insert||cmd.delete){
  shared.token=null
  shared.pending=[]
  const removed=new Set(cmd.delete?.map(i=>shared.ids[i]))
  shared.ids=shared.ids.filter(id=>!removed.has(id))
  if(cmd.insert)shared.ids.push(stamp)
  shared.previous=doc
  shared.clock++
  if(cmd.insert)logEdit('self','추가',1,stamp)
  else logEdit('self','삭제',removed.size)
  sendBody(JSON.stringify({stamp,remove:[...removed],add:cmd.insert?doc.layers.at(-1):null}))
  presence()
  return
 }
 doc.layers.forEach((layer,i)=>{
  const old=shared.previous.layers[i]
  if(layer===old)return
  const delta={}
  function record(key,value){
   if(shared.confirmEdits&&shared.token){
    const before=Object.hasOwn(styleDefaults,key)?styleValue(old.style,key):old[key]
    edits.push([i,key,before])
   }
   delta[key]=value
   shared.versions.set(shared.ids[i]+':'+key,stamp)
  }
  for(const key of layerFields){
   if(JSON.stringify(old[key])!==JSON.stringify(layer[key]))record(key,layer[key]??null)
  }
  if(old.style!==layer.style)for(const key of Object.keys(styleDefaults)){
   const before=styleValue(old.style,key),after=styleValue(layer.style,key)
   // Compare each effect by value and send the whole object.
   if(before!==after&&JSON.stringify(before)!==JSON.stringify(after))record(key,after)
  }
  const keys=Object.keys(delta)
  if(keys.length){
   const id=shared.ids[i]
   changes.push([id,delta])
   if(cmd.set)shared.revert={id,stamp,keys,old}
  }
 })
 shared.previous=doc
 if(changes.length){
  shared.clock++
  if(edits.length){
   shared.pending.unshift([stamp,edits])
   // Bound recovery history if the host stops acknowledging edits.
   if(shared.pending.length>256||shared.pending.reduce((n,[,batch])=>n+batch.length,0)>32768)return leaveRoom()
  }
  logEdit('self','수정',changes.length,changes[0][0])
  sendBody(JSON.stringify({stamp,changes,confirmEdits:!!edits.length}))
 }
}
function receiveLayers(message){
 const {ack,confirmEdits,stamp}=message
 if(ack!==undefined){
  if(!shared.confirmEdits||!Number.isSafeInteger(ack)||ack<2||ack%2||ack>shared.clock*2)throw Error()
  shared.pending=shared.pending.filter(([s])=>s>ack)
  return
 }
 applyLayers(message)
 if(message.presence)return
 shared.last=stamp
 if(confirmEdits===true&&shared.host)sendBody(JSON.stringify({ack:stamp}))
}
function applyLayers({stamp,changes=[],remove=[],add,presence:remote}){
 if(remote){
  const {point,ids}=remote
  if(!Array.isArray(ids)||ids.length>128||!ids.every(Number.isSafeInteger)||
     point!==null&&(!Array.isArray(point)||point.length!==2||!point.every(n=>Number.isFinite(n)&&Math.abs(n)<1e8)))throw Error()
  shared.remote={point,ids}
  paint()
  return
 }
 if(!Number.isSafeInteger(stamp)||stamp<=shared.last||stamp<2||stamp>2**40||stamp%2===Number(shared.host)||
    !Array.isArray(changes)||!Array.isArray(remove)||!remove.every(Number.isSafeInteger))throw Error()
 const selected=new Set(Array.from(selection,i=>shared.ids[i]))
 if(add||remove.length){shared.token=null;shared.pending=[]}
 const removed=new Set(remove)
 const oldCount=shared.ids.length
 const ids=shared.ids.filter(id=>!removed.has(id))
 const layers=doc.layers.filter((_,i)=>!removed.has(shared.ids[i])),updated=[],edited=new Set()
 if(add){
  if(!fixedFrame({layers:[add]}))throw Error()
  const before=ids.findIndex(id=>id>stamp)
  const at=before<0?ids.length:before
  ids.splice(at,0,stamp)
  layers.splice(at,0,add)
 }
 for(const [layerId,delta] of changes){
  const i=ids.indexOf(layerId)
  if(i<0)continue
  const layer={...layers[i]}
  for(const [key,value] of Object.entries(delta)){
   const id=layerId+':'+key
   if(stamp<=(shared.versions.get(id)??0))continue
   if(Object.hasOwn(styleDefaults,key))layer.style={...layer.style,[key]:value}
   else if(layerFields.includes(key)){
    if(value===null)delete layer[key]
    else layer[key]=value
   }else throw Error()
   updated.push(id)
   edited.add(layerId)
  }
  layers[i]=layer
 }
 shared.clock=Math.max(shared.clock,Math.floor(stamp/2))
 if(!updated.length&&!add&&ids.length===shared.ids.length)return
 if(add||remove.length||changes.some(([id])=>selected.has(id)))drag=null
 shared.ids=ids
 const next=ids.flatMap((id,i)=>selected.has(id)&&!layers[i].hidden?[i]:[])
 if(!apply({open:{...doc,layers}},next))throw Error()
 for(const id of updated)shared.versions.set(id,stamp)
 logEdit('peer','삭제',oldCount-ids.length+Number(!!add))
 if(add)logEdit('peer','추가',1,stamp)
 if(edited.size)logEdit('peer','수정',edited.size,edited.values().next().value)
 if(shared.pending.length){
  const replaced=new Set(updated)
  shared.pending=shared.pending.map(([s,edits])=>[s,edits.filter(([i,key])=>!replaced.has(ids[i]+':'+key))])
 }
 shared.previous=doc
 $('dirty').hidden=false
 scheduleBackup()
}

// The inverse stays local. A newer write to any affected field blocks the whole edit.
function revertIndex(){
 const edit=shared?.revert
 if(!edit||!live()||edit.keys.some(k=>shared.versions.get(edit.id+':'+k)!==edit.stamp))return -1
 return shared.ids.indexOf(edit.id)
}
$('revertMine').onclick=()=>{
 const i=revertIndex()
 if(i<0)return showHistory()
 const {keys,old}=shared.revert
 const next={...doc.layers[i],style:{...doc.layers[i].style}}
 for(const key of keys){
  const paint=Object.hasOwn(styleDefaults,key)
  const source=paint?old.style:old,target=paint?next.style:next
  if(source?.[key]===undefined)delete target[key]
  else target[key]=source[key]
 }
 if(!Object.keys(next.style).length)delete next.style
 if(apply({set:[i,next]},next.hidden?-1:i)){
  if(shared)shared.revert=null
  room.close()
 }
}

// Keep only session IDs and counts, never a peer's layer contents or document.
function logEdit(author,kind,count,id){
 if(!shared||!count)return
 shared.history.unshift({author,kind,count,id})
 if(shared.history.length>32)shared.history.pop()
 if(room.open)showHistory()
}
function showHistory(){
 const log=$('sessionLog')
 $('revertMine').disabled=revertIndex()<0
 $('sessionHistory').hidden=!shared
 log.replaceChildren()
 if(!shared)return
 for(const {author,kind,count,id} of shared.history){
  const row=document.createElement('li'),button=document.createElement('button')
  row.dataset.author=author
  button.textContent=(author==='self'?'나':'상대방')+' · '+kind+' × '+count
  const i=shared.ids.indexOf(id)
  button.disabled=i<0||doc.layers[i].hidden
  button.onclick=()=>{
   const index=shared?.ids.indexOf(id)
   if(index>=0&&!doc.layers[index].hidden){room.close();choose(index)}
  }
  row.append(button)
  log.append(row)
 }
}
