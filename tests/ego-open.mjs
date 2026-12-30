// Prepend an Ego QA Page p running a disposable build in its own target/ subdirectory.
if(!(await p.url()).includes('/inkplane/target/'))throw Error('local QA only')
await p.cdp('Performance.enable')
const metrics=async()=>{
 const {metrics}=await p.cdp('Performance.getMetrics')
 const m=Object.fromEntries(metrics.map(({name,value})=>[name,value]))
 const bytes=await p.evaluate(()=>wasm.memory.buffer.byteLength)
 return {documents:m.Documents,heap:m.JSHeapUsedSize,total:m.JSHeapTotalSize,wasm:bytes}
}
const run=async(count,passes)=>{
 const probe=await p.evaluate(async count=>{
  const layers=Array.from({length:count},(_,i)=>({kind:'rect',x:i%400*10,y:Math.floor(i/400)*10,w:8,h:8,color:'#335577'}))
  window.qaFile=new File([JSON.stringify({...blank(),width:4000,height:2500,layers})],'shapes.json')
  await readProject(qaFile)
  return {count:doc.layers.length,size:qaFile.size,mode:canvas.dataset.mode,width:canvas.width,height:canvas.height,userAgent:navigator.userAgent.match(/Chrome\/[\d.]+/)?.[0]}
 },count)
 if(probe.count!==count)throw Error('failed to open')
 await p.cdp('HeapProfiler.collectGarbage')
 const start=await metrics()
 const samples=[]
 for(let i=0;i<passes;i++){
  const result=await p.evaluate(async count=>{
   const now=performance.now()
   await readProject(qaFile)
   const open=performance.now()-now
   if(doc.layers.length!==count||doc.layers.at(-1).x!==3990)throw Error('wrong layer')
   await new Promise(r=>requestAnimationFrame(()=>requestAnimationFrame(r)))
   return {open,settled:performance.now()-now}
  },count)
  samples.push({...result,...await metrics()})
 }
 const after=samples.at(-1)
 await p.cdp('HeapProfiler.collectGarbage')
 const gc=await metrics()
 const edit=await p.evaluate(()=>{
  choose(doc.layers.length-1)
  const edit=[]
  for(let i=0;i<24;i++){
   const start=performance.now()
   patch({color:i%2?'#aa2200':'#aa3300'})
   void layerList.offsetHeight
   edit.push(performance.now()-start)
  }
  if(pick().color!=='#aa2200')throw Error('edit')
  clearTimeout(backupTimer);backupTimer=null;$('dirty').hidden=true;resetBackup()
  return edit
 })
 const partial=await p.evaluate(()=>{
  const el=document.createElement('canvas')
  el.width=350;el.height=243
  const c=el.getContext('2d',{willReadFrequently:true})
  c.setTransform(4,0,0,4,-250,-500)
  const timed=[]
  for(let i=0;i<25;i++){
   const a=performance.now()
   render(c,{moving:true,dx:i,dy:i})
   c.getImageData(0,0,1,1)
   if(i>=5)timed.push(performance.now()-a)
  }
  return timed
 })
 return {probe,start,samples,after,gc,edit,partial}
}
const stats=await run(100000,25)
console.log(JSON.stringify(stats))
if(stats.start.documents!==stats.gc.documents)throw Error('document count changed')
