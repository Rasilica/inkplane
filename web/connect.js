const extensions=[{version:1,name:'Indigo',set:{color:'#5146cc',stroke:0}}]
const installed=$('installed')
const pluginKey='inkplane.plugins.v1:'+location.pathname
let temporaryPlugins=false
function savePlugins(){
 try{
  localStorage.setItem(pluginKey,JSON.stringify(extensions.slice(1)))
  temporaryPlugins=false
 }catch{temporaryPlugins=true}
 pluginUI()
}
installed.add(new Option('Indigo'))
function pluginTargets(){
 if(!selection.size||selection.size>4096)return false
 for(const i of selection){
  const l=doc.layers[i]
  if(!l||l.hidden||l.image||(selection.size>1&&l.link))return false
 }
 return true
}
function pluginUI(){
 $('removePlugin').disabled=installed.selectedIndex<=0
 $('runPlugin').disabled=!pluginTargets()
 $('pluginError').textContent=temporaryPlugins?'브라우저에 저장할 수 없어 이 탭에서만 유지됩니다.':''
 previewPreset()
}
$('plugins').onclick=()=>{pluginUI();$('pluginBox').showModal()}
const catalog=[
 createPlugin('Soft shadow',{shadow:16}),createPlugin('Half tone',{opacity:50}),
 createPlugin('Frost',{blur:6}),createPlugin('Outline',{stroke:4,color:'#5146cc'}),
 createPlugin('Lagoon',{color:'#008877',shadow:12}),createPlugin('Sunset',{color:'#ff583b',opacity:85}),
 createPlugin('Mist',{blur:3,opacity:65}),createPlugin('Ink',{color:'#191a20',stroke:0})]
const propertyNames=english?{}:{color:'색상',stroke:'선 두께',opacity:'불투명도',shadow:'그림자',blur:'흐림'}
const market=$('catalog')
function previewPreset(){
 const preset=catalog[market.value]
 $('installPreset').disabled=!preset||extensions.some(p=>p.name===preset.name)
 $('presetPreview').hidden=!preset
 if(!preset)return
 const {color='#b2a1ff',stroke=0,opacity=100,shadow=0,blur=0}=preset.set
 Object.assign($('presetPreview').firstElementChild.style,{
  background:stroke?'transparent':color,border:stroke+'px solid '+color,
  opacity:opacity/100,boxShadow:shadow?'0 6px '+shadow+'px #000b':'none',filter:'blur('+blur+'px)'})
 $('presetInfo').textContent=Object.entries(preset.set).map(([k,v])=>(propertyNames[k]||k)+' '+v).join(' · ')
}
function searchPresets(){
 const q=$('searchPlugins').value.trim().toLowerCase()
 market.replaceChildren()
 catalog.forEach((p,i)=>{
  if((p.name+' '+Object.keys(p.set).map(k=>k+' '+(propertyNames[k]||'')).join(' ')).toLowerCase().includes(q))market.add(new Option(p.name,i))
 })
 if(!market.length)market.add(new Option('검색 결과 없음',''))
 previewPreset()
}
$('searchPlugins').oninput=searchPresets
market.onchange=previewPreset
searchPresets()
function install(data){
 if(data.version!==1||Object.keys(data).length!==3||extensions.length>=64)throw Error()
 const entry=createPlugin(data.name,data.set)
 if(extensions.some(p=>p.name===entry.name))throw Error()
 extensions.push(entry)
 installed.add(new Option(entry.name))
 installed.selectedIndex=extensions.length-1
}
$('installPreset').onclick=()=>{
 try{install(catalog[market.value]);savePlugins()}
 catch{$('pluginError').textContent='플러그인 형식, 이름 중복, 개수 제한을 확인하세요.'}
}
try{
 const saved=JSON.parse(localStorage.getItem(pluginKey)||'[]')
 if(!Array.isArray(saved)||saved.length>63)throw Error()
 for(const entry of saved)install(entry)
}catch{temporaryPlugins=true}
installed.onchange=pluginUI
$('extension').onchange=async e=>{
 const file=e.target.files[0]
 e.target.value=''
 if(!file)return
 try{
  if(/\.wasm$/i.test(file.name))install(await wasmPlugin(file))
  else{
   if(file.size>4096)throw Error()
   install(JSON.parse(await file.text()))
  }
  savePlugins()
 }catch{$('pluginError').textContent='플러그인 형식, 이름 중복, 개수 제한을 확인하세요.'}
}
$('removePlugin').onclick=()=>{
 const i=installed.selectedIndex
 if(i<1)return
 extensions.splice(i,1)
 installed.remove(i)
 installed.selectedIndex=0
 savePlugins()
}
$('runPlugin').onclick=()=>{
 if(!pluginTargets())return pluginUI()
 const {color,stroke,...effects}=extensions[installed.selectedIndex].set
 const styled=Object.keys(effects).length>0
 const batch=Array.from(selection,i=>{
  const l=doc.layers[i]
  return [i,color??l.color,stroke??l.stroke??0,styled?{...l.style,...effects}:l.style]
 })
 const [i,c,s,style]=batch[0]
 const cmd=batch.length===1?{set:[i,{...pick(),color:c,stroke:s,style}]}:{effects:batch}
 if(!apply(cmd)){
  $('pluginError').textContent='효과가 이미 같거나 선택한 레이어에 적용할 수 없습니다.'
  return
 }
 $('pluginBox').close()
}
$('sharePlugin').onclick=()=>download(new Blob([JSON.stringify(extensions[installed.selectedIndex])]),'.plugin.json')

