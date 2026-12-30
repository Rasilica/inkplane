let documentId, database,backupTimer,revision=0
function newDocumentId(){
 return Array.from(crypto.getRandomValues(new Uint32Array(4)),n=>n.toString(16).padStart(8,'0')).join('')
}
function storage(){
 if(!database)database=new Promise((resolve,reject)=>{
  const req=indexedDB.open('Inkplane:'+location.pathname,2)
  req.onupgradeneeded=()=>{
   const store=req.result.objectStoreNames.contains('versions')?req.transaction.objectStore('versions'):req.result.createObjectStore('versions',{autoIncrement:true})
   if(!store.indexNames.contains('summary'))store.createIndex('summary',['time','name'])
   store.createIndex('documentId','documentId')
  }
  req.onblocked=()=>reject(Error('blocked'))
  req.onsuccess=()=>{
   req.result.onversionchange=()=>{req.result.close();database=null}
   resolve(req.result)
  }
  req.onerror=()=>reject(req.error)
 }).catch(err=>{database=null;throw err})
 return database
}
async function transaction(mode,work){
 const db=await storage()
 return new Promise((resolve,reject)=>{
  const tx=db.transaction('versions',mode)
  tx.oncomplete=()=>resolve()
  tx.onabort=()=>reject(tx.error)
  work(tx.objectStore('versions'))
 })
}
function statusBackup(state,message){
 $('autosave').dataset.state=state
 $('autosave').textContent=message
}
function resetBackup(){
 $('confirmed').hidden=true
 revision++
 statusBackup('idle','자동 저장 · 이 브라우저')
}
function scheduleBackup(){
 $('confirmed').hidden=true
 revision++
 clearTimeout(backupTimer)
 statusBackup('waiting','자동 저장 대기 중')
 backupTimer=setTimeout(flushBackup,500)
 // A first IndexedDB open from visibilitychange can outlive the departing document.
 if(!database)storage().catch(()=>{if(backupTimer)statusBackup('failed','자동 저장 실패 · 직접 저장하세요')})
}
let backupWrite
function flushBackup(){
 if(!backupTimer)return backupWrite?.id===revision?backupWrite.done:undefined
 clearTimeout(backupTimer)
 backupTimer=null
 backupWrite={id:revision,done:writeBackup(revision)}
 return backupWrite.done
}
async function writeBackup(id){
 try{
  const record={documentId,name:$('title').value.trim()||'Inkplane',time:Date.now(),bytes:projectBytes()}
  await transaction('readwrite',store=>{
   store.add(record)
   const recent=store.openKeyCursor(null,'prev')
   let total=0
   recent.onsuccess=()=>{
    const cursor=recent.result
    if(!cursor)return
    if(++total>50)store.delete(cursor.primaryKey)
    cursor.continue()
   }
   const keys=store.index('documentId').openKeyCursor(record.documentId,'prev')
   let count=0
   keys.onsuccess=()=>{
    const cursor=keys.result
    if(!cursor)return
    if(++count>5)store.delete(cursor.primaryKey)
    cursor.continue()
   }
  })
  if(id===revision)statusBackup('saved',record.bytes.length>=maxProjectBytes*0.8?'자동 저장됨 · 50 MB 한도에 가까워요':'자동 저장됨 · 이 브라우저')
 }catch(error){
  if(id===revision)statusBackup('failed',error.message==='size'?'50 MB 초과 · 실행 취소 후 저장하세요':'자동 저장 실패 · 직접 저장하세요')
 }
}
// Compare positions, not identity. Layer indices can change after a reorder.
function versionDiff(bytes){
 const saved=JSON.parse(new TextDecoder('utf-8',{fatal:true}).decode(bytes))
 const current=projectData()
 const a=saved.frames||[saved],b=current.frames||[current]
 let changed=0,total=0,frames=0
 for(let i=0;i<Math.max(a.length,b.length);i++){
  const left=a[i],right=b[i]
  if(['width','height','background','layout'].some(k=>JSON.stringify(left?.[k])!==JSON.stringify(right?.[k])))frames++
  const x=left?.layers||[],y=right?.layers||[]
  total+=Math.max(x.length,y.length)
  for(let j=0;j<Math.max(x.length,y.length);j++){
   if(JSON.stringify(x[j])!==JSON.stringify(y[j]))changed++
  }
 }
 const old=saved.assets||{},now=current.assets||{}
 const assets=[...new Set([...Object.keys(old),...Object.keys(now)])].filter(id=>old[id]!==now[id]).length
 return '다른 레이어 위치 '+changed+' / '+total+' · 프레임 설정 '+frames+' · 이미지 '+assets
}
let compareRequest=0
$('compareBackup').onchange=()=>{compareRequest++;$('backupDiff').textContent=''}
async function restoreVersion(key,compare=false){
 const requestId=++compareRequest
 try{
  let request
  await transaction('readonly',store=>{request=store.get(key)})
  if(requestId!==compareRequest)return
  const {bytes,name,documentId:original}=request.result
  if(compare){
   $('backupDiff').textContent=new Date(request.result.time).toLocaleString()+' · '+versionDiff(bytes)
   return
  }
  await readProject(new File([bytes],name),true,original)
 }catch{notice('복구 기록을 읽을 수 없습니다.');$('versionsDialog').close()}
}
async function showVersions(){
 $('compareBackup').checked=false
 $('compareBackup').onchange()
 const list=$('historyList')
 list.textContent='기록을 읽는 중입니다.'
 $('versionsDialog').showModal()
 await flushBackup()
 try{
  const rows=[]
  await transaction('readonly',store=>{
   const keys=store.index('summary').openKeyCursor(null,'prev')
   keys.onsuccess=()=>{
    const c=keys.result
    if(!c)return
    const [time,name]=c.key,key=c.primaryKey
    const b=document.createElement('button')
    b.textContent=new Date(time).toLocaleString(english?'en-US':'ko-KR')+' · '+name
    b.onclick=()=>restoreVersion(key,$('compareBackup').checked)
    rows.push(b)
    c.continue()
   }
  })
  list.replaceChildren(...rows)
  if(!rows.length)list.textContent='복구 기록이 없습니다.'
 }catch{list.textContent='브라우저 저장소를 사용할 수 없습니다.'}
}
$('versions').onclick=showVersions
$('erase').onclick=async()=>{
 if(!confirm('이 브라우저에 저장된 복구 기록을 모두 삭제할까요?'))return
 try{
  $('compareBackup').onchange()
  await transaction('readwrite',store=>store.clear())
  $('historyList').textContent='복구 기록이 없습니다.'
  resetBackup()
 }catch{$('historyList').textContent='기록을 삭제할 수 없습니다.'}
}
document.addEventListener('visibilitychange',()=>{if(document.hidden)flushBackup()})
