// Prepend an Ego QA Page p running a disposable build in its own target/ subdirectory.
if(!(await p.url()).includes('/inkplane/target/'))throw Error('local QA only')
const result=await p.evaluate(async()=>{
 const check=(v,m)=>{if(!v)throw Error(m)}
 const old=transaction,dl=download
 const layer=newLayer('rect',0,0,200,180)
 let go,downloads=0
 try{
  if(!apply({open:{...blank(),layers:[layer]}},0))throw Error('setup')
  download=()=>{downloads++}
  let writes=0
  transaction=()=>{writes++;return new Promise(resolve=>go=resolve)}
  patch({color:'#005599'})
  const pending=save()
  check(downloads===1&&writes===1&&$('confirmed').hidden,'save did not protect pending backup')
  const second=save()
  await Promise.resolve()
  check(writes===1&&$('confirmed').hidden,'second save bypassed pending backup')
  patch({color:'#006699'})
  go();await Promise.all([pending,second])
  check($('confirmed').hidden&&!$('dirty').hidden,'stale save confirmed')
  transaction=async()=>{throw Error('no store')}
  await save()
  check($('autosave').dataset.state==='failed'&&!$('confirmed').hidden&&!$('dirty').hidden,'fallback when blocked')
  transaction=old
  patch({color:'#123456'})
  await save()
  check($('autosave').dataset.state==='saved'&&!$('confirmed').hidden,'retry')
  $('confirmed').click()
  check($('dirty').hidden&&!backupTimer,'download confirmed')
  return {downloads,retried:true}
 }finally{transaction=old;download=dl;$('dirty').hidden=true}
})
console.log(result)

await p.cdp('Performance.enable')
const steps=[],ids=[]
for(let pass=0;pass<5;pass++){
 await p.reload()
 await p.waitForFunction(()=>!!doc?.width)
 await p.snapshot()
 await p.cdp('HeapProfiler.collectGarbage')
 const {metrics}=await p.cdp('Performance.getMetrics')
 steps.push(metrics.find(x=>x.name==='Documents').value)
 if(pass===4)break
 const record=await p.evaluate(async()=>{
  if(database)throw Error('opened before any edit')
  const layers=Array.from({length:100000},(_,i)=>({kind:'rect',x:i%400*10,y:Math.floor(i/400)*10,w:8,h:8,color:'#335577'}))
  const file=new File([JSON.stringify({...blank(),width:4000,height:2500,layers})],'shapes.json')
  await readProject(file)
  if(doc.layers.length!==100000||database)throw Error('load touched storage')
  choose(99999);patch({color:'#aa2200'})
  const original=download
  let bytes=0
  try{download=(blob)=>{bytes=blob.size};await save()}finally{download=original}
  if(!bytes||$('confirmed').hidden)throw Error('save missing')
  $('confirmed').click()
  if(!$('dirty').hidden)throw Error('not confirmed')
  return {id:documentId,warm:!!database}
 })
 ids.push(record)
 await p.evaluate(()=>new Promise(done=>requestAnimationFrame(()=>requestAnimationFrame(done))))
}
const counts=await p.evaluate(async ids=>{
 const db=await storage()
 return Promise.all(ids.map(({id})=>new Promise((ok,fail)=>{
  const r=db.transaction('versions').objectStore('versions').index('documentId').count(id)
  r.onsuccess=()=>ok(r.result);r.onerror=()=>fail(r.error)
 })))
},ids)
console.log(JSON.stringify({steps,counts,warm:ids.map(r=>r.warm)}))
if(counts.some(n=>n!==1))throw Error('missing backup after confirmation')
if(steps.at(-1)>steps[0]||ids.some(r=>!r.warm))throw Error('retention after navigation')
