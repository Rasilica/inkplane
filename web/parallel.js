// Initial IDs are negative. New layers sort by logical time, then author.
let shared,offline
const layerFields=['x','y','w','h','color','stroke','hidden','text','bold','jump','points','open','boolean']
const styleDefaults={rotation:0,flipX:false,flipY:false,opacity:null,mask:'',gradient:null,shadow:0,blur:0,font:'',tracking:0,leading:null,fontSize:null,alignText:''}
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
 function merge(base,local,remote,keys){
  const result={...remote}
  for(const key of keys){
   if(!equal(base[key],remote[key])||equal(base[key],local[key]))continue
   if(local[key]===undefined)delete result[key]
   else result[key]=local[key]
  }
  return result
 }
 const layers=frame.layers.map((remote,i)=>{
  const base=bases.get(i)??offline.base.layers[i],local=doc.layers[i]
  const result=merge(base,local,remote,layerFields)
  if(!equal(base.style,local.style))result.style=merge(base.style??styleDefaults,local.style??styleDefaults,remote.style??styleDefaults,Object.keys(styleDefaults))
  return result
 })
 if(equal(layers,frame.layers)||!confirm('전달되지 않은 수정과 연결이 끊긴 동안 바꾼 속성을 상대에게 보낼까요? 충돌하면 초대자의 값이 유지됩니다.'))return frame
 return {...frame,layers}
}
function startParallel(host,token,confirmEdits=false){
 offline=null
 shared={host,token,confirmEdits,pending:[],ids:doc.layers.map((_,i)=>i-doc.layers.length),last:0,clock:0,versions:new Map(),previous:doc}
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
 const stamp=2*(shared.clock+1)+Number(shared.host)
 if(cmd.insert||cmd.delete){
  shared.token=null
  shared.pending=[]
  const removed=new Set(cmd.delete?.map(i=>shared.ids[i]))
  shared.ids=shared.ids.filter(id=>!removed.has(id))
  if(cmd.insert)shared.ids.push(stamp)
  shared.previous=doc
  shared.clock++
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
    const before=Object.hasOwn(styleDefaults,key)?(old.style??styleDefaults)[key]:old[key]
    edits.push([i,key,before])
   }
   delta[key]=value
   shared.versions.set(shared.ids[i]+':'+key,stamp)
  }
  for(const key of layerFields){
   if(JSON.stringify(old[key])!==JSON.stringify(layer[key]))record(key,layer[key]??null)
  }
  for(const key of Object.keys(styleDefaults)){
   const before=old.style??styleDefaults,after=layer.style??styleDefaults
   if(before[key]!==after[key])record(key,after[key])
  }
  if(Object.keys(delta).length)changes.push([shared.ids[i],delta])
 })
 shared.previous=doc
 if(changes.length){
  shared.clock++
  if(edits.length){
   shared.pending.unshift([stamp,edits])
   // Bound recovery history if the host stops acknowledging edits.
   if(shared.pending.length>256||shared.pending.reduce((n,[,batch])=>n+batch.length,0)>32768)return leaveRoom()
  }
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
 const ids=shared.ids.filter(id=>!removed.has(id))
 const layers=doc.layers.filter((_,i)=>!removed.has(shared.ids[i])),updated=[]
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
 if(shared.pending.length){
  const replaced=new Set(updated)
  shared.pending=shared.pending.map(([s,edits])=>[s,edits.filter(([i,key])=>!replaced.has(ids[i]+':'+key))])
 }
 shared.previous=doc
 $('dirty').hidden=false
 scheduleBackup()
}