let peer,wire,writer=false,receiving=false
const live=()=>wire?.readyState==='open'
const room=$('room')
function role(edit){
 writer=edit
 if(tool==='eyedropper')setTool('select')
 $('sampleColor').disabled=!canSample()
 for(const el of document.querySelectorAll('main,header'))el.inert=!edit
 $('watch').hidden=edit
 $('handoff').disabled=!!shared||!edit||!live()
 $('collab').textContent=live()?'편집 중':'협업'
 $('connectForm').hidden=live()
}
function leaveRoom(){
 const pc=peer
 const last=shared
 shared=null
 showHistory()
 peer=wire=null
 clearTimeout(pc?.recoveryTimer)
 pc?.close()
 role(true)
 if(last){
  const dirty=$('dirty').hidden
  apply({open:doc},selection)
  offline=last?.token?{token:last.token,host:last.host,id:documentId,base:doc,last:last.last,pending:last.pending}:null
  $('dirty').hidden=dirty
  if(!dirty)scheduleBackup()
 }
 $('signalOut').value=$('signalIn').value=''
 room.close()
 if(pc)notice('연결을 종료했습니다. 각자 파일을 저장하세요.')
}
function sendState(cmd){
 if(offline&&cmd&&!receiving&&!(cmd.move||cmd.set||cmd.effects||cmd.appearance||cmd.visibility!==undefined))offline=null
 if(!live()||!writer||receiving)return
 if(doc.layers.some(l=>l.image))return leaveRoom()
 if(shared)return publishLayers(cmd)
 sendBody(JSON.stringify(doc))
}
const messageLimit=1000000,chunkSize=48000
function sendBody(body){
 const bytes=new TextEncoder().encode(body)
 if(bytes.length>messageLimit||wire.bufferedAmount>messageLimit)return leaveRoom()
 try{
  if(bytes.length<=chunkSize)return wire.send(body)
  for(let i=0;i<bytes.length;i+=chunkSize)wire.send(bytes.subarray(i,i+chunkSize))
  wire.send('end')
 }catch{leaveRoom()}
}
function canReplaceForJoin(){
 if($('dirty').hidden||$('autosave').dataset.state==='saved')return true
 alert('협업에 참여하기 전에 현재 문서를 저장하고 저장 완료를 확인하세요.')
 return false
}
function bindChannel(channel,host){
 if(wire){channel.close();return}
 if(!['inkplane','inkplane-parallel-v2'].includes(channel.label)){channel.close();return}
 const parallel=channel.label==='inkplane-parallel-v2'
 let synced=host,received=0,block
 channel.binaryType='arraybuffer'
 wire=channel
 channel.onclose=channel.onerror=()=>{if(channel===wire)leaveRoom()}
 channel.onopen=()=>{
  if(channel!==wire)return
  if(!host&&!canReplaceForJoin())return leaveRoom()
  if(drag||draft.length||$('boards').length!==1||doc.layers.some(l=>l.image)||
     !confirm(host?'현재 프레임 전체를 상대에게 보낼까요?':'현재 문서를 상대의 문서로 교체할까요?'))return leaveRoom()
  if(parallel&&host&&!fixedFrame(doc)){leaveRoom();alert('그룹, 연결, 자동 배치가 없는 프레임을 선택하세요.');return}
  pending++
  flushBackup()
  document.querySelectorAll('dialog[open]').forEach(d=>d.close())
  role(host)
  const token=host&&parallel?newDocumentId():null
  const resume=offline?.host&&offline.id===documentId?offline.token:null
  if(!parallel)offline=null
  if(host&&parallel)sendBody(JSON.stringify({properties:doc,token,resume,received:resume?offline.last:0}))
  else if(host)sendState()
  if(host&&parallel&&live())startParallel(true,token)
 }
 channel.onmessage=({data})=>{
  if(channel!==wire)return
  if(writer&&!shared)return leaveRoom()
  if(data instanceof ArrayBuffer){
   if(!data.byteLength||data.byteLength>chunkSize||received+data.byteLength>messageLimit)return leaveRoom()
   block??=new Uint8Array(messageLimit)
   block.set(new Uint8Array(data),received)
   received+=data.byteLength
   return
  }
  if(typeof data!=='string'||new TextEncoder().encode(data).length>60000)return leaveRoom()
  if(received){
   if(data!=='end')return leaveRoom()
   data=new TextDecoder().decode(block.subarray(0,received))
   received=0
  }
  if(data==='grant'&&synced&&!shared){role(true);return}
  try{
   const message=JSON.parse(data)
   receiving=true
   if(shared)return receiveLayers(message)
   const frame=parallel?message.properties:message
   if(frame.version!==1||!Array.isArray(frame.layers)||frame.layers.some(l=>l.image))throw Error()
   if(parallel&&!fixedFrame(frame))throw Error()
   const next=parallel?mergeOffline(frame,message.resume,message.received):frame
   if(!apply({open:next},-1))throw Error()
   if(!synced){documentId=newDocumentId();$('title').value='Inkplane — Shared'}
   if(parallel){
    startParallel(false,typeof message.token==='string'&&/^[a-f0-9]{32}$/.test(message.token)?message.token:null,Number.isSafeInteger(message.received))
    if(next!==frame){
     shared.previous=frame
     publishLayers({})
    }
   }
   synced=true
   $('dirty').hidden=false
   scheduleBackup()
  }catch{leaveRoom()}finally{receiving=false}
 }
}
function createPeer(){
 const pc=new RTCPeerConnection({iceServers:[]})
 peer=pc
 pc.onconnectionstatechange=()=>{
  if(pc!==peer)return
  clearTimeout(pc.recoveryTimer)
  pc.recoveryTimer=null
  if(['failed','closed'].includes(pc.connectionState))return leaveRoom()
  if(pc.connectionState==='disconnected'){
   notice('연결 복구를 기다립니다. 10초 후 로컬 편집으로 전환합니다.')
   pc.recoveryTimer=setTimeout(()=>{
    if(peer===pc&&pc.connectionState==='disconnected')leaveRoom()
   },10000)
  }
 }
 pc.onicegatheringstatechange=()=>{
  if(pc===peer&&pc.iceGatheringState==='complete')$('signalOut').value=JSON.stringify(pc.localDescription)
 }
 return pc
}
async function signal(invite){
 try{
  if(live())return
  if(invite){
   if(peer)return
   const pc=createPeer()
   bindChannel(pc.createDataChannel($('parallel').checked?'inkplane-parallel-v2':'inkplane'),true)
   await pc.setLocalDescription(await pc.createOffer())
  }else{
   const value=$('signalIn').value
   if(value.length>32000)throw Error()
   const {type,sdp}=JSON.parse(value)
   if(type!==(peer?'answer':'offer')||typeof sdp!=='string'||/^m=(?!application )/m.test(sdp))throw Error()
   if(type==='offer'){
    await flushBackup()
    if(peer||$('signalIn').value!==value||!canReplaceForJoin())return
   }
   const pc=peer||createPeer()
   if(type==='offer')pc.ondatachannel=e=>{if(peer===pc)bindChannel(e.channel,false)}
   await pc.setRemoteDescription({type,sdp})
   $('signalIn').value=''
   if(type==='offer')await pc.setLocalDescription(await pc.createAnswer())
  }
 }catch{leaveRoom();alert('연결하지 못했습니다. 새 초대 코드로 다시 시도하세요.')}
}
$('collab').onclick=$('watch').onclick=()=>{
 if(draft.length||drag)return notice('진행 중인 작업을 마치거나 Esc로 취소하세요.')
 showHistory()
 room.showModal()
}
$('invite').onclick=()=>signal(true)
$('acceptSignal').onclick=()=>signal(false)
$('leave').onclick=leaveRoom
$('handoff').onclick=()=>{
 if(shared||!live()||!writer||draft.length||drag)return
 try{wire.send('grant');role(false);room.close()}catch{leaveRoom()}
}
